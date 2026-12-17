//! Registry fixer: finds entries that point to programs which no longer exist.
//! Conservative by design: anything not provably missing is left alone, every
//! fix is preceded by a `.reg` backup, and each entry is re-checked right before
//! it is deleted. Uninstall entries, file types, COM and services are never touched.

#![cfg_attr(not(any(windows, scour_check)), allow(dead_code))] // engine is Windows-only

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Issue {
    pub category: &'static str,
    /// Full key, e.g. `HKCU\Software\...\Run`.
    pub key: String,
    /// Value to delete; `None` deletes the subkey `key` itself.
    pub value: Option<String>,
    /// What the scan saw; the fix only proceeds if it is unchanged.
    pub data: String,
    /// The missing file, shown to the user.
    pub file: String,
    pub on: bool,
}

pub struct FixReport {
    pub fixed: usize,
    pub skipped: usize,
    pub backup: PathBuf,
}

/// Expand `%VAR%` with the process environment; unknown vars are left as-is.
/// REG_SZ / REG_EXPAND_SZ bytes as text.
pub fn text(data: &[u8]) -> String {
    let w: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&w)
        .trim_end_matches('\0')
        .to_string()
}

/// Look up a value by name: (type, bytes).
pub fn get<'a>(
    vals: &'a [(String, u32, Vec<u8>)],
    name: &str,
) -> Option<&'a (String, u32, Vec<u8>)> {
    vals.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(name))
}

pub fn get_text(vals: &[(String, u32, Vec<u8>)], name: &str) -> String {
    get(vals, name)
        .filter(|v| v.1 == 1 || v.1 == 2)
        .map(|v| text(&v.2))
        .unwrap_or_default()
}

pub fn get_dword(vals: &[(String, u32, Vec<u8>)], name: &str) -> Option<u32> {
    get(vals, name)
        .filter(|v| v.1 == 4 && v.2.len() >= 4)
        .map(|v| u32::from_le_bytes([v.2[0], v.2[1], v.2[2], v.2[3]]))
}

pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        let Some(b) = rest[a + 1..].find('%') else {
            break;
        };
        let name = &rest[a + 1..a + 1 + b];
        out.push_str(&rest[..a]);
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => out.push_str(&v),
            _ => out.push_str(&rest[a..a + b + 2]),
        }
        rest = &rest[a + b + 2..];
    }
    out + rest
}

const EXTS: [&str; 5] = [".exe", ".bat", ".cmd", ".com", ".dll"];

/// The program path inside a command line, if it is a plain local `X:\` path.
pub fn program_path(cmd: &str) -> Option<String> {
    let s = expand(cmd.trim());
    let lower = s.to_ascii_lowercase();
    let p = if let Some(q) = s.strip_prefix('"') {
        q.split('"').next()?.to_string()
    } else if let Some(i) = lower
        .match_indices(".exe")
        .map(|(i, _)| i + 4)
        .find(|&e| matches!(lower.as_bytes().get(e), None | Some(b' ' | b',' | b'"')))
    {
        s[..i].to_string()
    } else if !s.contains(' ') || EXTS.iter().any(|e| lower.ends_with(e)) {
        s
    } else {
        return None; // can't tell where the path ends
    };
    candidate(&p).then_some(p)
}

/// MUI cache name `C:\dir\app.exe.FriendlyAppName` -> `C:\dir\app.exe`.
pub fn mui_path(name: &str) -> Option<String> {
    let p = name
        .strip_suffix(".FriendlyAppName")
        .or_else(|| name.strip_suffix(".ApplicationCompany"))?;
    candidate(p).then(|| p.to_string())
}

/// Only `X:\...` paths outside Windows, Store apps and OneDrive are ever judged.
fn candidate(p: &str) -> bool {
    let b = p.as_bytes();
    let shape = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    if !shape || p.contains('%') || p.contains('/') {
        return false;
    }
    let lower = p.to_ascii_lowercase();
    let under = |var: &str| {
        std::env::var(var)
            .is_ok_and(|v| !v.is_empty() && lower.starts_with(&v.to_ascii_lowercase()))
    };
    !lower.contains("\\windowsapps\\")
        && ![
            "WINDIR",
            "OneDrive",
            "OneDriveConsumer",
            "OneDriveCommercial",
        ]
        .into_iter()
        .any(under)
}

