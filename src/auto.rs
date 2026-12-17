//! Automation: smart cleaning, browser-close cleaning (the background helper),
//! scheduled cleaning, and the command-line modes they use.

use crate::{clean, settings, sys};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const TASK: &str = "Scour Scheduled Clean";

fn exe() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

/// Running from Downloads or Temp: background entries would break once the file moves.
pub fn runs_from_temporary_place() -> bool {
    let e = exe().to_lowercase();
    e.contains("\\downloads\\") || e.contains("\\temp\\")
}

fn set_run(name: &str, arg: Option<&str>) -> bool {
    match arg {
        Some(a) => crate::registry::set_string(RUN_KEY, name, &format!("\"{}\" {a}", exe())),
        None => crate::registry::delete_value(RUN_KEY, name),
    }
}

/// "Shred with Scour" in Explorer's right-click menu for files and folders (current user only).
fn shred_menu(on: bool) {
    for area in ["*", "Directory"] {
        let key = format!("HKCU\\Software\\Classes\\{area}\\shell\\ScourShred");
        if on {
            crate::registry::set_string(&key, "MUIVerb", "Shred with Scour");
            crate::registry::set_string(&key, "Icon", &exe());
            crate::registry::set_string(
                &format!("{key}\\command"),
                "",
                &format!("\"{}\" --shred \"%1\"", exe()),
            );
        } else {
            crate::registry::delete_tree(&key);
        }
    }
}

/// Note what the background helper did, for the status line in Settings and the Dashboard.
fn status(text: String) {
    sys::log(&format!("background: {text}"));
    settings::update(|st| {
        st.bg_status = text;
        st.bg_status_at = sys::now();
    });
}

/// Make Windows match the settings: background helper at sign-in, schedule task.
pub fn apply(s: &settings::Settings) -> Result<(), String> {
    if sys::portable_dir().is_some() {
        // Portable copies leave no traces in Windows: no sign-in entries, tasks or menus.
        if s.smart || s.browser_close || s.schedule != "off" || s.shred_menu {
            set_run("Scour", None);
            set_run("Scour Startup Clean", None);
            return Err("Portable mode: automatic cleaning and the Explorer menu need the installed version of Scour.".into());
        }
    }
    let bg = s.smart || s.browser_close;
    set_run("Scour", bg.then_some("--background"));
    if bg {
        let _ = sys::hidden(exe()).arg("--background").spawn(); // exits at once if already running
    }
    set_run(
        "Scour Startup Clean",
        (s.schedule == "logon").then_some("--clean"),
    );
    shred_menu(s.shred_menu);
    let _ = sys::run("schtasks.exe", &["/delete", "/tn", TASK, "/f"]);
    if s.schedule == "daily" || s.schedule == "weekly" {
        let trigger = if s.schedule == "daily" {
            "<ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>".to_string()
        } else {
            let day = match s.weekday.as_str() {
                "MON" => "Monday",
                "TUE" => "Tuesday",
                "WED" => "Wednesday",
                "THU" => "Thursday",
                "FRI" => "Friday",
                "SAT" => "Saturday",
                _ => "Sunday",
            };
            format!(
                "<ScheduleByWeek><WeeksInterval>1</WeeksInterval><DaysOfWeek><{day} /></DaysOfWeek></ScheduleByWeek>"
            )
        };
        let esc = |v: String| {
            v.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('"', "&quot;")
        };
        // XML instead of /tr: correct quoting, runs on battery, catches up on missed runs.
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><CalendarTrigger><StartBoundary>2026-01-01T{}:00</StartBoundary>{trigger}</CalendarTrigger></Triggers>
  <Settings>
    <StartWhenAvailable>true</StartWhenAvailable>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT1H</ExecutionTimeLimit>
  </Settings>
  <Actions><Exec><Command>{}</Command><Arguments>--clean</Arguments></Exec></Actions>
</Task>"#,
            esc(s.time.clone()),
            esc(exe())
        );
        let file = sys::data_dir().join("task.xml");
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(xml.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        std::fs::write(&file, utf16).map_err(|e| e.to_string())?;
        sys::run(
            "schtasks.exe",
            &[
                "/create",
                "/tn",
                TASK,
                "/xml",
                &file.to_string_lossy(),
                "/f",
            ],
        )
        .ok_or("Windows did not accept the schedule.")?;
    }
    Ok(())
}

