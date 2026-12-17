//! What Scour cleans (loaded from the bundled `cleaners/*.toml` files) and the scan/delete walk.

use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

// Every cleaners/*.toml file, built in by build.rs.
include!(concat!(env!("OUT_DIR"), "/cleaners.rs"));

#[derive(Deserialize, Default, Clone)]
struct Profiles {
    root: String,
    #[serde(default)]
    dirs: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
}

#[derive(Deserialize, Default, Clone)]
struct Prefix {
    dir: String,
    #[serde(default)]
    prefix: String,
    /// File extension without the dot, e.g. "lnk".
    #[serde(default)]
    ext: String,
}

/// One entry of a cleaners/*.toml file (see cleaners/README.md).
#[derive(Deserialize, Default, Clone)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    group: String,
    name: String,
    note: String,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    admin: bool,
    #[serde(default)]
    min_age_hours: u64,
    #[serde(default)]
    dirs: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
    profiles: Option<Profiles>,
    prefix: Option<Prefix>,
    special: Option<String>,
    browser: Option<String>,
    part: Option<String>,
    #[serde(default)]
    skip_if_update_pending: bool,
    #[serde(default)]
    expert: bool,
    #[serde(default)]
    reg_keys: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    item: Vec<Item>,
}

#[derive(Clone, Default)]
pub struct Target {
    pub id: String,
    pub group: String,
    pub name: String,
    pub note: String,
    pub default_on: bool,
    pub admin: bool,
    pub browser: Option<String>,
    pub part: Option<String>,
    min_age: Option<Duration>,
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
    profiles: Option<(PathBuf, Vec<String>, Vec<String>)>,
    prefix: Option<(PathBuf, String, String)>,
    pub recycle_bin: bool,
    skip_if_update_pending: bool,
    /// High-impact item: only usable in Expert mode.
    pub expert: bool,
    /// Built-in job instead of files: vacuum, cookies, autofill, firefox_history, libreoffice_recent, clipboard.
    special: Option<String>,
    /// Registry keys whose contents are removed (backed up to a .reg file first).
    reg_keys: Vec<String>,
    /// Winapp2-style rules: folder (may contain *), file patterns, include subfolders.
    pub(crate) patterns: Vec<(PathBuf, Vec<String>, bool)>,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Stats {
    pub bytes: u64,
    pub files: u64,
    /// Files in use, excluded, or needing admin rights.
    pub skipped: u64,
    /// Up to SAMPLES (path, size) pairs that were found, for the file list. Size 0: cleaned
    /// inside (a database or registry key) rather than deleted.
    pub samples: Vec<(PathBuf, u64)>,
    /// Every file a scan found (path, size, modified): the exact list a clean may delete.
    pub plan: Vec<(PathBuf, u64, Option<SystemTime>)>,
}

/// Set by the Stop button: walks and cleans finish the current file and return.
pub static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn stopped() -> bool {
    STOP.load(std::sync::atomic::Ordering::Relaxed)
}

/// Any file whose path contains an exclusion (lowercased) is never cleaned. Kept broad on
/// purpose: a wider match can only make Scour delete less.
pub fn excluded(lower_path: &str, x: &str) -> bool {
    lower_path.contains(x)
}

pub const SAMPLES: usize = 5000;

impl Stats {
    pub fn add(&mut self, o: &Stats) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.skipped += o.skipped;
    }
}

/// Chromium browsers with a "User Data" folder (used for lock files and extension lists).
pub const CHROMIUM_BROWSERS: [(&str, &str); 4] = [
    ("Google Chrome", "Google\\Chrome\\User Data"),
    ("Microsoft Edge", "Microsoft\\Edge\\User Data"),
    ("Brave", "BraveSoftware\\Brave-Browser\\User Data"),
    ("Vivaldi", "Vivaldi\\User Data"),
];

pub fn firefox_profiles() -> PathBuf {
    crate::sys::env_path("APPDATA").join("Mozilla\\Firefox\\Profiles")
}