#[cfg(any(windows, scour_check))]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::Registry::*;

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APP_PATHS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths";
    const MUI: &str =
        "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache";
    const DRIVE_FIXED: u32 = 3;
    use crate::sys::wide;

    /// Missing only if the drive is a present fixed disk and Windows answers
    /// "file/path not found". Access denied, links and anything else: not missing.
    fn is_missing(p: &str) -> bool {
        let root = wide(&p[..3]);
        // SAFETY: NUL-terminated strings; no out-params.
        unsafe {
            if GetDriveTypeW(root.as_ptr()) != DRIVE_FIXED
                || GetFileAttributesW(root.as_ptr()) == INVALID_FILE_ATTRIBUTES
            {
                return false;
            }
            if GetFileAttributesW(wide(p).as_ptr()) != INVALID_FILE_ATTRIBUTES {
                return false;
            }
            matches!(GetLastError(), ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
        }
    }

    fn split(key: &str) -> (HKEY, &str) {
        let (root, rest) = key.split_once('\\').unwrap_or((key, ""));
        let h = match root.to_ascii_uppercase().as_str() {
            "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
            "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
            "HKCR" | "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
            "HKU" | "HKEY_USERS" => HKEY_USERS,
            // Unknown root: a null key makes every open fail instead of touching HKCU.
            _ => std::ptr::null_mut(),
        };
        (h, rest)
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: handle came from a successful RegOpenKeyExW.
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn open(key: &str, access: u32) -> Option<Key> {
        let (root, sub) = split(key);
        let mut h = std::ptr::null_mut();
        // SAFETY: valid root, NUL-terminated subkey, out-pointer to a local.
        let r = unsafe {
            RegOpenKeyExW(
                root,
                wide(sub).as_ptr(),
                0,
                access | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        (r == ERROR_SUCCESS).then_some(Key(h))
    }

    /// Every value of an open key as (name, type, raw bytes). Stops on any error,
    /// so a key deleted mid-scan can't loop; buffers are reused.
    fn enum_values(k: &Key) -> Vec<(String, u32, Vec<u8>)> {
        let mut out = vec![];
        let (mut name, mut data) = (vec![0u16; 16384], vec![0u8; 65536]);
        for i in 0.. {
            let (mut nl, mut dl, mut ty) = (name.len() as u32, data.len() as u32, 0u32);
            // SAFETY: buffers and their lengths match.
            let r = unsafe {
                RegEnumValueW(
                    k.0,
                    i,
                    name.as_mut_ptr(),
                    &mut nl,
                    std::ptr::null(),
                    &mut ty,
                    data.as_mut_ptr(),
                    &mut dl,
                )
            };
            match r {
                ERROR_SUCCESS => out.push((
                    String::from_utf16_lossy(&name[..nl as usize]),
                    ty,
                    data[..dl as usize].to_vec(),
                )),
                ERROR_MORE_DATA => {} // a value too large to be a path: leave it alone
                _ => break,
            }
        }
        out
    }

    /// (name, string data) for every value; non-string values get "".
    fn values(k: &Key) -> Vec<(String, String)> {
        enum_values(k)
            .into_iter()
            .map(|(n, ty, d)| {
                (
                    n,
                    if ty == REG_SZ || ty == REG_EXPAND_SZ {
                        text(&d)
                    } else {
                        String::new()
                    },
                )
            })
            .collect()
    }

    fn subkeys(k: &Key) -> Vec<String> {
        let mut out = vec![];
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut nl = name.len() as u32;
            // SAFETY: name buffer and length match; optional outputs are null.
            let r = unsafe {
                RegEnumKeyExW(
                    k.0,
                    i,
                    name.as_mut_ptr(),
                    &mut nl,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..nl as usize]));
        }
        out
    }

    /// Every value of a key as (name, type, raw bytes).
    pub fn read(key: &str) -> Vec<(String, u32, Vec<u8>)> {
        open(key, KEY_READ)
            .map(|k| enum_values(&k))
            .unwrap_or_default()
    }

    /// Delete a key and everything in it. Missing already counts as done.
    pub fn delete_tree(key: &str) -> bool {
        let Some((parent, child)) = key.rsplit_once('\\') else {
            return false;
        };
        let Some(k) = open(parent, KEY_ALL_ACCESS) else {
            return true;
        };
        // SAFETY: open key, NUL-terminated subkey name.
        matches!(
            unsafe { RegDeleteTreeW(k.0, wide(child).as_ptr()) },
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND
        )
    }

    /// Empty a key (its values and subkeys), keeping the key itself.
    pub fn clear_key(key: &str) -> bool {
        let Some(k) = open(key, KEY_ALL_ACCESS) else {
            return true;
        };
        // SAFETY: open key; a null subkey means "this key's contents".
        unsafe { RegDeleteTreeW(k.0, std::ptr::null()) == ERROR_SUCCESS }
    }

    /// Export a key to a .reg file (backup before clearing).
    pub fn export(key: &str, file: &std::path::Path) -> bool {
        reg(&[
            "export".as_ref(),
            key.as_ref(),
            file.as_os_str(),
            "/y".as_ref(),
            "/reg:64".as_ref(),
        ]) && std::fs::metadata(file).is_ok_and(|m| m.len() > 0)
    }

    pub fn subkeys_of(key: &str) -> Vec<String> {
        open(key, KEY_READ).map(|k| subkeys(&k)).unwrap_or_default()
    }

    pub fn key_exists(key: &str) -> bool {
        open(key, KEY_READ).is_some()
    }

    /// Create the key if needed and write a value of the given type.
    fn set_value(key: &str, name: &str, ty: u32, data: &[u8]) -> bool {
        let (root, sub) = split(key);
        let mut h = std::ptr::null_mut();
        // SAFETY: valid root, NUL-terminated subkey, out-pointers to locals.
        let r = unsafe {
            RegCreateKeyExW(
                root,
                wide(sub).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_WOW64_64KEY,
                std::ptr::null(),
                &mut h,
                std::ptr::null_mut(),
            )
        };
        if r != ERROR_SUCCESS {
            return false;
        }
        let k = Key(h);
        // SAFETY: open key, NUL-terminated name, data slice with its length.
        unsafe {
            RegSetValueExW(
                k.0,
                wide(name).as_ptr(),
                0,
                ty,
                data.as_ptr(),
                data.len() as u32,
            ) == ERROR_SUCCESS
        }
    }

    pub fn set_binary(key: &str, name: &str, data: &[u8]) -> bool {
        set_value(key, name, REG_BINARY, data)
    }

    pub fn set_dword(key: &str, name: &str, value: u32) -> bool {
        set_value(key, name, REG_DWORD, &value.to_le_bytes())
    }

    pub fn set_string(key: &str, name: &str, value: &str) -> bool {
        let bytes: Vec<u8> = value
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        set_value(key, name, REG_SZ, &bytes)
    }

    /// Delete one value. Missing already counts as done.
    pub fn delete_value(key: &str, name: &str) -> bool {
        let Some(k) = open(key, KEY_SET_VALUE) else {
            return true;
        };
        // SAFETY: open key, NUL-terminated value name.
        matches!(
            unsafe { RegDeleteValueW(k.0, wide(name).as_ptr()) },
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND
        )
    }

    fn default_value(key: &str) -> Option<String> {
        let k = open(key, KEY_READ)?;
        values(&k)
            .into_iter()
            .find(|(n, _)| n.is_empty())
            .map(|(_, d)| d)
    }

    pub fn scan() -> Vec<Issue> {
        let mut out = vec![];
        let mut add = |category, key: &str, value, data: String, file| {
            out.push(Issue {
                category,
                key: key.to_string(),
                value,
                data,
                file,
                on: true,
            });
        };
        for key in [
            format!("HKCU\\{RUN}"),
            format!("HKLM\\{RUN}"),
            format!("HKLM\\{RUN32}"),
        ] {
            let Some(k) = open(&key, KEY_READ) else {
                continue;
            };
            for (name, data) in values(&k) {
                if let Some(p) = program_path(&data).filter(|p| is_missing(p)) {
                    add("Startup entry", &key, Some(name), data, p);
                }
            }
        }
        for root in [
            "HKCU\\Software",
            "HKLM\\Software",
            "HKLM\\Software\\WOW6432Node",
        ] {
            let key = format!("{root}{}", &APP_PATHS["Software".len()..]);
            let Some(k) = open(&key, KEY_READ) else {
                continue;
            };
            for sub in subkeys(&k) {
                let full = format!("{key}\\{sub}");
                let Some(d) = default_value(&full).filter(|d| !d.is_empty()) else {
                    continue;
                };
                if let Some(p) = program_path(&d).filter(|p| is_missing(p)) {
                    add("Application path", &full, None, d, p);
                }
            }
        }
        let key = format!("HKCU\\{MUI}");
        if let Some(k) = open(&key, KEY_READ) {
            for (name, data) in values(&k) {
                if let Some(p) = mui_path(&name).filter(|p| is_missing(p)) {
                    add("Program name cache", &key, Some(name), data, p);
                }
            }
        }
        out
    }

    fn reg(args: &[&std::ffi::OsStr]) -> bool {
        let exe = crate::sys::env_path("WINDIR").join("System32\\reg.exe");
        crate::sys::hidden(exe)
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    }

    fn backup_dir() -> PathBuf {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // shortcut: ignores a Documents folder redirected elsewhere; the app's "Open backups" button finds it either way.
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join("Documents\\Scour Backups")
            .join(format!("registry-{secs}"))
    }

    pub fn fix(issues: &[Issue]) -> Result<FixReport, String> {
        let picked: Vec<&Issue> = issues.iter().filter(|i| i.on).collect();
        let dir = backup_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not create the backup folder: {e}"))?;
        let mut keys: Vec<&str> = picked.iter().map(|i| i.key.as_str()).collect();
        keys.sort();
        keys.dedup();
        for (n, key) in keys.iter().enumerate() {
            let file = dir.join(format!("{}.reg", n + 1));
            let ok = reg(&[
                "export".as_ref(),
                key.as_ref(),
                file.as_os_str(),
                "/y".as_ref(),
                "/reg:64".as_ref(),
            ]) && std::fs::metadata(&file).is_ok_and(|m| m.len() > 0);
            if !ok {
                return Err(format!("Backup of {key} failed, so nothing was changed."));
            }
        }
        let (mut fixed, mut skipped) = (0, 0);
        for i in picked {
            let r = match &i.value {
                Some(v) => open(&i.key, KEY_READ | KEY_SET_VALUE)
                    .filter(|k| values(k).iter().any(|(n, d)| n == v && *d == i.data))
                    // SAFETY: open key, NUL-terminated value name.
                    .map(|k| unsafe { RegDeleteValueW(k.0, wide(v).as_ptr()) }),
                None => {
                    let (parent, child) = i.key.rsplit_once('\\').unwrap_or_default();
                    (default_value(&i.key).as_deref() == Some(i.data.as_str()))
                        .then(|| open(parent, KEY_ALL_ACCESS))
                        .flatten()
                        // SAFETY: open key, NUL-terminated subkey name.
                        .map(|k| unsafe { RegDeleteTreeW(k.0, wide(child).as_ptr()) })
                }
            };
            if r == Some(ERROR_SUCCESS) {
                fixed += 1
            } else {
                skipped += 1
            }
        }
        Ok(FixReport {
            fixed,
            skipped,
            backup: dir,
        })
    }

    /// Re-import every `.reg` file of a backup folder.
    pub fn restore(dir: &std::path::Path) -> Result<(), String> {
        let files = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
        for f in files
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "reg"))
        {
            if !reg(&["import".as_ref(), f.as_os_str(), "/reg:64".as_ref()]) {
                return Err(format!(
                    "Could not restore {}. Run Scour as administrator and try again.",
                    f.display()
                ));
            }
        }
        Ok(())
    }
}

