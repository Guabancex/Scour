//! Windows Privacy page: turn off Windows 11 telemetry, ad tracking and fingerprinting.
//! Every switch is a set of documented registry settings (mostly Group Policy) with a known
//! Windows default, so "Undo" puts each one back exactly. HKCU values are written here;
//! HKLM values and services go through the elevated copy (task "privacy").

use crate::ui::*;
use crate::{App, registry, sys};
use eframe::egui::{self, Align, Layout, RichText};

/// One registry value: key, name, value when protected, Windows default (None = no value).
type Val = (&'static str, &'static str, u32, Option<u32>);

pub struct Tweak {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub values: &'static [Val],
    /// (service, Windows default start type) to disable.
    pub services: &'static [(&'static str, u32)],
}

const DC: &str = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection";
const SYS: &str = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System";
const CDM: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager";
const EDGE: &str = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge";

pub const TWEAKS: &[Tweak] = &[
    // ---- Telemetry
    Tweak {
        id: "diag-data",
        group: "Telemetry",
        name: "Diagnostic data at the minimum",
        note: "Sets Windows' diagnostic data level as low as your edition allows. Home and Pro still send required data; Enterprise and Education send none.",
        values: &[
            (DC, "AllowTelemetry", 0, None),
            (DC, "DisableOneSettingsDownloads", 1, None),
        ],
        services: &[],
    },
    Tweak {
        id: "diag-services",
        group: "Telemetry",
        name: "Telemetry services off",
        note: "Stops and disables Connected User Experiences and Telemetry (DiagTrack) and the WAP push service that feeds it.",
        values: &[],
        services: &[("DiagTrack", 2), ("dmwappushservice", 3)],
    },
    Tweak {
        id: "app-telemetry",
        group: "Telemetry",
        name: "App compatibility and CEIP reports",
        note: "Turns off the Customer Experience Improvement Program and the app inventory Windows sends to Microsoft.",
        values: &[
            (
                "HKLM\\SOFTWARE\\Policies\\Microsoft\\SQMClient\\Windows",
                "CEIPEnable",
                0,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\AppCompat",
                "AITEnable",
                0,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\AppCompat",
                "DisableInventory",
                1,
                None,
            ),
        ],
        services: &[],
    },
    Tweak {
        id: "error-reports",
        group: "Telemetry",
        name: "Error reports to Microsoft",
        note: "Crash and hang reports stay on your PC. Microsoft can't use them to find fixes for your problem.",
        values: &[(
            "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Error Reporting",
            "Disabled",
            1,
            None,
        )],
        services: &[],
    },
    Tweak {
        id: "tailored",
        group: "Telemetry",
        name: "Tailored experiences",
        note: "Microsoft stops using your diagnostic data for personalized tips, ads and recommendations.",
        values: &[
            (
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Privacy",
                "TailoredExperiencesWithDiagnosticDataEnabled",
                0,
                Some(1),
            ),
            (
                "HKCU\\Software\\Policies\\Microsoft\\Windows\\CloudContent",
                "DisableTailoredExperiencesWithDiagnosticData",
                1,
                None,
            ),
        ],
        services: &[],
    },
    Tweak {
        id: "feedback",
        group: "Telemetry",
        name: "Feedback requests",
        note: "Windows stops asking how it's doing.",
        values: &[
            (
                "HKCU\\Software\\Microsoft\\Siuf\\Rules",
                "NumberOfSIUFInPeriod",
                0,
                None,
            ),
            (DC, "DoNotShowFeedbackNotifications", 1, None),
        ],
        services: &[],
    },
    Tweak {
        id: "activity",
        group: "Telemetry",
        name: "Activity history",
        note: "Windows stops recording which apps, files and sites you use, and stops uploading that history.",
        values: &[
            (SYS, "EnableActivityFeed", 0, None),
            (SYS, "PublishUserActivities", 0, None),
            (SYS, "UploadUserActivities", 0, None),
        ],
        services: &[],
    },
    Tweak {
        id: "typing",
        group: "Telemetry",
        name: "Inking and typing data",
        note: "Your handwriting, typing and contacts are no longer collected to improve recognition and suggestions.",
        values: &[
            (
                "HKCU\\Software\\Microsoft\\InputPersonalization",
                "RestrictImplicitInkCollection",
                1,
                Some(0),
            ),
            (
                "HKCU\\Software\\Microsoft\\InputPersonalization",
                "RestrictImplicitTextCollection",
                1,
                Some(0),
            ),
            (
                "HKCU\\Software\\Microsoft\\InputPersonalization\\TrainedDataStore",
                "HarvestContacts",
                0,
                Some(1),
            ),
            (
                "HKCU\\Software\\Microsoft\\Input\\TIPC",
                "Enabled",
                0,
                Some(1),
            ),
        ],
        services: &[],
    },
    Tweak {
        id: "speech",
        group: "Telemetry",
        name: "Online speech recognition",
        note: "Voice typing and voice access use only on-device recognition. Some voice features stop working.",
        values: &[(
            "HKCU\\Software\\Microsoft\\Speech_OneCore\\Settings\\OnlineSpeechPrivacy",
            "HasAccepted",
            0,
            Some(1),
        )],
        services: &[],
    },
    Tweak {
        id: "recall",
        group: "Telemetry",
        name: "Recall snapshots",
        note: "Copilot+ PCs stop taking and analyzing snapshots of your screen.",
        values: &[
            (
                "HKCU\\Software\\Policies\\Microsoft\\Windows\\WindowsAI",
                "DisableAIDataAnalysis",
                1,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsAI",
                "DisableAIDataAnalysis",
                1,
                None,
            ),
        ],
        services: &[],
    },
    Tweak {
        id: "web-search",
        group: "Telemetry",
        name: "Web results in Start search",
        note: "What you type in Start stays on your PC instead of going to Bing.",
        values: &[
            (
                "HKCU\\Software\\Policies\\Microsoft\\Windows\\Explorer",
                "DisableSearchBoxSuggestions",
                1,
                None,
            ),
            (
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Search",
                "BingSearchEnabled",
                0,
                None,
            ),
        ],
        services: &[],
    },
    // ---- Fingerprinting and tracking
    Tweak {
        id: "ad-id",
        group: "Fingerprinting",
        name: "Advertising ID",
        note: "Removes the ID apps use to recognize you across apps for ads.",
        values: &[
            (
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
                "Enabled",
                0,
                Some(1),
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\AdvertisingInfo",
                "DisabledByGroupPolicy",
                1,
                None,
            ),
        ],
        services: &[],
    },
    Tweak {
        id: "languages",
        group: "Fingerprinting",
        name: "Language list for websites",
        note: "Websites can no longer read your full list of languages, one of the details used to fingerprint you.",
        values: &[(
            "HKCU\\Control Panel\\International\\User Profile",
            "HttpAcceptLanguageOptOut",
            1,
            None,
        )],
        services: &[],
    },
    Tweak {
        id: "app-launches",
        group: "Fingerprinting",
        name: "App launch tracking",
        note: "Windows stops tracking which apps you start to personalize Start and search.",
        values: &[(
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
            "Start_TrackProgs",
            0,
            Some(1),
        )],
        services: &[],
    },
    Tweak {
        id: "clipboard",
        group: "Fingerprinting",
        name: "Clipboard sync across devices",
        note: "What you copy is no longer sent to Microsoft's cloud to share with your other devices.",
        values: &[(SYS, "AllowCrossDeviceClipboard", 0, None)],
        services: &[],
    },
    Tweak {
        id: "edge",
        group: "Fingerprinting",
        name: "Microsoft Edge: strict tracking prevention",
        note: "Blocks trackers and fingerprinting scripts and turns off Edge's diagnostic data. Edge then shows \"managed by your organization\". A few sites may break.",
        values: &[
            (EDGE, "TrackingPrevention", 3, None),
            (EDGE, "DiagnosticData", 0, None),
            (EDGE, "PersonalizationReportingEnabled", 0, None),
            (EDGE, "UserFeedbackAllowed", 0, None),
        ],
        services: &[],
    },
    Tweak {
        id: "chrome",
        group: "Fingerprinting",
        name: "Google Chrome: no usage reports",
        note: "Turns off Chrome's usage statistics and blocks third-party cookies. Chrome then shows \"managed by your organization\".",
        values: &[
            (
                "HKLM\\SOFTWARE\\Policies\\Google\\Chrome",
                "MetricsReportingEnabled",
                0,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Google\\Chrome",
                "BlockThirdPartyCookies",
                1,
                None,
            ),
        ],
        services: &[],
    },
    Tweak {
        id: "firefox",
        group: "Fingerprinting",
        name: "Firefox: block fingerprinters",
        note: "Turns off Firefox telemetry and blocks trackers, fingerprinters and cryptominers.",
        values: &[
            (
                "HKLM\\SOFTWARE\\Policies\\Mozilla\\Firefox",
                "DisableTelemetry",
                1,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Mozilla\\Firefox\\EnableTrackingProtection",
                "Value",
                1,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Mozilla\\Firefox\\EnableTrackingProtection",
                "Fingerprinting",
                1,
                None,
            ),
            (
                "HKLM\\SOFTWARE\\Policies\\Mozilla\\Firefox\\EnableTrackingProtection",
                "Cryptomining",
                1,
                None,
            ),
        ],
        services: &[],
    },
    // ---- Ads and suggestions
    Tweak {
        id: "suggestions",
        group: "Ads and suggestions",
        name: "Suggested apps and tips",
        note: "No more suggested apps in Start, \"tips\" notifications or suggested content in Settings.",
        values: &[
            (CDM, "SystemPaneSuggestionsEnabled", 0, Some(1)),
            (CDM, "SoftLandingEnabled", 0, Some(1)),
            (CDM, "SubscribedContent-338388Enabled", 0, Some(1)),
            (CDM, "SubscribedContent-338389Enabled", 0, Some(1)),
            (CDM, "SubscribedContent-338393Enabled", 0, Some(1)),
            (CDM, "SubscribedContent-353694Enabled", 0, Some(1)),
            (CDM, "SubscribedContent-353696Enabled", 0, Some(1)),
        ],
        services: &[],
    },
    Tweak {
        id: "lock-screen-ads",
        group: "Ads and suggestions",
        name: "Lock screen fun facts and ads",
        note: "Spotlight stops putting tips, facts and promotions on the lock screen.",
        values: &[
            (CDM, "RotatingLockScreenOverlayEnabled", 0, Some(1)),
            (CDM, "SubscribedContent-338387Enabled", 0, Some(1)),
        ],
        services: &[],
    },
];

