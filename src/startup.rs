//! Startup manager and Performance Optimizer "sleep": programs that start with
//! Windows (Run keys, Startup folders), third-party scheduled tasks, and
//! Explorer context-menu add-ons (listed only).
//! Disabling uses Windows' own switch (Task Manager's), so it is fully reversible.

use crate::{registry, sys};

#[derive(Clone, PartialEq)]
pub enum Source {
    /// Run key value: (key holding the value, StartupApproved key).
    Run(&'static str, &'static str),
    /// Startup folder shortcut: StartupApproved key.
    Folder(&'static str),
    /// Scheduled task: full path like `\Vendor\Updater`.
    Task(String),
}

#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub command: String,
    pub source: Source,
    pub enabled: bool,
}

impl Item {
    pub fn kind(&self) -> &'static str {
        match self.source {
            Source::Run(k, _) if k.starts_with("HKLM") => "Startup (all users)",
            Source::Run(..) => "Startup",
            Source::Folder(_) => "Startup folder",
            Source::Task(_) => "Scheduled task",
        }
    }
}

const RUNS: [(&str, &str); 3] = [
    (
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
    ),
    (
        "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
    ),
    (
        "HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
        "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run32",
    ),
];
const FOLDER_SA: [&str; 2] = [
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder",
    "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder",
];

/// Missing value or even first byte = enabled; odd = disabled.
fn approved(sa_key: &str, name: &str) -> bool {
    let vals = registry::read(sa_key);
    registry::get(&vals, name).is_none_or(|v| v.2.first().is_none_or(|b| b % 2 == 0))
}

pub fn list() -> Vec<Item> {
    let mut out = vec![];
    for (key, sa) in RUNS {
        for (name, ty, data) in registry::read(key) {
            if ty == 1 || ty == 2 {
                let enabled = approved(sa, &name);
                out.push(Item {
                    command: registry::text(&data),
                    name,
                    source: Source::Run(key, sa),
                    enabled,
                });
            }
        }
    }
    let folders = [
        (
            sys::env_path("APPDATA").join("Microsoft\\Windows\\Start Menu\\Programs\\Startup"),
            FOLDER_SA[0],
        ),
        (
            sys::env_path("PROGRAMDATA").join("Microsoft\\Windows\\Start Menu\\Programs\\StartUp"),
            FOLDER_SA[1],
        ),
    ];
    for (dir, sa) in folders {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if file.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let name = file.trim_end_matches(".lnk").to_string();
            out.push(Item {
                name,
                command: e.path().display().to_string(),
                enabled: approved(sa, &file),
                source: Source::Folder(sa),
            });
        }
    }
    // Third-party tasks only; Windows' own tasks under \Microsoft\ are never shown or touched.
    let script = "ConvertTo-Json -Compress -InputObject @(Get-ScheduledTask | Where-Object { $_.TaskPath -notlike '\\Microsoft\\*' } | \
        ForEach-Object { [pscustomobject]@{ Name=$_.TaskName; Path=$_.TaskPath; State=[string]$_.State; Exe=(($_.Actions | ForEach-Object { $_.Execute }) -join ' ') } })";
    for v in sys::ps(script)
        .map(|t| sys::json_list(&t))
        .unwrap_or_default()
    {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        out.push(Item {
            name: s("Name"),
            command: s("Exe"),
            enabled: s("State") != "Disabled",
            source: Source::Task(format!("{}{}", s("Path"), s("Name"))),
        });
    }
    out
}

/// Turn an item on or off. Ok, or a reason it failed (usually needs administrator).
pub fn set_enabled(item: &Item, on: bool) -> Result<(), String> {
    let ok = match &item.source {
        Source::Run(_, sa) | Source::Folder(sa) => {
            let value = match item.source {
                Source::Folder(_) => std::path::Path::new(&item.command)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                _ => item.name.clone(),
            };
            let mut data = [0u8; 12];
            data[0] = if on { 2 } else { 3 };
            if !on {
                // Disable time as a FILETIME, like Task Manager writes it.
                let ft = (sys::now() + 11_644_473_600) * 10_000_000;
                data[4..].copy_from_slice(&ft.to_le_bytes());
            }
            registry::set_binary(sa, &value, &data)
        }
        Source::Task(path) => {
            let (dir, name) = path.rsplit_once('\\').unwrap_or(("\\", path));
            let verb = if on { "Enable" } else { "Disable" };
            sys::ps(&format!(
                "{verb}-ScheduledTask -TaskPath {} -TaskName {} | Out-Null",
                sys::ps_quote(&format!("{dir}\\")),
                sys::ps_quote(name)
            ))
            .is_some()
        }
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "Could not change \"{}\". Run Scour as administrator for items shared by all users.",
            item.name
        ))
    }
}

/// Explorer right-click add-ons (read-only list): (name, where).
pub fn context_menu() -> Vec<(String, String)> {
    let mut out = vec![];
    for root in ["HKLM", "HKCU"] {
        for (area, label) in [
            ("*", "Files"),
            ("Directory", "Folders"),
            ("Directory\\Background", "Folder background"),
            ("Drive", "Drives"),
        ] {
            let key = format!("{root}\\Software\\Classes\\{area}\\shellex\\ContextMenuHandlers");
            for name in registry::subkeys_of(&key) {
                if !out
                    .iter()
                    .any(|(n, l): &(String, String)| *n == name && l == label)
                {
                    out.push((name, label.to_string()));
                }
            }
        }
    }
    out
}
