//! Browser databases (SQLite): compact them, and remove private rows without deleting the
//! whole file (cookies except kept sites, Firefox history, form autofill).
//! Every function first checks that the browser is closed; an open browser is skipped.

use crate::clean::Stats;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Open an existing database. A preview opens it read-only, so Analyze never changes or
/// creates browser files.
fn open(p: &Path, secure: bool, write: bool) -> Option<Connection> {
    use rusqlite::OpenFlags;
    if !p.is_file() {
        return None;
    }
    let flags = if write {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let c = Connection::open_with_flags(p, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    c.busy_timeout(std::time::Duration::from_millis(500)).ok()?;
    if write {
        // secure_delete: deleted rows are overwritten with zeros, not just unlinked.
        c.pragma_update(None, "secure_delete", if secure { "ON" } else { "OFF" })
            .ok()?;
    }
    Some(c)
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// Run `sql` (deleting rows) and VACUUM; counts rows removed and bytes freed.
fn scrub(p: &Path, sql: &[&str], delete: bool, secure: bool, s: &mut Stats) {
    if !p.is_file() {
        return;
    }
    let Some(c) = open(p, secure, delete) else {
        s.skipped += 1;
        return;
    };
    let before = size(p);
    if !delete {
        // Preview: count what would go.
        for q in sql {
            let count = format!(
                "SELECT COUNT(*) FROM ({})",
                q.replacen("DELETE FROM", "SELECT 1 FROM", 1)
            );
            s.files += c
                .query_row(&count, [], |r| r.get::<_, i64>(0))
                .unwrap_or(0)
                .max(0) as u64;
        }
        let free: i64 = c
            .query_row("PRAGMA freelist_count", [], |r| r.get(0))
            .unwrap_or(0);
        let page: i64 = c
            .query_row("PRAGMA page_size", [], |r| r.get(0))
            .unwrap_or(0);
        s.bytes += (free * page).max(0) as u64;
        s.samples.push((p.to_path_buf(), 0));
        return;
    }
    let mut ok = true;
    for q in sql {
        match c.execute(q, []) {
            Ok(n) => s.files += n as u64,
            Err(_) => ok = false,
        }
    }
    if c.execute_batch("VACUUM").is_err() {
        ok = false;
    }
    drop(c);
    if !ok {
        s.skipped += 1;
    }
    s.bytes += before.saturating_sub(size(p));
    s.samples.push((p.to_path_buf(), 0));
}

/// Every Chromium profile folder (Default, Profile 1, …) under the browsers' User Data.
pub fn chromium_profiles() -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![];
    for (b, dir) in crate::clean::CHROMIUM_BROWSERS {
        let root = crate::sys::env_path("LOCALAPPDATA").join(dir);
        for p in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            if p.path().join("Preferences").is_file() {
                v.push((b, p.path()));
            }
        }
    }
    v
}

pub fn firefox_profiles() -> Vec<PathBuf> {
    std::fs::read_dir(crate::clean::firefox_profiles())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("places.sqlite").is_file())
        .collect()
}

/// What a database job does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    Vacuum,
    Cookies,
    FirefoxHistory,
    Autofill,
}

/// A cookie host matches a kept site when it is that domain or a subdomain of it.
pub fn kept(host: &str, keep: &[String]) -> bool {
    let h = host.trim_start_matches('.').to_lowercase();
    keep.iter()
        .map(|k| k.trim().trim_start_matches('.').to_lowercase())
        .filter(|k| !k.is_empty())
        .any(|k| h == k || h.ends_with(&format!(".{k}")))
}

/// SQL that deletes every cookie except kept sites.
fn cookie_sql(table: &str, col: &str, keep: &[String]) -> String {
    let mut q = format!("DELETE FROM {table}");
    let conds: Vec<String> = keep
        .iter()
        .map(|k| {
            k.trim()
                .trim_start_matches('.')
                .to_lowercase()
                .replace('\'', "")
        })
        .filter(|k| !k.is_empty())
        .map(|k| format!("NOT (lower(ltrim({col},'.')) = '{k}' OR lower({col}) LIKE '%.{k}')"))
        .collect();
    if !conds.is_empty() {
        q += &format!(" WHERE {}", conds.join(" AND "));
    }
    q
}