/// Expand %VARS%; only plain absolute `X:\` results are used. A missing or empty variable
/// would otherwise turn "%APPDATA%\x" into a relative path or the root of a drive.
fn path(p: &str) -> Option<PathBuf> {
    let e = crate::registry::expand(p);
    let b = e.as_bytes();
    let ok = b.len() > 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && b[2] == b'\\'
        && !e.contains('%');
    ok.then(|| PathBuf::from(e))
}

/// Parse cleaner files. Errors name the file content's problem (used by the test that checks every file).
fn parse(texts: &[&str], admin: bool) -> Result<Vec<Target>, String> {
    let mut out = vec![];
    for text in texts {
        let f: File = toml::from_str(text).map_err(|e| e.to_string())?;
        for i in f.item {
            out.push(Target {
                default_on: i.default && (!i.admin || admin) && !i.expert,
                admin: i.admin,
                min_age: (i.min_age_hours > 0).then(|| Duration::from_secs(i.min_age_hours * 3600)),
                dirs: i.dirs.iter().filter_map(|d| path(d)).collect(),
                files: i.files.iter().filter_map(|d| path(d)).collect(),
                profiles: i
                    .profiles
                    .and_then(|p| Some((path(&p.root)?, p.dirs, p.files))),
                prefix: match i.prefix {
                    Some(p) if p.prefix.is_empty() && p.ext.is_empty() => {
                        return Err(format!("{}: a prefix rule needs a prefix or ext", i.id));
                    }
                    Some(p) => path(&p.dir).map(|d| (d, p.prefix, p.ext.to_lowercase())),
                    None => None,
                },
                recycle_bin: i.special.as_deref() == Some("recycle_bin"),
                expert: i.expert,
                reg_keys: i.reg_keys,
                patterns: vec![],
                special: i.special.filter(|x| x != "recycle_bin"),
                skip_if_update_pending: i.skip_if_update_pending,
                id: i.id,
                group: i.group,
                name: i.name,
                note: i.note,
                browser: i.browser,
                part: i.part,
            });
        }
    }
    Ok(out)
}

pub const GROUPS: [&str; 8] = [
    "Windows",
    "Browsers",
    "Privacy",
    "Apps",
    "Gaming",
    "Developer",
    "Custom",
    "Community",
];

