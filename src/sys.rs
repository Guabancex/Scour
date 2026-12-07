//! Small Windows helpers: hidden commands, PowerShell, admin relaunch, logs and crash files,
//! CPU/RAM, Recycle Bin, message box.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// GitHub `owner/repo`, set by the release build (CI). Empty in local builds: no update checks, no issue links.
pub const REPO: &str = match option_env!("SCOUR_REPO") {
    Some(r) => r,
    None => "",
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn hidden(exe: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    c
}

/// Run a program without a console window; stdout on success.
pub fn run(exe: &str, args: &[&str]) -> Option<String> {
    let out = hidden(exe).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Run a program without a console window; stdout whatever the exit code.
pub fn output(exe: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = hidden(exe).args(args).output().ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

/// Run a PowerShell command (passed inline, never as a script file); stdout (UTF-8) on success.
/// Only used where Windows has no simple native call: scheduled tasks, Store apps, Windows Update, restore-point list.
pub fn ps(script: &str) -> Option<String> {
    let full = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; {script}"
    );
    run(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &full],
    )
}

/// Quote a string for a single-quoted PowerShell literal. PowerShell also treats the
/// curly quotes U+2018..U+201B as single quotes, so each one is doubled too.
pub fn ps_quote(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out + "'"
}

pub fn env_path(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_default()
}

/// Settings, logs and backups: %LOCALAPPDATA%\Scour (local, so nothing syncs between PCs).
pub fn data_dir() -> PathBuf {
    let d = portable_dir().unwrap_or_else(|| env_path("LOCALAPPDATA").join("Scour"));
    if !d.exists() {
        let _ = std::fs::create_dir_all(&d);
        // One-time move from v2.0's roaming folder.
        let old = env_path("APPDATA").join("Scour").join("settings.json");
        if old.is_file() {
            let _ = std::fs::copy(&old, d.join("settings.json"));
        }
    }
    d
}

/// Portable mode: a file named `portable.txt` next to Scour.exe keeps all data in a
/// `Scour` folder beside it (for USB sticks). Background cleaning is not offered then.
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join("portable.txt")
        .is_file()
        .then(|| dir.join("Scour"))
}

pub fn logs_dir() -> PathBuf {
    let d = data_dir().join("logs");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Append a line to the local log (rotates at 1 MB). Never leaves the PC.
pub fn log(line: &str) {
    let f = logs_dir().join("scour.log");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::rename(&f, logs_dir().join("scour.old.log"));
    }
    if let Ok(mut h) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
    {
        let _ = writeln!(h, "{} {line}", now());
    }
}

/// Write a crash file on panic (app and background helper alike).
pub fn install_crash_handler(role: &'static str) {
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!(
            "Scour {VERSION} ({role}) crashed\n{}\n{info}\n\n{bt}",
            diagnostics()
        );
        let _ = std::fs::write(
            logs_dir().join(format!("crash-{}.txt", now())),
            redact(&text),
        );
        log(&format!("crash ({role}): {info}"));
    }));
}

/// Replace the user's own folder name in text, so shared reports don't reveal it.
pub fn redact(text: &str) -> String {
    let home = env_path("USERPROFILE").display().to_string();
    if home.len() <= 3 {
        return text.to_string();
    }
    // Case-insensitive, like Windows paths ("C:\USERS\Bob" is the same folder).
    let (lower, needle) = (text.to_lowercase(), home.to_lowercase());
    if lower.len() != text.len() {
        return text.replace(&home, "%USERPROFILE%"); // lowercasing changed byte offsets
    }
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in lower.match_indices(&needle) {
        out.push_str(&text[last..i]);
        out.push_str("%USERPROFILE%");
        last = i + needle.len();
    }
    out + &text[last..]
}

/// Version, Windows build, scaling: what a bug report needs. Nothing personal.
pub fn diagnostics() -> String {
    let v = crate::registry::read("HKLM\\Software\\Microsoft\\Windows NT\\CurrentVersion");
    let build = crate::registry::get_text(&v, "CurrentBuild");
    let name = crate::registry::get_text(&v, "DisplayVersion");
    format!(
        "Scour {VERSION}\nWindows build {build} {name}\nAdministrator: {}",
        is_admin()
    )
}