pub const GROUPS: &[&str] = &["Telemetry", "Fingerprinting", "Ads and suggestions"];

fn svc_key(name: &str) -> String {
    format!("HKLM\\SYSTEM\\CurrentControlSet\\Services\\{name}")
}

fn dword(key: &str, name: &str) -> Option<u32> {
    registry::get_dword(&registry::read(key), name)
}

/// True when every setting of the tweak is already at its protected value.
pub fn is_on(t: &Tweak) -> bool {
    t.values
        .iter()
        .all(|(k, n, on, _)| dword(k, n) == Some(*on))
        && t.services.iter().all(|(s, _)| {
            !registry::key_exists(&svc_key(s)) || dword(&svc_key(s), "Start") == Some(4)
        })
}

pub fn states() -> Vec<bool> {
    TWEAKS.iter().map(is_on).collect()
}

/// Write (`on`) or put back (`!on`) one value.
fn set(key: &str, name: &str, on: bool, value: u32, default: Option<u32>) -> bool {
    match (on, default) {
        (true, _) => registry::set_dword(key, name, value),
        (false, Some(d)) => registry::set_dword(key, name, d),
        (false, None) => registry::delete_value(key, name),
    }
}

/// HKLM values and services. Runs inside the elevated copy; `args` are `+id` / `-id`.
pub fn apply_machine(args: &[String]) -> Result<String, String> {
    let mut failed = vec![];
    for a in args {
        let (on, id) = match a.split_at_checked(1) {
            Some(("+", id)) => (true, id),
            Some(("-", id)) => (false, id),
            _ => return Err("Invalid privacy setting.".into()),
        };
        let t = TWEAKS
            .iter()
            .find(|t| t.id == id)
            .ok_or("Unknown privacy setting.")?;
        for (k, n, v, d) in t.values.iter().filter(|v| v.0.starts_with("HKLM")) {
            if !set(k, n, on, *v, *d) {
                failed.push(t.name);
            }
        }
        for (s, default) in t.services {
            if !registry::key_exists(&svc_key(s)) {
                continue;
            }
            if on {
                let _ = sys::run("sc.exe", &["stop", s]);
            }
            if !registry::set_dword(&svc_key(s), "Start", if on { 4 } else { *default }) {
                failed.push(t.name);
            }
            if !on && *default == 2 {
                let _ = sys::run("sc.exe", &["start", s]);
            }
        }
    }
    failed.dedup();
    if failed.is_empty() {
        Ok(String::new())
    } else {
        Err(format!("Windows refused: {}.", failed.join(", ")))
    }
}