pub fn targets() -> Vec<Target> {
    let admin = crate::sys::is_admin();
    let mut v = parse(CLEANERS, admin).unwrap_or_default();
    // Your own rules: %LOCALAPPDATA%\Scour\cleaners\*.toml (same format as the built-in ones)
    // and *.xml CleanerML cleaners.
    for f in fs::read_dir(crate::sys::data_dir().join("cleaners"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if f.path()
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
        {
            v.extend(crate::cleanerml::load(&f.path()));
        } else if f.path().extension().is_some_and(|e| e == "toml") {
            match fs::read_to_string(f.path())
                .map_err(|e| e.to_string())
                .and_then(|t| parse(&[&t], admin))
            {
                Ok(mut rules) => {
                    rules.iter_mut().for_each(|r| r.default_on = false);
                    v.extend(rules);
                }
                Err(e) => {
                    crate::sys::log(&format!("rule file {} ignored: {e}", f.path().display()))
                }
            }
        }
    }
    let st = crate::settings::load();
    let custom: Vec<PathBuf> = st
        .custom_paths
        .iter()
        .filter_map(|p| path(p))
        .filter(|p| safe_custom(p))
        .collect();
    if !custom.is_empty() {
        v.push(Target {
            id: "custom-folders".into(),
            group: "Custom".into(),
            name: "Your custom folders".into(),
            note: format!(
                "Everything inside: {}",
                custom
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            dirs: custom,
            ..Default::default()
        });
    }
    v.extend(crate::winapp2::load());
    v.sort_by_key(|t| {
        GROUPS
            .iter()
            .position(|g| *g == t.group)
            .unwrap_or(GROUPS.len())
    });
    v
}

/// A custom folder must be specific: never a drive root, the Windows or Program Files
/// folders, or a top-level user folder (Documents, Desktop, …) itself.
pub fn safe_custom(p: &Path) -> bool {
    let l = p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let mut bad: Vec<String> = [
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ]
    .iter()
    .map(|v| crate::sys::env_path(v).to_string_lossy().to_lowercase())
    .filter(|v| !v.is_empty())
    .collect();
    let home = crate::sys::env_path("USERPROFILE")
        .to_string_lossy()
        .to_lowercase();
    for d in [
        "documents",
        "desktop",
        "pictures",
        "music",
        "videos",
        "downloads",
        "onedrive",
        "appdata",
    ] {
        bad.push(format!("{home}\\{d}"));
    }
    l.len() > 3 && l.matches('\\').count() >= 2 && !bad.contains(&l) && !l.ends_with("\\users")
}

/// A Target from rules found elsewhere (winapp2.ini).
pub(crate) fn community(
    id: String,
    name: String,
    note: String,
    patterns: Vec<(PathBuf, Vec<String>, bool)>,
) -> Target {
    Target {
        id,
        group: "Community".into(),
        name,
        note,
        patterns,
        ..Default::default()
    }
}

/// `*` and `?` file-name matching, case-insensitive.
pub fn glob(pat: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (
        pat.to_lowercase().chars().collect(),
        name.to_lowercase().chars().collect(),
    );
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Expand `*` in folder names: C:\Users\x\AppData\Local\Packages\*Spotify*\LocalCache.
pub fn expand_dirs(p: &Path) -> Vec<PathBuf> {
    let mut cur = vec![PathBuf::new()];
    for comp in p.components() {
        let part = comp.as_os_str().to_string_lossy().into_owned();
        if part.contains('*') || part.contains('?') {
            cur = cur
                .iter()
                .flat_map(|base| {
                    fs::read_dir(base)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter(|e| {
                            e.file_type().is_ok_and(|t| t.is_dir())
                                && glob(&part, &e.file_name().to_string_lossy())
                        })
                        .map(|e| e.path())
                        .collect::<Vec<_>>()
                })
                .collect();
        } else {
            cur.iter_mut().for_each(|b| b.push(comp.as_os_str()));
        }
    }
    cur.into_iter().filter(|p| p.is_dir()).collect()
}

/// What gets cleaned when a browser closes: its cache and history, plus cookies if chosen.
pub fn browser_targets(browser: &str, cookies: bool) -> Vec<Target> {
    let all = targets();
    let cookie_job = all
        .iter()
        .filter(|t| cookies && t.special.as_deref() == Some("cookies"))
        .cloned()
        .collect::<Vec<_>>();
    all.into_iter()
        .filter(|t| {
            t.browser.as_deref() == Some(browser)
                && matches!(t.part.as_deref(), Some("cache" | "history"))
        })
        .chain(cookie_job)
        .collect()
}

/// One clean at a time across the app, the background helper and scheduled runs.
pub fn lock() -> Option<fs::File> {
    crate::sys::try_lock(&crate::sys::data_dir().join("clean.lock"), true)
}

/// Run every default-on target (used by scheduled, smart and startup cleans).
pub fn run_defaults(delete: bool) -> Stats {
    let mut total = Stats::default();
    for t in targets().iter().filter(|t| t.default_on) {
        total.add(&run(t, delete));
    }
    total
}

/// Keep a local record of every clean (Settings > Clean history).
pub fn receipt(label: &str, s: &Stats) {
    crate::sys::log(&format!(
        "clean | {label} | {} bytes | {} files | {} skipped",
        s.bytes, s.files, s.skipped
    ));
}

/// The last `n` cleans from the local log, newest first (manual, scheduled and automatic).
pub fn recent(n: usize) -> Vec<String> {
    let log = std::fs::read_to_string(crate::sys::logs_dir().join("scour.log")).unwrap_or_default();
    log.lines()
        .rev()
        .filter_map(|l| {
            let (when, rest) = l.split_once(" clean | ")?;
            let mut p = rest.split(" | ");
            let (what, bytes, files) = (p.next()?, p.next()?, p.next()?);
            let mb = bytes.trim_end_matches(" bytes").parse::<f64>().ok()? / 1e6;
            Some(format!("{when}  ·  {what}  ·  {files}, {mb:.1} MB"))
        })
        .take(n)
        .collect()
}

/// Windows is in the middle of installing an update.
fn update_pending() -> bool {
    [
        "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired",
        "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending",
    ]
    .iter()
    .any(|k| crate::registry::key_exists(k))
}

/// Folders whose contents get cleared, and single files.
fn roots(t: &Target) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut dirs: Vec<PathBuf> = t.dirs.iter().filter(|p| p.is_dir()).cloned().collect();
    let mut files: Vec<PathBuf> = t.files.iter().filter(|p| p.is_file()).cloned().collect();
    if let Some((root, ds, fs_)) = &t.profiles {
        for profile in fs::read_dir(root).into_iter().flatten().flatten() {
            dirs.extend(
                ds.iter()
                    .map(|d| profile.path().join(d))
                    .filter(|p| p.is_dir()),
            );
            files.extend(
                fs_.iter()
                    .map(|f| profile.path().join(f))
                    .filter(|p| p.is_file()),
            );
        }
    }
    if let Some((dir, prefix, ext)) = &t.prefix {
        files.extend(
            fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|f| f.is_file()))
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(prefix.as_str()))
                })
                .filter(|p| {
                    ext.is_empty()
                        || p.extension()
                            .is_some_and(|x| x.to_string_lossy().to_lowercase() == *ext)
                }),
        );
    }
    (dirs, files)
}