/// `--clean`: clean the default items quietly and record it.
pub fn clean_now() {
    let Some(_lock) = clean::lock() else { return };
    let s = clean::run_defaults(true);
    clean::receipt("Automatic clean", &s);
    settings::update(|st| {
        st.total_cleaned += s.bytes;
        st.last_scan = sys::now();
        st.junk_found = 0;
    });
}

/// Is a browser running? Its profile lock file can't be opened while it is.
/// Returns the lock files to hold while cleaning, or None if it's in use.
pub fn browser_locks(browser: &str) -> Option<Vec<std::fs::File>> {
    let files: Vec<PathBuf> = if browser == "Firefox" {
        std::fs::read_dir(clean::firefox_profiles())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join("parent.lock"))
            .collect()
    } else {
        let dir = clean::CHROMIUM_BROWSERS
            .iter()
            .find(|(n, _)| *n == browser)?
            .1;
        vec![sys::env_path("LOCALAPPDATA").join(dir).join("lockfile")]
    };
    let mut held = vec![];
    for f in files.into_iter().filter(|f| f.exists()) {
        held.push(sys::try_lock(&f, false)?);
    }
    Some(held)
}

fn installed(browser: &str) -> bool {
    if browser == "Firefox" {
        return clean::firefox_profiles().is_dir();
    }
    clean::CHROMIUM_BROWSERS
        .iter()
        .any(|(n, d)| *n == browser && sys::env_path("LOCALAPPDATA").join(d).is_dir())
}

/// `--background`: the helper that runs while signed in.
pub fn background() {
    sys::install_crash_handler("background helper");
    // One helper at a time.
    let Some(_me) = sys::try_lock(&sys::data_dir().join("background.lock"), true) else {
        return;
    };
    let browsers = [
        "Google Chrome",
        "Microsoft Edge",
        "Brave",
        "Vivaldi",
        "Firefox",
    ];
    let mut was_open: HashMap<&str, bool> = HashMap::new();
    let asking = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut next_smart = sys::now() + 120;
    loop {
        let s = settings::load();
        if !s.smart && !s.browser_close {
            return;
        }
        if s.paused_until > sys::now() {
            std::thread::sleep(Duration::from_secs(60));
            continue;
        }
        // While Scour itself scans or cleans, it holds browser locks too, which would look
        // like the browser running and then closing: skip the check this round.
        let idle = if s.browser_close { clean::lock() } else { None };
        if let Some(_idle) = idle {
            for b in browsers.iter().filter(|b| installed(b)) {
                match browser_locks(b) {
                    None => {
                        was_open.insert(b, true);
                    }
                    Some(held) => {
                        // Let go of the profile locks before cleaning: the database cleaner
                        // takes them again itself, and our own open handle would make it
                        // think the browser is still running.
                        drop(held);
                        if was_open.insert(b, false) == Some(true) {
                            let freed: u64 = clean::browser_targets(b, s.browser_cookies)
                                .iter()
                                .map(|t| clean::run(t, true).bytes)
                                .sum();
                            settings::update(|st| st.total_cleaned += freed);
                        }
                    }
                }
            }
        }
        if s.smart && sys::now() >= next_smart {
            next_smart = sys::now() + 30 * 60;
            let junk = clean::run_defaults(false).bytes;
            settings::update(|st| st.junk_found = junk);
            status(format!("Checked for junk: {} found", crate::ui::size(junk)));
            let over = junk >= s.threshold_mb * 1024 * 1024;
            if over && s.smart_auto {
                clean_now();
            } else if over
                && sys::now() >= s.snooze_until
                && !asking.swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                // Ask on its own thread so browser watching keeps going.
                let asking = asking.clone();
                std::thread::spawn(move || {
                    let mb = junk / (1024 * 1024);
                    if sys::ask(&format!(
                        "Scour found {mb} MB of junk files.\n\nClean them now?\n(Choose No to be reminded again in 6 hours.)"
                    )) {
                        clean_now();
                    } else {
                        settings::update(|st| st.snooze_until = sys::now() + 6 * 3600);
                    }
                    asking.store(false, std::sync::atomic::Ordering::SeqCst);
                });
            }
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}
