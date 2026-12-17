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
        note: "Stops and disables the Connected User Experiences and Telemetry service (DiagTrack) and the helper service that feeds it.",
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

/// Previous values recorded before Scour first changed them ("key|name" -> value, None = absent;
/// services as "svc|name" -> start type). Undo puts these back; without an entry it uses
/// Windows' default.
type Journal = std::collections::BTreeMap<String, Option<u32>>;

fn journal_path() -> std::path::PathBuf {
    sys::data_dir().join("privacy-journal.json")
}

fn load_journal() -> Journal {
    std::fs::read_to_string(journal_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_journal(j: &Journal) -> Result<(), String> {
    let t = serde_json::to_string_pretty(j).map_err(|e| e.to_string())?;
    std::fs::write(journal_path(), t)
        .map_err(|_| "Scour couldn't save its undo record, so nothing was changed.".to_string())
}

/// One registry change: (key, name, Some(value) to write | None to delete).
type Op = (&'static str, &'static str, Option<u32>);

/// Work out every change for turning `ids` on or off. Turning on records the current values
/// in `journal` first (only the first time, so the user's own value is kept); turning off
/// restores the journal value or, failing that, Windows' default.
fn plan(ids: &[&str], on: bool, journal: &mut Journal) -> (Vec<Op>, Vec<(&'static str, u32)>) {
    let (mut ops, mut svcs) = (vec![], vec![]);
    for t in TWEAKS.iter().filter(|t| ids.contains(&t.id)) {
        for (k, n, v, d) in t.values {
            let key = format!("{k}|{n}");
            if on {
                journal.entry(key).or_insert_with(|| dword(k, n));
                ops.push((*k, *n, Some(*v)));
            } else {
                ops.push((*k, *n, journal.remove(&key).unwrap_or(*d)));
            }
        }
        for (name, default) in t.services {
            if !registry::key_exists(&svc_key(name)) {
                continue;
            }
            let key = format!("svc|{name}");
            if on {
                journal
                    .entry(key)
                    .or_insert_with(|| dword(&svc_key(name), "Start"));
                svcs.push((*name, 4));
            } else {
                svcs.push((*name, journal.remove(&key).flatten().unwrap_or(*default)));
            }
        }
    }
    (ops, svcs)
}

fn write(op: &Op) -> bool {
    match op.2 {
        Some(v) => registry::set_dword(op.0, op.1, v),
        None => registry::delete_value(op.0, op.1),
    }
}

/// Runs inside the elevated copy. Arguments: optional `force` (skip the restore-point
/// check), optional `point` (make one first), then `set|KEY|NAME|N`, `del|KEY|NAME` or
/// `svc|NAME|N`. Every key, name and service must be in TWEAKS.
pub fn apply_machine(args: &[String]) -> Result<String, String> {
    let bad = || "Invalid privacy setting.".to_string();
    let known_value = |k: &str, n: &str| {
        TWEAKS
            .iter()
            .flat_map(|t| t.values)
            .find(|v| v.0 == k && v.1 == n && k.starts_with("HKLM"))
            .map(|v| (v.0, v.1))
    };
    let known_svc = |n: &str| {
        TWEAKS
            .iter()
            .flat_map(|t| t.services)
            .find(|s| s.0 == n)
            .map(|s| s.0)
    };
    let (mut ops, mut svcs) = (vec![], vec![]);
    for a in args.iter().filter(|a| *a != "force" && *a != "point") {
        let p: Vec<&str> = a.split('|').collect();
        match p.as_slice() {
            ["set", k, n, v] => {
                let (k, n) = known_value(k, n).ok_or_else(bad)?;
                ops.push((k, n, Some(v.parse::<u32>().map_err(|_| bad())?)));
            }
            ["del", k, n] => {
                let (k, n) = known_value(k, n).ok_or_else(bad)?;
                ops.push((k, n, None));
            }
            ["svc", n, v] => {
                let v = v.parse::<u32>().map_err(|_| bad())?;
                if v > 4 {
                    return Err(bad());
                }
                svcs.push((known_svc(n).ok_or_else(bad)?, v));
            }
            _ => return Err(bad()),
        }
    }
    if args.iter().any(|a| a == "point") {
        crate::elevated::restore_point(
            "Scour: before privacy changes",
            args.iter().any(|a| a == "force"),
        )?;
    }
    let mut failed = 0;
    for op in &ops {
        failed += usize::from(!write(op));
    }
    for (name, start) in svcs {
        if start == 4 {
            let _ = sys::run("sc.exe", &["stop", name]);
        }
        failed += usize::from(!registry::set_dword(&svc_key(name), "Start", start));
        if start == 2 {
            let _ = sys::run("sc.exe", &["start", name]);
        }
    }
    if failed == 0 {
        Ok(String::new())
    } else {
        Err(format!(
            "Windows refused {failed} of the system-wide settings."
        ))
    }
}

/// Turn the picked tweaks on, or back to what they were before Scour changed them.
/// Administrator changes run first, so a refused prompt leaves nothing half-done. Turning
/// protections on needs a new restore point unless `force` (the user agreed to go on
/// without one).
pub fn apply(ids: &[&'static str], on: bool, force: bool) -> Result<String, String> {
    let before = load_journal();
    let mut journal = before.clone();
    let (ops, svcs) = plan(ids, on, &mut journal);
    let (machine, user): (Vec<Op>, Vec<Op>) =
        ops.into_iter().partition(|o| o.0.starts_with("HKLM"));
    let mut args: Vec<String> = vec![];
    if force {
        args.push("force".into());
    }
    if on {
        args.push("point".into());
    }
    for (k, n, v) in &machine {
        args.push(match v {
            Some(v) => format!("set|{k}|{n}|{v}"),
            None => format!("del|{k}|{n}"),
        });
    }
    args.extend(svcs.iter().map(|(n, v)| format!("svc|{n}|{v}")));
    // Turning on: save the undo record before anything changes. Undoing: drop the used
    // entries only once the change went through.
    if on {
        save_journal(&journal)?;
    }
    if on || !machine.is_empty() || !svcs.is_empty() {
        sys::run_elevated("privacy", &args)?;
    }
    let mut failed = 0;
    for o in &user {
        if !write(o) {
            failed += 1;
            // Keep the record for a setting that couldn't be put back, to try again later.
            let key = format!("{}|{}", o.0, o.1);
            if let Some(v) = before.get(&key) {
                journal.insert(key, *v);
            }
        }
    }
    if !on {
        let _ = save_journal(&journal);
    }
    let n = ids.len();
    match (failed, on) {
        (0, true) => Ok(format!(
            "Turned on {n} privacy protections. Sign out or restart for every one to take effect."
        )),
        (0, false) => Ok(format!(
            "Put {n} settings back to how they were before Scour changed them."
        )),
        (f, _) => Err(format!(
            "{f} of your own settings could not be changed. Try again, or restart and try again."
        )),
    }
}

/// Settings that are safe for nearly everyone; browser policies and speech are left out.
pub const RECOMMENDED: &[&str] = &[
    "diag-data",
    "app-telemetry",
    "tailored",
    "feedback",
    "activity",
    "typing",
    "ad-id",
    "languages",
    "app-launches",
    "suggestions",
    "lock-screen-ads",
];

impl App {
    pub(crate) fn windows_privacy(&mut self, ui: &mut egui::Ui) {
        // Read the current state off the window's thread; switches then start at it.
        if self.tweak_state.is_none() && !self.busy() && !self.tweak_loading {
            self.tweak_loading = true;
            self.task(ui.ctx(), None, states, |a, st| {
                a.tweak_on = st.clone();
                a.tweak_state = Some(st);
                a.tweak_loading = false;
            });
        }
        self.page(ui, "Windows Privacy", "Turn off Windows 11 telemetry, ad tracking and fingerprinting. Each switch shows its current state; change any, then Apply. Undo puts back what you had before.", App::privacy_win_bottom, App::privacy_win_body);
    }

    /// (id, turn on?) for every switch the user changed.
    fn privacy_changes(&self) -> Vec<(&'static str, bool)> {
        let Some(st) = &self.tweak_state else {
            return vec![];
        };
        TWEAKS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.tweak_on.get(*i) != st.get(*i))
            .map(|(i, t)| (t.id, self.tweak_on[i]))
            .collect()
    }

    pub(crate) fn privacy_confirm_text(&self, changes: &[(&'static str, bool)]) -> String {
        let name = |id: &str| TWEAKS.iter().find(|t| t.id == id).map_or("", |t| t.name);
        let list = |on: bool| {
            changes
                .iter()
                .filter(|c| c.1 == on)
                .map(|c| format!("• {}", name(c.0)))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut t = String::new();
        let (on, off) = (list(true), list(false));
        if !on.is_empty() {
            t += &format!("Turn on:\n{on}\n\n");
        }
        if !off.is_empty() {
            t += &format!(
                "Put back as before (Windows' default where Scour didn't make the change):\n{off}\n\n"
            );
        }
        if changes
            .iter()
            .any(|c| c.1 && ["edge", "chrome", "firefox"].contains(&c.0))
        {
            t += "Browsers you change will say \"managed by your organization\". That is how Windows applies these settings, not malware.\n\n";
        }
        t + "Windows will ask for administrator permission. Scour makes a restore point first."
    }

    /// Apply the confirmed changes: protections on first (restore point), then undos.
    pub(crate) fn privacy_apply(
        &mut self,
        ctx: &egui::Context,
        changes: Vec<(&'static str, bool)>,
        force: bool,
    ) {
        let ons: Vec<&'static str> = changes.iter().filter(|c| c.1).map(|c| c.0).collect();
        let offs: Vec<&'static str> = changes.iter().filter(|c| !c.1).map(|c| c.0).collect();
        self.task(
            ctx,
            Some("Changing privacy settings"),
            move || {
                let mut msgs = vec![];
                if !ons.is_empty() {
                    msgs.push(apply(&ons, true, force)?);
                }
                if !offs.is_empty() {
                    msgs.push(apply(&offs, false, force)?);
                }
                Ok::<_, String>(msgs.join(" "))
            },
            move |a, r| {
                a.tweak_state = None;
                match r {
                    Ok(m) => a.note(true, m),
                    Err(e) if e == crate::elevated::NO_POINT => {
                        a.confirm = Some(crate::Confirm::NoPoint(crate::Retry::Privacy(changes)));
                    }
                    Err(e) => a.note(false, format!("{e} Nothing else was changed.")),
                }
            },
        );
    }

    fn privacy_win_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy() || self.tweak_state.is_none();
        let changes = self.privacy_changes();
        ui.horizontal(|ui| {
            if small_button(ui, "Use recommended", !busy).clicked() {
                let st = self.tweak_state.clone().unwrap_or_default();
                for (i, t) in TWEAKS.iter().enumerate() {
                    self.tweak_on[i] =
                        st.get(i).copied().unwrap_or(false) || RECOMMENDED.contains(&t.id);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if changes.is_empty() {
                    "Apply changes".to_string()
                } else {
                    format!("Apply {} changes", changes.len())
                };
                if button(ui, &label, ACCENT, !busy && !changes.is_empty()).clicked() {
                    self.confirm = Some(crate::Confirm::Privacy(changes.clone()));
                }
                if button(ui, "Reset", RAISED, !busy && !changes.is_empty()).clicked() {
                    self.tweak_on = self.tweak_state.clone().unwrap_or_default();
                }
            });
        });
    }

    fn privacy_win_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let Some(state) = self.tweak_state.clone() else {
            ui.label(muted("Reading your current settings…"));
            return;
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for g in GROUPS {
                card(ui, |ui| {
                    ui.label(title(g, 16.0));
                    for (i, t) in TWEAKS.iter().enumerate().filter(|(_, t)| t.group == *g) {
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 120.0).max(120.0);
                            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                ui.add_enabled(!busy, egui::Checkbox::new(&mut self.tweak_on[i], RichText::new(t.name).color(TEXT)));
                                ui.label(muted(t.note).size(12.5));
                            });
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                ui.add_space(4.0);
                                let now = state.get(i).copied().unwrap_or(false);
                                ui.label(if now { caps("Protected").color(SUCCESS) } else { caps("Windows default") });
                                if self.tweak_on[i] != now {
                                    ui.label(caps(if self.tweak_on[i] { "→ will turn on" } else { "→ will undo" }).color(GLOW));
                                }
                            });
                        });
                        ui.add_space(2.0);
                    }
                });
                ui.add_space(8.0);
            }
            ui.label(muted("A ticked box means the protection is on. Windows Home and Pro always send a small amount of required diagnostic data; only Enterprise and Education can turn it off completely."));
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn machine_task_rejects_anything_not_in_the_table() {
        let a =
            |v: &[&str]| super::apply_machine(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(a(&["set|HKLM\\SOFTWARE\\Evil|Run|1"]).is_err());
        assert!(a(&["set|HKCU\\Software\\Microsoft\\Siuf\\Rules|NumberOfSIUFInPeriod|0"]).is_err());
        assert!(a(&["svc|Spooler|4"]).is_err());
        assert!(a(&["svc|DiagTrack|9"]).is_err());
        assert!(a(&["rm -rf"]).is_err());
    }

    #[test]
    fn undo_uses_the_recorded_value_then_the_windows_default() {
        let mut j = super::Journal::new();
        let (k, n) = (
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
            "Enabled",
        );
        j.insert(format!("{k}|{n}"), Some(7));
        let (ops, _) = super::plan(&["ad-id"], false, &mut j);
        assert!(ops.contains(&(k, n, Some(7))), "recorded value restored");
        assert!(
            ops.iter().any(|o| o.0.starts_with("HKLM") && o.2.is_none()),
            "no record: Windows default"
        );
        assert!(j.is_empty());
    }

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