struct Ctx {
    cutoff: Option<SystemTime>,
    delete: bool,
    exclusions: Vec<String>,
}

impl Ctx {
    /// Inside the age limit by either date: unpacked installer files keep their old
    /// "modified" date but get a fresh "created" date.
    fn too_new(&self, m: &fs::Metadata) -> bool {
        let Some(cut) = self.cutoff else { return false };
        let newer = |t: std::io::Result<SystemTime>| t.map_or(true, |t| t > cut);
        newer(m.modified()) || newer(m.created())
    }
}

/// Size up (delete = false) or delete (delete = true) one file.
fn file(path: &Path, meta: &fs::Metadata, c: &Ctx, s: &mut Stats) {
    if c.too_new(meta) {
        return;
    }
    let lower = path.to_string_lossy().to_lowercase();
    if c.exclusions.iter().any(|x| excluded(&lower, x)) {
        s.skipped += 1;
        return;
    }
    if c.delete && fs::remove_file(path).is_err() {
        s.skipped += 1;
        return;
    }
    s.bytes += meta.len();
    s.files += 1;
    if !c.delete {
        s.plan
            .push((path.to_path_buf(), meta.len(), meta.modified().ok()));
    }
    if s.samples.len() < SAMPLES {
        s.samples.push((path.to_path_buf(), meta.len()));
    }
}

fn walk(dir: &Path, c: &Ctx, s: &mut Stats) {
    let Ok(entries) = fs::read_dir(dir) else {
        s.skipped += 1;
        return;
    };
    for e in entries.flatten() {
        if stopped() {
            return;
        }
        let path = e.path();
        // DirEntry::metadata never follows links/junctions out of the folder being cleaned,
        // and on Windows it reuses what the folder listing already returned.
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(&path, c, s);
            // Only succeeds once empty; folders inside the age limit stay too.
            if c.delete && !c.too_new(&meta) {
                let _ = fs::remove_dir(&path);
            }
        } else {
            file(&path, &meta, c, s);
        }
    }
}