pub fn run(job: Job, delete: bool) -> Stats {
    let st = crate::settings::load();
    let (secure, keep) = (st.secure_delete, st.cookie_keep);
    let mut s = Stats::default();
    for (b, p) in chromium_profiles() {
        // Hold the browser's profile lock for the whole job, so it can't start mid-clean.
        let Some(_held) = crate::auto::browser_locks(b) else {
            s.skipped += 1;
            continue;
        };
        match job {
            Job::Vacuum => {
                for f in [
                    "History",
                    "Favicons",
                    "Network\\Cookies",
                    "Web Data",
                    "Top Sites",
                    "Shortcuts",
                ] {
                    let f = p.join(f);
                    if f.is_file() {
                        scrub(&f, &[], delete, secure, &mut s);
                    }
                }
            }
            Job::Cookies => {
                let f = p.join("Network\\Cookies");
                if f.is_file() {
                    scrub(
                        &f,
                        &[&cookie_sql("cookies", "host_key", &keep)],
                        delete,
                        secure,
                        &mut s,
                    );
                }
            }
            Job::Autofill => {
                let f = p.join("Web Data");
                if f.is_file() {
                    scrub(&f, &["DELETE FROM autofill"], delete, secure, &mut s);
                }
            }
            Job::FirefoxHistory => {}
        }
    }
    let Some(_held) = crate::auto::browser_locks("Firefox") else {
        s.skipped += 1;
        return s;
    };
    for p in firefox_profiles() {
        match job {
            Job::Vacuum => {
                for f in [
                    "places.sqlite",
                    "cookies.sqlite",
                    "formhistory.sqlite",
                    "favicons.sqlite",
                ] {
                    let f = p.join(f);
                    if f.is_file() {
                        scrub(&f, &[], delete, secure, &mut s);
                    }
                }
            }
            Job::Cookies => scrub(
                &p.join("cookies.sqlite"),
                &[&cookie_sql("moz_cookies", "host", &keep)],
                delete,
                secure,
                &mut s,
            ),
            Job::Autofill => scrub(
                &p.join("formhistory.sqlite"),
                &["DELETE FROM moz_formhistory"],
                delete,
                secure,
                &mut s,
            ),
            // Visits go; pages that are bookmarked stay (bookmarks live in the same file).
            Job::FirefoxHistory => scrub(
                &p.join("places.sqlite"),
                &[
                    "DELETE FROM moz_historyvisits",
                    "DELETE FROM moz_inputhistory",
                    "DELETE FROM moz_places WHERE id NOT IN (SELECT fk FROM moz_bookmarks WHERE fk IS NOT NULL)",
                ],
                delete,
                secure,
                &mut s,
            ),
        }
    }
    s
}

/// Cookie sites stored by every closed browser, for the Cookie Manager: (site, cookie count).
pub fn cookie_sites() -> Vec<(String, u64)> {
    let mut map: std::collections::BTreeMap<String, u64> = Default::default();
    let mut add = |f: PathBuf, q: &str| {
        let Ok(c) = Connection::open_with_flags(&f, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        else {
            return;
        };
        let Ok(mut st) = c.prepare(q) else { return };
        let rows = st.query_map([], |r| r.get::<_, String>(0));
        for h in rows.into_iter().flatten().flatten() {
            let h = h.trim_start_matches('.').to_lowercase();
            // Group by registrable-looking domain: last two labels (last three for e.g. co.uk).
            let parts: Vec<&str> = h.split('.').collect();
            let n = if parts.len() > 2
                && parts[parts.len() - 2].len() <= 3
                && parts[parts.len() - 1].len() == 2
            {
                3
            } else {
                2
            };
            *map.entry(parts[parts.len().saturating_sub(n)..].join("."))
                .or_default() += 1;
        }
    };
    for (_, p) in chromium_profiles() {
        add(p.join("Network\\Cookies"), "SELECT host_key FROM cookies");
    }
    for p in firefox_profiles() {
        add(p.join("cookies.sqlite"), "SELECT host FROM moz_cookies");
    }
    let mut v: Vec<(String, u64)> = map.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    v
}

/// LibreOffice "recent documents": remove those entries from its settings file, keeping everything else.
pub fn libreoffice_recent(delete: bool) -> Stats {
    let f = crate::sys::env_path("APPDATA").join("LibreOffice\\4\\user\\registrymodifications.xcu");
    let mut s = Stats::default();
    let Ok(text) = std::fs::read_to_string(&f) else {
        return s;
    };
    let is_recent = |l: &&str| {
        l.contains("org.openoffice.Office.Histories:HistoryInfo['PickList']")
            || l.contains("org.openoffice.Office.Histories:HistoryInfo['RecentDocs']")
    };
    let n = text.lines().filter(is_recent).count();
    if n == 0 {
        return s;
    }
    s.files = n as u64;
    s.samples.push((f.clone(), 0));
    if delete {
        let kept: Vec<&str> = text.lines().filter(|l| !is_recent(l)).collect();
        let tmp = f.with_extension("xcu.scour-tmp");
        if std::fs::write(&tmp, kept.join("\n") + "\n").is_err()
            || std::fs::rename(&tmp, &f).is_err()
        {
            s.skipped += 1;
            s.files = 0;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_whitelist_keeps_sites_and_subdomains() {
        let keep = vec!["google.com".to_string(), ".github.com".to_string()];
        assert!(kept(".accounts.google.com", &keep));
        assert!(kept("github.com", &keep));
        assert!(!kept("notgoogle.com", &keep));
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("Cookies");
        let c = Connection::open(&f).unwrap();
        c.execute_batch("CREATE TABLE cookies(host_key TEXT); INSERT INTO cookies VALUES ('.google.com'),('mail.google.com'),('.ads.example'),('notgoogle.com');").unwrap();
        drop(c);
        let mut s = Stats::default();
        scrub(
            &f,
            &[&cookie_sql("cookies", "host_key", &keep)],
            false,
            true,
            &mut s,
        );
        assert_eq!(s.files, 2); // preview counts what would go
        let mut s = Stats::default();
        scrub(
            &f,
            &[&cookie_sql("cookies", "host_key", &keep)],
            true,
            true,
            &mut s,
        );
        assert_eq!(s.files, 2);
        let c = Connection::open(&f).unwrap();
        let left: i64 = c
            .query_row("SELECT COUNT(*) FROM cookies", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 2);
    }
}