/// The newest crash file, if any.
pub fn last_crash() -> Option<(PathBuf, String)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(logs_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("crash-"))
        })
        .collect();
    files.sort();
    let p = files.pop()?;
    let t = std::fs::read_to_string(&p).ok()?;
    Some((p, t))
}

/// Percent-encode text for a URL query value.
pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn open_url(url: &str) {
    let _ = hidden("explorer.exe").arg(url).spawn();
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn ago(secs: u64) -> String {
    let d = now().saturating_sub(secs);
    match d {
        _ if secs == 0 => "Never".into(),
        0..=119 => "Just now".into(),
        120..=7199 => format!("{} min ago", d / 60),
        7200..=172_799 => format!("{} hours ago", d / 3600),
        _ => format!("{} days ago", d / 86_400),
    }
}

/// Parse PowerShell `ConvertTo-Json -InputObject @(...)` output into a list.
pub fn json_list(text: &str) -> Vec<serde_json::Value> {
    match serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) {
        Ok(serde_json::Value::Array(a)) => a,
        Ok(serde_json::Value::Null) | Err(_) => vec![],
        Ok(v) => vec![v],
    }
}

/// Exclusive lock on a file: held while the returned handle lives.
/// Used so cleans never overlap, and to tell whether a browser still holds its profile.
pub fn try_lock(path: &Path, create: bool) -> Option<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true).write(true).create(create);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 0);
    o.open(path).ok()
}

/// Run one admin task by relaunching Scour itself as administrator (one UAC prompt).
/// The task travels as plain arguments; no script is written or run. Ok(output) or Err(reason).
pub fn run_elevated(task: &str, args: &[String]) -> Result<String, String> {
    let out = data_dir().join(format!("elevated-{}-{}.txt", std::process::id(), now()));
    let _ = std::fs::remove_file(&out);
    let mut params = vec![
        quote("--elevated"),
        quote(task),
        quote(&out.to_string_lossy()),
    ];
    params.extend(args.iter().map(|a| quote(a)));
    if !shell_runas(&params.join(" ")) {
        return Err("Administrator permission was not given.".into());
    }
    let text = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    match text.split_once('\n') {
        Some(("OK", rest)) => Ok(rest.to_string()),
        Some(("ERR", e)) => Err(e.trim().to_string()),
        _ => Err("The administrator task did not finish.".into()),
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', ""))
}

/// Restart the whole app as administrator. The new copy is told who asked, so it can warn
/// when the administrator is a different Windows account (it would clean that account's files).
pub fn relaunch_as_admin() -> bool {
    let me = std::env::var("USERNAME").unwrap_or_default();
    shell_runas_nowait(&format!("--from-user {}", quote(&me)))
}

/// Set when this copy was restarted as administrator by a different Windows account.
pub fn other_user_warning() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--from-user")?;
    let from = args.get(i + 1)?;
    let me = std::env::var("USERNAME").unwrap_or_default();
    (!from.eq_ignore_ascii_case(&me)).then(|| {
        format!("Scour is running as the administrator account \"{me}\", not \"{from}\". Cleaning now affects {me}'s files and settings. To clean {from}'s files, close this window and run Scour normally.")
    })
}

