//! Uninstaller: desktop programs (Uninstall registry keys) and Store apps.

use crate::{registry, sys};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub enum Kind {
    Desktop {
        key: String,
        uninstall: String,
        msi: Option<String>,
        /// Lower-case paths this entry points at (install folder, uninstaller, icon).
        paths: Vec<String>,
        location: String,
    },
    Store {
        full_name: String,
    },
}

#[derive(Clone)]
pub struct App {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub size_kb: u64,
    pub kind: Kind,
}

const KEYS: [&str; 3] = [
    "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
];

/// Store apps Windows and other apps depend on (winget, the Store, runtimes).
const PROTECTED: [&str; 9] = [
    "Microsoft.DesktopAppInstaller",
    "Microsoft.WindowsStore",
    "Microsoft.StorePurchaseApp",
    "Microsoft.VCLibs",
    "Microsoft.UI.Xaml",
    "Microsoft.NET",
    "Microsoft.WindowsAppRuntime",
    "Microsoft.SecHealthUI",
    "MicrosoftWindows.",
];

fn is_guid(s: &str) -> bool {
    s.len() == 38 && s.starts_with('{') && s.ends_with('}')
}

pub fn list() -> Vec<App> {
    let mut out: Vec<App> = vec![];
    for root in KEYS {
        for sub in registry::subkeys_of(root) {
            let key = format!("{root}\\{sub}");
            let v = registry::read(&key);
            let name = registry::get_text(&v, "DisplayName");
            let release = registry::get_text(&v, "ReleaseType");
            if name.is_empty()
                || registry::get_dword(&v, "SystemComponent") == Some(1)
                || !registry::get_text(&v, "ParentKeyName").is_empty()
                || release.contains("Update")
                || release.contains("Hotfix")
            {
                continue;
            }
            // Only a real Windows Installer entry gets `msiexec /x`; a GUID-looking key name isn't proof.
            let msi = (registry::get_dword(&v, "WindowsInstaller") == Some(1) && is_guid(&sub))
                .then(|| sub.clone());
            let uninstall = registry::get_text(&v, "UninstallString");
            if uninstall.is_empty() && msi.is_none() {
                continue;
            }
            let version = registry::get_text(&v, "DisplayVersion");
            if out.iter().any(|a| a.name == name && a.version == version) {
                continue;
            }
            out.push(App {
                name,
                version,
                publisher: registry::get_text(&v, "Publisher"),
                size_kb: registry::get_dword(&v, "EstimatedSize").unwrap_or(0) as u64,
                kind: Kind::Desktop {
                    paths: [
                        registry::get_text(&v, "InstallLocation"),
                        split_command(&uninstall).0,
                        registry::get_text(&v, "DisplayIcon"),
                    ]
                    .iter()
                    .map(|p| {
                        p.trim_matches('"')
                            .split(',')
                            .next()
                            .unwrap_or_default()
                            .trim_end_matches('\\')
                            .to_lowercase()
                    })
                    .filter(|p| p.len() > 3)
                    .collect(),
                    key,
                    uninstall,
                    msi,
                    location: registry::get_text(&v, "InstallLocation")
                        .trim_matches('"')
                        .to_string(),
                },
            });
        }
    }
    let script = "ConvertTo-Json -Compress -InputObject @(Get-AppxPackage -PackageTypeFilter Main | Where-Object { \
        -not $_.IsFramework -and -not $_.NonRemovable -and -not $_.IsResourcePackage -and -not $_.IsBundle -and [string]$_.SignatureKind -ne 'System' } | \
        ForEach-Object { [pscustomobject]@{ Name=$_.Name; Full=$_.PackageFullName; Version=[string]$_.Version; Publisher=[string]$_.Publisher } })";
    for v in sys::ps(script)
        .map(|t| sys::json_list(&t))
        .unwrap_or_default()
    {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let name = s("Name");
        if PROTECTED.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let publisher = s("Publisher")
            .split(',')
            .next()
            .unwrap_or_default()
            .trim_start_matches("CN=")
            .to_string();
        out.push(App {
            name,
            version: s("Version"),
            publisher,
            size_kb: 0,
            kind: Kind::Store {
                full_name: s("Full"),
            },
        });
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Split an uninstall command into program and arguments, without guessing at spaces:
/// quoted program, or the longest leading `...exe` that exists.
pub fn split_command(cmd: &str) -> (String, String) {
    let cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix('"') {
        let (exe, args) = rest.split_once('"').unwrap_or((rest, ""));
        return (exe.to_string(), args.trim().to_string());
    }
    let lower = cmd.to_ascii_lowercase();
    let ends: Vec<usize> = lower.match_indices(".exe").map(|(i, _)| i + 4).collect();
    let pick = ends
        .iter()
        .rev()
        .find(|&&e| Path::new(&cmd[..e]).is_file())
        .or(ends.first());
    match pick {
        Some(&e) => (cmd[..e].to_string(), cmd[e..].trim().to_string()),
        None => (cmd.to_string(), String::new()),
    }
}

/// Run the app's own uninstaller (it may ask for administrator permission) and wait.
/// Ok(true) when the app is gone afterwards.
pub fn uninstall(app: &App) -> Result<bool, String> {
    match &app.kind {
        Kind::Store { full_name } => {
            sys::ps(&format!(
                "Remove-AppxPackage -Package {}",
                sys::ps_quote(full_name)
            ))
            .ok_or("Windows could not remove this app.")?;
            Ok(true)
        }
        Kind::Desktop {
            key,
            uninstall,
            msi,
            ..
        } => {
            let (exe, args) = match msi {
                // /I would open "repair"; /X uninstalls.
                Some(guid) => ("msiexec.exe".to_string(), format!("/x {guid}")),
                None => split_command(uninstall),
            };
            let mut script = format!("Start-Process -Wait -FilePath {}", sys::ps_quote(&exe));
            if !args.is_empty() {
                script += &format!(" -ArgumentList {}", sys::ps_quote(&args));
            }
            sys::ps(&script)
                .ok_or("The uninstaller could not be started, or permission was refused.")?;
            Ok(!registry::key_exists(key))
        }
    }
}

/// A leftover program folder that is safe to offer for removal, if any.
/// Only after the app's entry is gone, only inside Program Files / AppData / ProgramData,
/// never a base folder itself, and never a folder holding another installed app.
pub fn leftover(app: &App, remaining: &[App]) -> Option<PathBuf> {
    let Kind::Desktop { key, location, .. } = &app.kind else {
        return None;
    };
    if location.is_empty() || registry::key_exists(key) {
        return None;
    }
    let p = PathBuf::from(location.trim_end_matches('\\'));
    if !p.is_dir() {
        return None;
    }
    let bases: Vec<String> = [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "LOCALAPPDATA",
        "APPDATA",
        "ProgramData",
    ]
    .iter()
    .map(|v| sys::env_path(v).to_string_lossy().to_lowercase())
    .filter(|b| !b.is_empty())
    .collect();
    let others: Vec<&String> = remaining
        .iter()
        .flat_map(|a| match &a.kind {
            Kind::Desktop { paths, .. } => paths.iter().collect(),
            Kind::Store { .. } => vec![],
        })
        .collect();
    safe_leftover(&p.to_string_lossy().to_lowercase(), &bases, &others).then_some(p)
}

/// A folder may be offered for removal only if it sits inside a program folder (not the
/// base itself), isn't a shared/system folder, and no remaining program points inside it
/// or contains it.
fn safe_leftover(folder: &str, bases: &[String], others: &[&String]) -> bool {
    let inside = bases
        .iter()
        .any(|b| folder.starts_with(&format!("{b}\\")) && folder.len() > b.len() + 1);
    let known = [
        "\\microsoft",
        "\\windows",
        "\\common files",
        "\\packages",
        "\\temp",
    ]
    .iter()
    .any(|k| folder.ends_with(k));
    let shared = others.iter().any(|o| {
        o.starts_with(&format!("{folder}\\"))
            || **o == folder
            || folder.starts_with(&format!("{o}\\"))
    });
    inside && !known && !shared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_folders_are_only_offered_when_nothing_else_uses_them() {
        let bases = vec![r"c:\program files".to_string()];
        let b = r"c:\program files\vendor\b\b.exe".to_string();
        assert!(!safe_leftover(r"c:\program files\vendor", &bases, &[&b])); // B still lives inside
        assert!(safe_leftover(r"c:\program files\vendor\a", &bases, &[&b]));
        assert!(!safe_leftover(r"c:\program files", &bases, &[])); // the base itself
        assert!(!safe_leftover(
            r"c:\program files\common files",
            &bases,
            &[]
        ));
        assert!(!safe_leftover(r"d:\games\x", &bases, &[])); // outside program folders
    }

    #[test]
    fn splits_commands() {
        assert_eq!(
            split_command(r#""C:\Program Files\A\unins000.exe" /S"#),
            (r"C:\Program Files\A\unins000.exe".into(), "/S".into())
        );
        assert_eq!(
            split_command(r"C:\x\setup.exe /uninstall"),
            (r"C:\x\setup.exe".into(), "/uninstall".into())
        );
        assert_eq!(
            split_command("MsiExec.exe /X{1}"),
            ("MsiExec.exe".into(), "/X{1}".into())
        );
    }
}
