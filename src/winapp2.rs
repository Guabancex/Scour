//! Community cleaning rules from Winapp2.ini (https://github.com/MoscaDotTo/Winapp2), the list
//! CCleaner and BleachBit users maintain. Downloaded only when you press the button in Settings,
//! stored in Scour's folder, and shown under "Community" (never ticked by default).
//! Only file rules are used: registry rules are ignored, and any entry with exclusions is skipped
//! (Scour can't honour them exactly, so it doesn't guess).

use crate::{clean, sys};
use std::path::PathBuf;

const HOST: &str = "raw.githubusercontent.com";
const PATH: &str = "/MoscaDotTo/Winapp2/master/Winapp2.ini";

fn file() -> PathBuf {
    sys::data_dir().join("winapp2.ini")
}

pub fn downloaded() -> Option<u64> {
    std::fs::metadata(file()).ok().map(|m| m.len())
}

/// Download the latest list (about 1–2 MB). Returns how many rules apply to this PC.
pub fn download() -> Result<usize, String> {
    let body = crate::updater::get(HOST, PATH, 8 << 20)
        .ok_or("Couldn't download the community list. Check your internet connection.")?;
    let text = String::from_utf8_lossy(&body);
    if !text.contains("FileKey1=") {
        return Err("The downloaded list didn't look right, so it wasn't used.".into());
    }
    std::fs::write(file(), text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(load().len())
}

/// Folders a community rule may never empty wholesale.
pub(crate) fn too_broad(dir: &str) -> bool {
    let l = dir.trim_end_matches('\\').to_lowercase();
    let roots: Vec<String> = [
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "WINDIR",
        "SystemDrive",
    ]
    .iter()
    .map(|v| {
        sys::env_path(v)
            .to_string_lossy()
            .trim_end_matches('\\')
            .to_lowercase()
    })
    .collect();
    let home = sys::env_path("USERPROFILE")
        .to_string_lossy()
        .to_lowercase();
    l.len() <= 3
        || roots.contains(&l)
        || [
            "documents",
            "desktop",
            "pictures",
            "music",
            "videos",
            "downloads",
        ]
        .iter()
        .any(|d| l == format!("{home}\\{d}"))
}

/// Winapp2 path variables that aren't environment variables.
pub(crate) fn expand(p: &str) -> String {
    let home = sys::env_path("USERPROFILE").display().to_string();
    let mut s = p.to_string();
    for (k, v) in [
        (
            "%CommonAppData%",
            sys::env_path("ProgramData").display().to_string(),
        ),
        ("%LocalLowAppData%", format!("{home}\\AppData\\LocalLow")),
        ("%Documents%", format!("{home}\\Documents")),
        ("%Pictures%", format!("{home}\\Pictures")),
        ("%Music%", format!("{home}\\Music")),
        ("%Video%", format!("{home}\\Videos")),
        (
            "%ProgramFiles%",
            sys::env_path("ProgramFiles").display().to_string(),
        ),
    ] {
        // ASCII-only lowercasing keeps byte offsets valid for any path text.
        let lower = s.to_ascii_lowercase();
        if let Some(i) = lower.find(&k.to_ascii_lowercase()) {
            s = format!("{}{v}{}", &s[..i], &s[i + k.len()..]);
        }
    }
    crate::registry::expand(&s)
}

pub(crate) fn exists(p: &str) -> bool {
    let e = expand(p);
    if e.contains('*') {
        return !clean::expand_dirs(std::path::Path::new(&e)).is_empty();
    }
    std::path::Path::new(&e).exists()
}

/// Parse the downloaded list into Scour items (only apps found on this PC).
pub fn load() -> Vec<clean::Target> {
    let Ok(text) = std::fs::read_to_string(file()) else {
        return vec![];
    };
    parse(&text, exists, crate::registry::key_exists)
}

pub fn parse(
    text: &str,
    file_exists: impl Fn(&str) -> bool,
    key_exists: impl Fn(&str) -> bool,
) -> Vec<clean::Target> {
    let mut out = vec![];
    let mut sections: Vec<(String, Vec<(String, String)>)> = vec![];
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            sections.push((
                line[1..line.len() - 1].trim_end_matches(" *").to_string(),
                vec![],
            ));
        } else if let (Some((k, v)), Some(sec)) = (line.split_once('='), sections.last_mut()) {
            sec.1.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    for (name, kv) in sections {
        // "Detect" must not also match "DetectFile": a key is the name plus an optional number.
        let get = |p: &str| {
            kv.iter()
                .filter(|(k, _)| {
                    k.len() >= p.len()
                        && k[..p.len()].eq_ignore_ascii_case(p)
                        && k[p.len()..].chars().all(|c| c.is_ascii_digit())
                })
                .map(|(_, v)| v.clone())
                .collect::<Vec<_>>()
        };
        if !get("ExcludeKey").is_empty() || !get("Warning").is_empty() {
            continue;
        }
        let detect_files = get("DetectFile");
        let detect_keys = get("Detect");
        let detected = (detect_files.is_empty() && detect_keys.iter().all(|k| k.is_empty()))
            || detect_files.iter().any(|f| file_exists(f))
            || detect_keys
                .iter()
                .filter(|k| !k.is_empty())
                .any(|k| key_exists(k));
        if !detected {
            continue;
        }
        let mut pats = vec![];
        for fk in get("FileKey") {
            let parts: Vec<&str> = fk.split('|').collect();
            let dir = expand(parts[0]);
            let globs: Vec<String> = parts
                .get(1)
                .unwrap_or(&"*.*")
                .split(';')
                .map(|g| {
                    if g == "*.*" {
                        "*".to_string()
                    } else {
                        g.to_string()
                    }
                })
                .collect();
            let recurse = parts
                .get(2)
                .is_some_and(|f| f.to_uppercase().contains("RECURSE"));
            let abs = dir.len() > 3 && dir.as_bytes()[1] == b':' && !dir.contains('%');
            // Never empty a whole top-level folder, recursively or not.
            if !abs
                || (globs.iter().any(|g| g == "*") && too_broad(&dir))
                || too_broad(&dir) && recurse
            {
                pats.clear();
                break;
            }
            pats.push((PathBuf::from(dir), globs, recurse));
        }
        if pats.is_empty() {
            continue;
        }
        let id = format!(
            "winapp2-{}",
            name.to_lowercase()
                .replace(|c: char| !c.is_ascii_alphanumeric(), "-")
        );
        let note = format!(
            "From the community Winapp2.ini list ({}). Press Analyze and check the file list before cleaning.",
            get("Section")
                .first()
                .cloned()
                .unwrap_or_else(|| "app cache".into())
        );
        out.push(clean::community(id, name, note, pats));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_rules_and_skips_unsafe_ones() {
        let ini = "[Foo Cache *]\nSection=Apps\nDetectFile=C:\\Foo\nFileKey1=C:\\Foo\\Cache|*.*|RECURSE\nFileKey2=C:\\Foo\\Logs|*.log;*.txt\n\n\
                   [Bar *]\nDetect=HKCU\\Software\\Bar\nFileKey1=C:\\Bar\\Temp|*.tmp\nExcludeKey1=FILE|C:\\Bar\\Temp\\|keep.tmp\n\n\
                   [Missing *]\nDetectFile=C:\\Nope\nFileKey1=C:\\Nope\\x|*.*\n\n\
                   [Relative *]\nFileKey1=%NOT_SET_ANYWHERE%\\x|*.*\n";
        let t = super::parse(ini, |f| f.starts_with("C:\\Foo"), |_| true);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].name, "Foo Cache");
        assert_eq!(t[0].patterns.len(), 2);
        assert_eq!(t[0].patterns[1].1, ["*.log", "*.txt"]);
        assert!(t[0].patterns[0].2);
    }
}
