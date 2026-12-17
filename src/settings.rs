//! User settings, saved as JSON in %LOCALAPPDATA%\Scour\settings.json.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// File format version, so later releases can read and migrate older files.
    pub version: u32,
    pub smart: bool,
    pub smart_auto: bool,
    pub threshold_mb: u64,
    /// "off", "daily", "weekly" or "logon".
    pub schedule: String,
    /// "HH:MM".
    pub time: String,
    /// "MON".."SUN".
    pub weekday: String,
    pub browser_close: bool,
    pub browser_cookies: bool,
    pub last_scan: u64,
    pub total_cleaned: u64,
    pub junk_found: u64,
    pub snooze_until: u64,
    /// Background helper paused until this time (0 = running).
    pub paused_until: u64,
    pub bg_status: String,
    pub bg_status_at: u64,
    /// Lines of text: any file path containing one of them is never cleaned.
    pub exclusions: Vec<String>,
    pub update_check: bool,
    pub last_update_check: u64,
    pub latest_version: String,
    pub latest_url: String,
    /// Newest crash file already reported to the user (its timestamp).
    pub seen_crash: u64,
    /// Unlocks high-impact items: saved passwords, shellbags, deep scan, free-space wiping, chaff.
    pub expert: bool,
    /// Overwrite deleted rows inside browser databases (SQLite secure_delete).
    pub secure_delete: bool,
    /// Cookie domains kept when cookies are cleaned (e.g. "google.com").
    pub cookie_keep: Vec<String>,
    /// Extra folders whose contents are cleaned (Custom Clean > Custom).
    pub custom_paths: Vec<String>,
    /// "Shred with Scour" in Explorer's right-click menu.
    pub shred_menu: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: 1,
            smart: false,
            smart_auto: false,
            threshold_mb: 500,
            schedule: "off".into(),
            time: "20:00".into(),
            weekday: "SUN".into(),
            browser_close: false,
            browser_cookies: false,
            last_scan: 0,
            total_cleaned: 0,
            junk_found: 0,
            snooze_until: 0,
            paused_until: 0,
            bg_status: String::new(),
            bg_status_at: 0,
            exclusions: vec![],
            update_check: true,
            last_update_check: 0,
            latest_version: String::new(),
            latest_url: String::new(),
            seen_crash: 0,
            expert: false,
            secure_delete: true,
            cookie_keep: vec![],
            custom_paths: vec![],
            shred_menu: false,
        }
    }
}

fn path() -> std::path::PathBuf {
    crate::sys::data_dir().join("settings.json")
}

/// None when the file exists but can't be read: callers must then not overwrite it.
fn load_checked() -> Option<Settings> {
    match std::fs::read(path()) {
        Ok(b) => serde_json::from_slice(&b).ok(),
        Err(_) => Some(Settings::default()),
    }
}

pub fn load() -> Settings {
    load_checked().unwrap_or_default()
}

/// Write to a temporary file, then swap it in, so a reader never sees a half-written file.
pub fn save(s: &Settings) {
    let (p, tmp) = (path(), path().with_extension("json.tmp"));
    if let Ok(j) = serde_json::to_vec_pretty(s)
        && std::fs::write(&tmp, j).is_ok()
    {
        let _ = std::fs::rename(&tmp, &p);
    }
}

/// Re-read, change, write: the app, the background helper and scheduled cleans share the file.
/// Serialized with a lock; never writes over a file it couldn't read (that would lose exclusions).
pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let lock_path = crate::sys::data_dir().join("settings.lock");
    let mut lock = None;
    for _ in 0..100 {
        lock = crate::sys::try_lock(&lock_path, true);
        if lock.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let Some(lock) = lock else {
        // Another Scour process kept the lock for 2 s: don't risk writing over its change.
        crate::sys::log("settings are busy; change not saved");
        return load();
    };
    let Some(mut s) = load_checked() else {
        crate::sys::log("settings.json could not be read; not overwriting it");
        return Settings::default();
    };
    f(&mut s);
    save(&s);
    drop(lock);
    s
}