pub fn run(t: &Target, delete: bool) -> Stats {
    if t.recycle_bin {
        return crate::recycle::run(delete);
    }
    if let Some(sp) = &t.special {
        use crate::db::{Job, run as db};
        return match sp.as_str() {
            "vacuum" => db(Job::Vacuum, delete),
            "cookies" => db(Job::Cookies, delete),
            "autofill" => db(Job::Autofill, delete),
            "firefox_history" => db(Job::FirefoxHistory, delete),
            "libreoffice_recent" => crate::db::libreoffice_recent(delete),
            "clipboard" => crate::sys::clipboard(delete),
            _ => Stats::default(),
        };
    }
    if !t.reg_keys.is_empty() {
        return registry_keys(t, delete);
    }
    if t.skip_if_update_pending && update_pending() {
        return Stats {
            skipped: 1,
            ..Default::default()
        };
    }
    run_with(t, delete, exclusions())
}

/// The user's exclusions, read once per scan or clean.
fn exclusions() -> Vec<String> {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, Vec<String>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*c {
        Some((t, v)) if t.elapsed().as_secs() < 5 => v.clone(),
        _ => {
            let v: Vec<String> = crate::settings::load()
                .exclusions
                .iter()
                .map(|x| x.trim().to_lowercase())
                .filter(|x| !x.is_empty())
                .collect();
            *c = Some((std::time::Instant::now(), v.clone()));
            v
        }
    }
}

/// Clean exactly what a scan found: each planned file is deleted only if it is still a plain
/// file with the same size and modified time. Anything new or changed since the scan is left
/// alone and counted as skipped. Items without a file list (browser databases, registry
/// trails, Recycle Bin) clean their own category, as shown in the preview.
pub fn apply(t: &Target, scan: &Stats) -> Stats {
    if t.recycle_bin || t.special.is_some() || !t.reg_keys.is_empty() {
        return run(t, true);
    }
    let mut s = Stats::default();
    // Folders to tidy afterwards, with their modified time from before anything is deleted
    // (deleting a file makes its folder look brand new). Never a cleaner's own root.
    let (mut tops, _) = roots(t);
    tops.extend(t.patterns.iter().flat_map(|(d, _, _)| expand_dirs(d)));
    let mut dirs: std::collections::BTreeMap<PathBuf, Option<SystemTime>> = Default::default();
    for (p, _, _) in &scan.plan {
        let mut d = p.parent();
        while let Some(dir) = d {
            if tops.iter().any(|r| r == dir)
                || !tops.iter().any(|r| dir.starts_with(r))
                || dirs.contains_key(dir)
            {
                break;
            }
            let m = fs::symlink_metadata(dir).and_then(|m| m.modified()).ok();
            dirs.insert(dir.to_path_buf(), m);
            d = dir.parent();
        }
    }
    for (p, size, modified) in &scan.plan {
        if stopped() {
            break;
        }
        let same = fs::symlink_metadata(p).is_ok_and(|m| {
            m.is_file()
                && !m.file_type().is_symlink()
                && m.len() == *size
                && m.modified().ok() == *modified
        });
        if !same || fs::remove_file(p).is_err() {
            s.skipped += 1;
            continue;
        }
        s.bytes += size;
        s.files += 1;
        if s.samples.len() < SAMPLES {
            s.samples.push((p.clone(), *size));
        }
    }
    // Deepest first, so a folder is empty by the time its parent is tried. remove_dir only
    // succeeds on empty folders; folders inside the age limit stay.
    let cut = t.min_age.and_then(|a| SystemTime::now().checked_sub(a));
    let mut order: Vec<(&PathBuf, &Option<SystemTime>)> = dirs.iter().collect();
    order.sort_by_key(|(d, _)| std::cmp::Reverse(d.components().count()));
    for (d, m) in order {
        let young = cut.is_some_and(|cut| m.is_none_or(|m| m > cut));
        if !young {
            let _ = fs::remove_dir(d);
        }
    }
    s
}

