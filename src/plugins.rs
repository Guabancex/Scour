//! Browser Plugin Manager: lists extensions in every profile of each browser.
//! Changes are made in the browser's own extensions page, which keeps sync and policies intact.

use crate::{clean, sys};
use serde_json::Value;
use std::path::Path;

#[derive(Clone)]
pub struct Extension {
    pub browser: &'static str,
    pub profile: String,
    pub name: String,
    pub enabled: Option<bool>,
    /// Plain-English warnings for powerful permissions.
    pub risks: Vec<&'static str>,
}

/// Permissions worth knowing about, in plain English.
pub fn risks(perms: &[String]) -> Vec<&'static str> {
    let has = |p: &str| perms.iter().any(|x| x == p);
    let all_sites = perms.iter().any(|p| {
        matches!(
            p.as_str(),
            "<all_urls>" | "*://*/*" | "http://*/*" | "https://*/*"
        )
    });
    let mut r = vec![];
    if all_sites {
        r.push("Can read and change every website you visit");
    }
    if has("webRequest") || has("webRequestBlocking") || has("declarativeNetRequestWithHostAccess")
    {
        r.push("Can see or change your web traffic");
    }
    if has("cookies") {
        r.push("Can read your cookies");
    }
    if has("history") || has("tabs") {
        r.push("Can see your browsing history");
    }
    if has("nativeMessaging") {
        r.push("Can talk to programs on your PC");
    }
    if has("proxy") {
        r.push("Can route your traffic elsewhere");
    }
    if has("management") {
        r.push("Can manage your other extensions");
    }
    if has("debugger") {
        r.push("Can control pages like a developer tool");
    }
    if has("clipboardRead") {
        r.push("Can read your clipboard");
    }
    r
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

/// Resolve `__MSG_key__` names from the extension's locale files.
fn resolve(dir: &Path, manifest: &Value, raw: &str) -> String {
    let Some(key) = raw
        .strip_prefix("__MSG_")
        .and_then(|k| k.strip_suffix("__"))
    else {
        return raw.to_string();
    };
    let def = manifest["default_locale"].as_str().unwrap_or("en");
    for loc in [def, "en", "en_US"] {
        if let Some(Value::Object(m)) =
            read_json(&dir.join("_locales").join(loc).join("messages.json"))
            && let Some((_, v)) = m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))
            && let Some(s) = v["message"].as_str()
        {
            return s.to_string();
        }
    }
    raw.to_string()
}

pub fn list() -> Vec<Extension> {
    let mut out = vec![];
    for (browser, dir) in clean::CHROMIUM_BROWSERS {
        let root = sys::env_path("LOCALAPPDATA").join(dir);
        for profile in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let ext_dir = profile.path().join("Extensions");
            for ext in std::fs::read_dir(&ext_dir).into_iter().flatten().flatten() {
                // Newest version folder.
                let Some(ver) = std::fs::read_dir(ext.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .max()
                else {
                    continue;
                };
                let Some(m) = read_json(&ver.join("manifest.json")) else {
                    continue;
                };
                let Some(raw) = m["name"].as_str() else {
                    continue;
                };
                let mut perms = strings(&m["permissions"]);
                perms.extend(strings(&m["host_permissions"]));
                perms.extend(
                    m["content_scripts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|c| strings(&c["matches"])),
                );
                out.push(Extension {
                    browser,
                    profile: profile.file_name().to_string_lossy().into_owned(),
                    name: resolve(&ver, &m, raw),
                    enabled: None,
                    risks: risks(&perms),
                });
            }
        }
    }
    for profile in std::fs::read_dir(clean::firefox_profiles())
        .into_iter()
        .flatten()
        .flatten()
    {
        let Some(j) = read_json(&profile.path().join("extensions.json")) else {
            continue;
        };
        for a in j["addons"].as_array().into_iter().flatten() {
            // User-installed extensions only; built-in system add-ons are skipped.
            if a["type"] != "extension" || a["location"] != "app-profile" {
                continue;
            }
            out.push(Extension {
                browser: "Firefox",
                profile: profile
                    .file_name()
                    .to_string_lossy()
                    .split('.')
                    .next_back()
                    .unwrap_or_default()
                    .to_string(),
                name: a["defaultLocale"]["name"]
                    .as_str()
                    .unwrap_or("Unnamed")
                    .to_string(),
                enabled: a["active"].as_bool(),
                risks: risks(
                    &[
                        strings(&a["userPermissions"]["permissions"]),
                        strings(&a["userPermissions"]["origins"]),
                    ]
                    .concat(),
                ),
            });
        }
    }
    out
}

/// Open the browser's own extensions page.
pub fn open_manager(browser: &str) {
    let (exe, url) = match browser {
        "Google Chrome" => ("chrome", "chrome://extensions"),
        "Microsoft Edge" => ("msedge", "edge://extensions"),
        "Brave" => ("brave", "brave://extensions"),
        "Vivaldi" => ("vivaldi", "vivaldi://extensions"),
        _ => ("firefox", "about:addons"),
    };
    let _ = sys::ps(&format!(
        "Start-Process {} {}",
        sys::ps_quote(exe),
        sys::ps_quote(url)
    ));
}

#[cfg(test)]
mod tests {
    #[test]
    fn flags_powerful_permissions() {
        let p: Vec<String> = ["<all_urls>", "cookies", "storage"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            super::risks(&p),
            [
                "Can read and change every website you visit",
                "Can read your cookies"
            ]
        );
        assert!(super::risks(&["storage".to_string()]).is_empty());
    }
}