#[cfg(any(windows, scour_check))]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::SystemInformation::*;
    use windows_sys::Win32::System::Threading::{GetSystemTimes, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn is_admin() -> bool {
        // SAFETY: no arguments.
        unsafe { IsUserAnAdmin() != 0 }
    }

    fn runas(params: &str, wait: bool) -> bool {
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let (verb, file, par) = (wide("runas"), wide(&exe), wide(params));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: par.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: strings outlive the call; info is a sized struct.
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return false; // includes the user pressing No on the UAC prompt
        }
        if !info.hProcess.is_null() {
            // SAFETY: process handle from ShellExecuteExW, closed once.
            unsafe {
                if wait {
                    WaitForSingleObject(info.hProcess, INFINITE);
                }
                CloseHandle(info.hProcess);
            }
        }
        true
    }

    pub fn shell_runas(params: &str) -> bool {
        runas(params, true)
    }

    pub fn shell_runas_nowait(params: &str) -> bool {
        runas(params, false)
    }

    pub fn ram_percent() -> f32 {
        let mut m = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: sized out-struct.
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            0.0
        } else {
            m.dwMemoryLoad as f32 / 100.0
        }
    }

    fn ft(f: FILETIME) -> u64 {
        (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
    }

    /// (idle, total) CPU time; diff two samples for a percentage.
    pub fn cpu_times() -> (u64, u64) {
        let z = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut i, mut k, mut u) = (z, z, z);
        // SAFETY: three valid out-pointers.
        unsafe { GetSystemTimes(&mut i, &mut k, &mut u) };
        (ft(i), ft(k) + ft(u)) // kernel time includes idle
    }

    /// Send files/folders to the Recycle Bin. True if all went.
    pub fn recycle(paths: &[&Path]) -> bool {
        let mut from: Vec<u16> = vec![];
        for p in paths {
            from.extend(p.as_os_str().to_string_lossy().encode_utf16());
            from.push(0);
        }
        from.push(0);
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            // WANTNUKEWARNING: ask before a permanent delete (network drive, full bin).
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING) as u16,
            ..Default::default()
        };
        // SAFETY: double-NUL-terminated list kept alive for the call.
        unsafe { SHFileOperationW(&mut op) == 0 && op.fAnyOperationsAborted == 0 }
    }

    /// Empty the clipboard (preview: 1 item if it holds anything).
    pub fn clipboard(delete: bool) -> crate::clean::Stats {
        use windows_sys::Win32::System::DataExchange::*;
        let mut s = crate::clean::Stats::default();
        // SAFETY: plain calls; the clipboard is closed again before returning.
        unsafe {
            if CountClipboardFormats() == 0 {
                return s;
            }
            s.files = 1;
            if delete && (OpenClipboard(std::ptr::null_mut()) == 0 || EmptyClipboard() == 0) {
                s.files = 0;
                s.skipped = 1;
            }
            CloseClipboard();
        }
        s
    }

    /// Show output when started from a terminal (the app itself has no console window).
    pub fn attach_console() {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: plain call.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }

    pub fn info(text: &str) {
        // SAFETY: NUL-terminated strings, no owner window.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(text).as_ptr(),
                wide("Scour").as_ptr(),
                MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
            )
        };
    }

    pub fn ask(text: &str) -> bool {
        let flags = MB_YESNO | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND;
        // SAFETY: NUL-terminated strings, no owner window.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(text).as_ptr(),
                wide("Scour").as_ptr(),
                flags,
            ) == IDYES
        }
    }
}

#[cfg(any(windows, scour_check))]
pub use win::*;

#[cfg(not(any(windows, scour_check)))]
mod other {
    use super::*;
    pub fn is_admin() -> bool {
        false
    }
    pub fn shell_runas(_: &str) -> bool {
        false
    }
    pub fn shell_runas_nowait(_: &str) -> bool {
        false
    }
    pub fn ram_percent() -> f32 {
        0.0
    }
    pub fn cpu_times() -> (u64, u64) {
        (0, 0)
    }
    pub fn recycle(paths: &[&Path]) -> bool {
        paths.iter().all(|p| {
            if p.is_dir() {
                std::fs::remove_dir_all(p).is_ok()
            } else {
                std::fs::remove_file(p).is_ok()
            }
        })
    }
    pub fn ask(_: &str) -> bool {
        false
    }
    pub fn clipboard(_: bool) -> crate::clean::Stats {
        crate::clean::Stats::default()
    }
    pub fn attach_console() {}
    pub fn info(_: &str) {}
}

#[cfg(not(any(windows, scour_check)))]
pub use other::*;

#[cfg(test)]
mod tests {
    #[test]
    fn powershell_quoting_doubles_every_kind_of_single_quote() {
        assert_eq!(
            super::ps_quote("Bob\u{2019}s 'App'"),
            "'Bob\u{2019}\u{2019}s ''App'''"
        );
    }

    #[test]
    fn url_encoding() {
        assert_eq!(super::url_encode("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }
}