/// Privacy trails in the registry (recent lists, shellbags): counted, backed up, then emptied.
fn registry_keys(t: &Target, delete: bool) -> Stats {
    let mut s = Stats::default();
    let dir = crate::sys::data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    for (i, k) in t.reg_keys.iter().enumerate() {
        let n = (crate::registry::read(k).len() + crate::registry::subkeys_of(k).len()) as u64;
        if n == 0 {
            continue;
        }
        if delete {
            let backup = dir.join(format!("{}-{}-{i}.reg", t.id, crate::sys::now()));
            if !crate::registry::export(k, &backup) || !crate::registry::clear_key(k) {
                s.skipped += n;
                continue;
            }
        }
        s.files += n;
        s.samples.push((PathBuf::from(k), 0));
    }
    s
}

fn run_with(t: &Target, delete: bool, exclusions: Vec<String>) -> Stats {
    let c = Ctx {
        cutoff: t.min_age.and_then(|a| SystemTime::now().checked_sub(a)),
        delete,
        exclusions,
    };
    let mut s = Stats::default();
    let (dirs, files) = roots(t);
    for d in dirs {
        walk(&d, &c, &mut s);
    }
    for f in files {
        if let Ok(meta) = fs::symlink_metadata(&f) {
            file(&f, &meta, &c, &mut s);
        }
    }
    for (dir, pats, recurse) in &t.patterns {
        for d in expand_dirs(dir) {
            walk_matching(&d, pats, *recurse, &c, &mut s);
        }
    }
    s
}