#[cfg(any(windows, scour_check))]
pub use win::{
    clear_key, delete_tree, delete_value, export, fix, key_exists, read, restore, scan, set_binary,
    set_dword, set_string, subkeys_of,
};

#[cfg(not(any(windows, scour_check)))]
pub fn read(_: &str) -> Vec<(String, u32, Vec<u8>)> {
    vec![]
}
#[cfg(not(any(windows, scour_check)))]
pub fn subkeys_of(_: &str) -> Vec<String> {
    vec![]
}
#[cfg(not(any(windows, scour_check)))]
pub fn key_exists(_: &str) -> bool {
    false
}
#[cfg(not(any(windows, scour_check)))]
pub fn set_binary(_: &str, _: &str, _: &[u8]) -> bool {
    false
}
#[cfg(not(any(windows, scour_check)))]
pub fn set_dword(_: &str, _: &str, _: u32) -> bool {
    false
}

#[cfg(not(any(windows, scour_check)))]
pub fn set_string(_: &str, _: &str, _: &str) -> bool {
    false
}
#[cfg(not(any(windows, scour_check)))]
pub fn delete_value(_: &str, _: &str) -> bool {
    true
}
#[cfg(not(any(windows, scour_check)))]
pub fn delete_tree(_: &str) -> bool {
    true
}
#[cfg(not(any(windows, scour_check)))]
pub fn clear_key(_: &str) -> bool {
    false
}
#[cfg(not(any(windows, scour_check)))]
pub fn export(_: &str, _: &std::path::Path) -> bool {
    false
}
#[cfg(not(any(windows, scour_check)))]
pub fn scan() -> Vec<Issue> {
    vec![]
}
#[cfg(not(any(windows, scour_check)))]
pub fn fix(_: &[Issue]) -> Result<FixReport, String> {
    Err("Registry fixing only works on Windows.".into())
}
#[cfg(not(any(windows, scour_check)))]
pub fn restore(_: &std::path::Path) -> Result<(), String> {
    Err("Registry fixing only works on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_path_extraction() {
        let p = |s| program_path(s);
        assert_eq!(
            p(r#""C:\Program Files\App\app.exe" --min"#).as_deref(),
            Some(r"C:\Program Files\App\app.exe")
        );
        assert_eq!(
            p(r"C:\Tools\x.EXE /quiet").as_deref(),
            Some(r"C:\Tools\x.EXE")
        );
        assert_eq!(p(r"C:\x\foo.exe.config\a b"), None); // ".exe" mid-name, then spaces
        assert_eq!(p(r"C:\Tools\run.bat -silent"), None); // arguments, unclear end
        assert_eq!(p(r"C:\Tools\run.bat").as_deref(), Some(r"C:\Tools\run.bat"));
        assert_eq!(p("ctfmon.exe"), None); // relative
        assert_eq!(p(r"\\server\share\a.exe"), None); // network
        assert_eq!(p(r"%NOPE_NOT_SET%\a.exe"), None); // unknown var
        assert_eq!(p(r"C:\Program Files\WindowsApps\x\a.exe"), None); // Store app
    }

    #[test]
    fn mui_names() {
        assert_eq!(
            mui_path(r"C:\a\b.exe.FriendlyAppName").as_deref(),
            Some(r"C:\a\b.exe")
        );
        assert_eq!(
            mui_path(r"C:\a\b.exe.ApplicationCompany").as_deref(),
            Some(r"C:\a\b.exe")
        );
        assert_eq!(mui_path(r"@C:\Windows\system32\shell32.dll,-1"), None);
        assert_eq!(mui_path(r"C:\a\b.exe.Other"), None);
    }
}