/// Turn the picked tweaks on (or back to Windows' defaults). A restore point is made first.
pub fn apply(ids: &[&'static str], on: bool) -> Result<String, String> {
    let picked: Vec<&Tweak> = TWEAKS.iter().filter(|t| ids.contains(&t.id)).collect();
    let mut failed = vec![];
    for t in &picked {
        for (k, n, v, d) in t.values.iter().filter(|v| v.0.starts_with("HKCU")) {
            if !set(k, n, on, *v, *d) {
                failed.push(t.name);
            }
        }
    }
    let machine: Vec<String> = picked
        .iter()
        .filter(|t| t.values.iter().any(|v| v.0.starts_with("HKLM")) || !t.services.is_empty())
        .map(|t| format!("{}{}", if on { '+' } else { '-' }, t.id))
        .collect();
    // Turning protections on always goes through the elevated copy, which makes a restore point first.
    if on || !machine.is_empty() {
        sys::run_elevated("privacy", &machine)?;
    }
    failed.dedup();
    let n = picked.len();
    match (failed.is_empty(), on) {
        (true, true) => Ok(format!(
            "Turned on {n} privacy protections. Sign out or restart for all of them to take effect."
        )),
        (true, false) => Ok(format!("Put {n} settings back to Windows' defaults.")),
        (false, _) => Err(format!(
            "Some settings could not be changed: {}.",
            failed.join(", ")
        )),
    }
}

impl App {
    pub(crate) fn windows_privacy(&mut self, ui: &mut egui::Ui) {
        if self.tweak_state.is_none() && !self.busy() {
            self.tweak_state = Some(states());
        }
        self.page(ui, "Windows Privacy", "Turn off Windows 11 telemetry, ad tracking and fingerprinting. Every switch can be undone, and a restore point is made before changes.", App::privacy_win_bottom, App::privacy_win_body);
    }

    fn privacy_win_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        let picked: Vec<&'static str> = TWEAKS
            .iter()
            .zip(&self.tweak_on)
            .filter(|(_, on)| **on)
            .map(|(t, _)| t.id)
            .collect();
        let mut go = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, "Protect selected", ACCENT, !busy && !picked.is_empty()).clicked() {
                go = Some(true);
            }
            if button(ui, "Undo selected", RAISED, !busy && !picked.is_empty()).clicked() {
                go = Some(false);
            }
        });
        if let Some(on) = go {
            self.task(
                ui.ctx(),
                Some(if on {
                    "Turning on privacy protections"
                } else {
                    "Restoring Windows defaults"
                }),
                move || apply(&picked, on),
                |a, r| {
                    a.tweak_state = None;
                    match r {
                        Ok(m) => a.note(true, m),
                        Err(e) => a.note(false, e),
                    }
                },
            );
        }
    }

    fn privacy_win_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let state = self.tweak_state.clone().unwrap_or_default();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for g in GROUPS {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(title(g, 16.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let idx: Vec<usize> = (0..TWEAKS.len()).filter(|&i| TWEAKS[i].group == *g).collect();
                            let all = idx.iter().all(|&i| self.tweak_on[i]);
                            if ui.add_enabled(!busy, egui::Button::new(caps(if all { "Select none" } else { "Select all" })).frame(false)).clicked() {
                                idx.iter().for_each(|&i| self.tweak_on[i] = !all);
                            }
                        });
                    });
                    for (i, t) in TWEAKS.iter().enumerate().filter(|(_, t)| t.group == *g) {
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 110.0).max(120.0);
                            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                ui.add_enabled(!busy, egui::Checkbox::new(&mut self.tweak_on[i], RichText::new(t.name).color(TEXT)));
                                ui.label(muted(t.note).size(12.5));
                            });
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                ui.add_space(12.0);
                                match state.get(i) {
                                    Some(true) => ui.label(caps("Protected").color(SUCCESS)),
                                    Some(false) => ui.label(caps("Sharing").color(AMBER)),
                                    None => ui.label(caps("…")),
                                }
                            });
                        });
                        ui.add_space(2.0);
                    }
                });
                ui.add_space(8.0);
            }
            ui.label(muted("Some protections need administrator permission; Windows asks once. Browser settings make the browser say it is \"managed by your organization\"; that is how Windows applies them."));
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn table_is_well_formed() {
        let mut ids: Vec<&str> = super::TWEAKS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), super::TWEAKS.len(), "duplicate id");
        for t in super::TWEAKS {
            assert!(super::GROUPS.contains(&t.group), "{}", t.id);
            assert!(!t.values.is_empty() || !t.services.is_empty(), "{}", t.id);
            for (k, n, _, _) in t.values {
                assert!(k.starts_with("HKLM\\") || k.starts_with("HKCU\\"), "{k}");
                assert!(!n.is_empty());
            }
        }
    }
}