/// Files in `dir` (and below, if `recurse`) whose names match one of `pats`. Links are never followed.
fn walk_matching(dir: &Path, pats: &[String], recurse: bool, c: &Ctx, s: &mut Stats) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if stopped() {
            return;
        }
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if recurse {
                walk_matching(&e.path(), pats, true, c, s);
                if c.delete && !c.too_new(&meta) {
                    let _ = fs::remove_dir(e.path());
                }
            }
        } else if pats
            .iter()
            .any(|p| glob(p, &e.file_name().to_string_lossy()))
        {
            file(&e.path(), &meta, c, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cleaner_file_parses_and_ids_are_unique() {
        let t = parse(CLEANERS, false).expect("a cleaners/*.toml file is invalid");
        assert!(t.len() >= 25);
        let mut ids: Vec<&str> = t.iter().map(|t| t.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), t.len(), "duplicate id in cleaners/*.toml");
        assert!(
            t.iter()
                .all(|t| GROUPS.contains(&t.group.as_str()) && !t.note.is_empty())
        );
        // Admin-only items are never ticked for a normal user.
        assert!(t.iter().filter(|t| t.admin).all(|t| !t.default_on));
    }

    #[test]
    fn glob_matching() {
        assert!(
            glob("*.log", "Setup.LOG")
                && glob("*spotify*", "SpotifyAB.Spotify_x")
                && glob("a?c", "abc")
        );
        assert!(!glob("*.log", "log.txt") && !glob("a?c", "ac"));
    }

    #[test]
    fn only_absolute_paths_and_real_prefix_rules_are_accepted() {
        assert!(path(r"%SCOUR_SURELY_UNSET%\x").is_none()); // unknown variable stays relative
        assert!(path(r"\Microsoft\x").is_none()); // empty variable -> drive root
        assert!(path(r"C:\Temp\x").is_some());
        let bad = "[[item]]\nid='x'\ngroup='Apps'\nname='x'\nnote='x'\nprefix={dir='C:\\\\x', prefix=''}\n";
        assert!(parse(&[bad], false).is_err());
    }

    #[test]
    fn scan_then_clean_keeps_root_new_files_and_exclusions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("cache");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("x.bin"), [0u8; 10]).unwrap();
        fs::write(root.join("a/b/y.bin"), [0u8; 5]).unwrap();
        fs::write(root.join("keep-me.bin"), [0u8; 3]).unwrap();
        let outside = tmp.path().join("keep.txt");
        fs::write(&outside, "keep").unwrap();

        let t = Target {
            dirs: vec![root.clone()],
            ..Default::default()
        };
        let ex = vec!["keep-me".to_string()];
        let scan = run_with(&t, false, ex.clone());
        assert_eq!(
            (scan.bytes, scan.files, scan.skipped, scan.samples.len()),
            (15, 2, 1, 2)
        );
        let done = run_with(&t, true, ex.clone());
        assert_eq!((done.bytes, done.files), (15, 2));
        assert!(root.join("keep-me.bin").exists() && !root.join("a").exists());
        assert!(outside.exists());

        // Fresh files survive an age limit.
        fs::write(root.join("new.tmp"), "1").unwrap();
        let aged = Target {
            min_age: Some(Duration::from_secs(86_400)),
            ..t
        };
        assert_eq!(run_with(&aged, true, ex).files, 0);
        assert!(root.join("new.tmp").exists());
    }

    /// A link inside a cleaned folder must never lead the walk outside it.
    #[test]
    fn clean_deletes_exactly_what_the_scan_listed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("cache");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("old.tmp"), [0u8; 4]).unwrap();
        fs::write(root.join("sub/changed.tmp"), [0u8; 4]).unwrap();
        let t = Target {
            dirs: vec![root.clone()],
            ..Default::default()
        };
        let scan = run_with(&t, false, vec![]);
        assert_eq!(scan.plan.len(), 2);
        // After the scan: one new file appears, one listed file grows.
        fs::write(root.join("new.tmp"), [0u8; 4]).unwrap();
        fs::write(root.join("sub/changed.tmp"), [0u8; 9]).unwrap();
        let done = apply(&t, &scan);
        assert_eq!((done.files, done.bytes, done.skipped), (1, 4, 1));
        assert!(!root.join("old.tmp").exists());
        assert!(root.join("new.tmp").exists() && root.join("sub/changed.tmp").exists());
        assert!(root.exists(), "the cleaner's own folder stays");
    }

    #[test]
    fn clean_never_removes_a_folder_that_is_itself_a_root() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("a/b"));
        fs::create_dir_all(b.join("deep")).unwrap();
        fs::write(b.join("deep/x.tmp"), [0u8; 3]).unwrap();
        let t = Target {
            dirs: vec![a.clone(), b.clone()],
            ..Default::default()
        };
        let scan = run_with(&t, false, vec![]);
        apply(&t, &scan);
        assert!(!b.join("deep").exists(), "emptied folder removed");
        assert!(b.exists() && a.exists(), "roots stay");
    }

    #[test]
    fn exclusions_match_any_part_of_the_path() {
        let p = "c:\\users\\me\\appdata\\local\\steamapps\\x.tmp";
        assert!(excluded(p, "steam"));
        assert!(!excluded(p, "c:\\windows"));
    }

    /// Windows junctions (no admin needed) must never be followed out of a cleaned folder.
    #[cfg(windows)]
    #[test]
    fn never_follows_junctions_out_of_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, outside) = (tmp.path().join("cache"), tmp.path().join("precious"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("photo.jpg"), [1u8; 10]).unwrap();
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("link"))
            .arg(&outside)
            .status()
            .unwrap()
            .success();
        assert!(ok, "mklink /J failed");
        let t = Target {
            dirs: vec![root],
            ..Default::default()
        };
        let scan = run_with(&t, false, vec![]);
        assert!(scan.plan.is_empty());
        run_with(&t, true, vec![]);
        assert!(outside.join("photo.jpg").exists());
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_links_out_of_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, outside) = (tmp.path().join("cache"), tmp.path().join("precious"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("photo.jpg"), [1u8; 10]).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let t = Target {
            dirs: vec![root],
            ..Default::default()
        };
        run_with(&t, true, vec![]);
        assert!(outside.join("photo.jpg").exists());
    }
}
