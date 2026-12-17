#![windows_subsystem = "windows"] // no console window
// shortcut: every page lives in this one file (~2,700 lines); split into one module per page before adding more pages.

mod apps;
mod auto;
mod clean;
mod cleanerml;
mod cli;
mod db;
mod disk;
mod elevated;
mod plugins;
mod privacy_page;
mod recycle;
mod registry;
mod settings;
mod shred;
mod startup;
mod sys;
mod tools;
mod ui;
mod updater;
mod updates;
mod win_privacy;
mod winapp2;

use clean::{Stats, Target};
use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, vec2};
use registry::Issue;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use sys::VERSION;
use ui::*;

#[derive(PartialEq, Clone, Copy, Debug)]
enum Page {
    Dashboard,
    Health,
    Custom,
    Software,
    Uninstaller,
    Startup,
    Plugins,
    Disk,
    Duplicates,
    Restore,
    Wiper,
    Privacy,
    WinPrivacy,
    DeepScan,
    Registry,
    Drivers,
    Settings,
}

type NavList = [(Page, char, &'static str)];
const MAIN_PAGES: &NavList = &[
    (Page::Dashboard, ic::HOME, "Dashboard"),
    (Page::Health, ic::HEART, "Health Check"),
    (Page::Custom, ic::BROOM, "Custom Clean"),
    (Page::Startup, ic::SPEED, "Startup & Speed"),
    (Page::Software, ic::SYNC, "Software Updater"),
];
const TOOL_PAGES: &NavList = &[
    (Page::Uninstaller, ic::TRASH, "Uninstaller"),
    (Page::Plugins, ic::PUZZLE, "Browser Plugins"),
    (Page::Disk, ic::PIE, "Disk Analyzer"),
    (Page::Duplicates, ic::COPY, "Duplicate Finder"),
    (Page::Restore, ic::HISTORY, "System Restore"),
    (Page::Privacy, ic::SHIELD, "Privacy Tools"),
    (Page::WinPrivacy, ic::HIDE, "Windows Privacy"),
    (Page::DeepScan, ic::SEARCH, "Deep Scan"),
];
/// Shown only in Expert mode: useful, but easy to misuse or rarely needed.
const ADVANCED_PAGES: &NavList = &[
    (Page::Wiper, ic::LOCK, "Drive Wiper"),
    (Page::Registry, ic::WRENCH, "Registry"),
    (Page::Drivers, ic::DEVICES, "Drivers"),
];

type Apply = Box<dyn FnOnce(&mut App) + Send>;

enum Msg {
    Start(usize),
    One(usize, Stats),
    Apply(Apply),
}

pub(crate) enum Confirm {
    Clean(Vec<usize>),
    Fix,
    Uninstall(apps::App),
    Leftover(PathBuf),
    DeleteDupes,
    DeletePoint(i64),
    Wipe(usize, bool),
    Drivers,
    Shred(PathBuf),
    DeleteDeep,
    Privacy(Vec<(&'static str, bool)>),
    /// Windows didn't make a new restore point; ask before going on without one.
    NoPoint(Retry),
}

/// An administrator change to run again without a new restore point.
#[derive(Clone)]
pub(crate) enum Retry {
    Privacy(Vec<(&'static str, bool)>),
    Drivers(Vec<String>),
}

/// One line of the Custom Clean file list. `bytes` 0 on a file line means it is cleaned
/// inside (a database or registry key) rather than deleted.
#[derive(PartialEq)]
enum Kind {
    Head,
    File,
    Note,
}

struct LogRow {
    kind: Kind,
    text: String,
    bytes: u64,
}

struct App {
    page: Page,
    search: String,
    st: settings::Settings,
    draft: settings::Settings,
    exclusions_text: String,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    busy: Option<String>,
    notice: Option<(bool, String)>,
    confirm: Option<Confirm>,
    report: Option<String>,
    update: Option<(String, String)>,
    stop: Arc<AtomicBool>,
    seen: Arc<AtomicU64>,
    // Cleaning
    targets: Arc<Vec<Target>>,
    on: Vec<bool>,
    results: Vec<Option<Stats>>,
    current: Option<usize>,
    progress: (usize, usize),
    last_run: Option<(bool, Stats)>,
    /// Custom Clean's file list: every file found, grouped under its item.
    log: Vec<LogRow>,
    // Registry
    issues: Option<Vec<Issue>>,
    last_backup: Option<PathBuf>,
    // Tools
    startup: Option<Vec<startup::Item>>,
    ctx_menu: Option<Vec<(String, String)>>,
    startup_tab: usize,
    drivers: Option<Vec<updates::Driver>>,
    packages: Option<Vec<updates::Package>>,
    /// Windows Privacy: which switches are ticked, and which are already on.
    tweak_on: Vec<bool>,
    tweak_state: Option<Vec<bool>>,
    tweak_loading: bool,
    apps: Option<Vec<apps::App>>,
    filter: String,
    exts: Option<Vec<plugins::Extension>>,
    disk_root: String,
    disk_tab: usize,
    analysis: Option<Arc<disk::Analysis>>,
    tree_dir: Option<PathBuf>,
    dupe_root: String,
    dupes: Option<Vec<Vec<(PathBuf, u64, bool)>>>,
    points: Option<Vec<tools::Point>>,
    drives: Option<Vec<tools::Drive>>,
    // System status
    cpu_prev: (u64, u64),
    history: std::collections::VecDeque<(f32, f32)>,
    // Privacy tools
    cookie_sites: Option<Vec<(String, u64)>>,
    new_keep: String,
    shred_path: String,
    chaff_dir: String,
    chaff_count: usize,
    deep_root: String,
    deep: Option<Vec<(PathBuf, u64, bool)>>,
    custom_text: String,
    cpu: f32,
    ram: f32,
    sampled: std::time::Instant,
    /// For background threads that aren't `task`s to wake the window.
    repaint: egui::Context,
    /// Recent cleans for Settings; cleared after each clean.
    recent: Option<Vec<String>>,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        ui::setup(ctx);
        // Cleaners load in the background (community rules check thousands of apps).
        let targets: Vec<clean::Target> = vec![];
        let on = targets.iter().map(|t| t.default_on).collect();
        let n = targets.len();
        let (tx, rx) = mpsc::channel();
        let st = settings::load();
        let home = sys::env_path("USERPROFILE").display().to_string();
        let mut app = App {
            page: Page::Dashboard,
            search: String::new(),
            exclusions_text: st.exclusions.join("\n"),
            draft: st.clone(),
            st,
            tx,
            rx,
            busy: None,
            notice: None,
            confirm: None,
            log: vec![],
            report: None,
            update: None,
            stop: Arc::new(AtomicBool::new(false)),
            seen: Arc::new(AtomicU64::new(0)),
            targets: Arc::new(targets),
            on,
            results: vec![None; n],
            current: None,
            progress: (0, 0),
            last_run: None,
            issues: None,
            last_backup: None,
            startup: None,
            ctx_menu: None,
            startup_tab: 0,
            drivers: None,
            packages: None,
            tweak_on: vec![false; win_privacy::TWEAKS.len()],
            tweak_state: None,
            tweak_loading: false,
            apps: None,
            filter: String::new(),
            exts: None,
            disk_root: home.clone(),
            disk_tab: 0,
            analysis: None,
            tree_dir: None,
            dupe_root: home,
            dupes: None,
            points: None,
            drives: None,
            cpu_prev: sys::cpu_times(),
            history: Default::default(),
            cookie_sites: None,
            new_keep: String::new(),
            shred_path: String::new(),
            chaff_dir: sys::env_path("USERPROFILE")
                .join("Documents\\Chaff")
                .display()
                .to_string(),
            chaff_count: 20,
            deep_root: sys::env_path("USERPROFILE").display().to_string(),
            deep: None,
            custom_text: settings::load().custom_paths.join("\n"),
            cpu: 0.0,
            ram: sys::ram_percent(),
            sampled: std::time::Instant::now(),
            repaint: ctx.clone(),
            recent: None,
        };
        app.reload_targets();
        // Quiet start-up work: dashboard startup count and the once-a-day update check.
        app.task(ctx, None, startup::list, |a, v| a.startup = Some(v));
        app.task(ctx, None, updater::check_if_due, |a, u| a.update = u);
        if let Some(w) = sys::other_user_warning() {
            app.notice = Some((false, w));
        } else if let Some((p, _)) = sys::last_crash() {
            let ts: u64 = p
                .file_stem()
                .and_then(|s| {
                    s.to_string_lossy()
                        .trim_start_matches("crash-")
                        .parse()
                        .ok()
                })
                .unwrap_or(0);
            if ts > app.st.seen_crash {
                app.notice = Some((false, "Scour closed unexpectedly last time. Use \"Report a problem\" (top right) to tell us; you'll see everything before it's sent.".into()));
                app.st = settings::update(|s| s.seen_crash = ts);
            }
        }
        app
    }

    /// Run `work` on a thread, then `apply` its result on the UI thread.
    /// With a label, the app shows it as busy and blocks other jobs until done.
    fn task<R: Send + 'static>(
        &mut self,
        ctx: &egui::Context,
        label: Option<&str>,
        work: impl FnOnce() -> R + Send + 'static,
        apply: impl FnOnce(&mut App, R) + Send + 'static,
    ) {
        let blocking = label.is_some();
        if blocking {
            self.busy = label.map(str::to_string);
            self.notice = None;
            self.stop.store(false, Ordering::Relaxed);
            self.seen.store(0, Ordering::Relaxed);
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = work();
            let _ = tx.send(Msg::Apply(Box::new(move |a: &mut App| {
                if blocking {
                    a.busy = None;
                }
                apply(a, r);
            })));
            ctx.request_repaint();
        });
    }

    fn note(&mut self, ok: bool, msg: impl Into<String>) {
        self.notice = Some((ok, msg.into()));
    }

    /// True when every picked item has a fresh scan, so a clean can delete exactly that list.
    fn scanned(&self, picked: &[usize]) -> bool {
        self.last_run.as_ref().is_some_and(|(deleted, _)| !deleted)
            && !picked.is_empty()
            && picked
                .iter()
                .all(|&i| self.results.get(i).is_some_and(Option::is_some))
    }

    /// Analyze (`delete` false) or clean exactly what the last Analyze listed (`delete` true).
    fn run_clean(&mut self, ctx: &egui::Context, picked: Vec<usize>, delete: bool) {
        let scans: Vec<Option<Stats>> = picked
            .iter()
            .map(|&i| self.results.get(i).cloned().flatten())
            .collect();
        clean::STOP.store(false, Ordering::Relaxed);
        self.results = vec![None; self.on.len()];
        self.last_run = None;
        self.log.clear();
        self.progress = (0, picked.len());
        let (targets, tx, rctx) = (self.targets.clone(), self.tx.clone(), ctx.clone());
        self.task(
            ctx,
            Some(if delete { "Cleaning" } else { "Scanning" }),
            move || {
                // One clean at a time: the background helper or a scheduled clean may be running.
                let Some(_lock) = clean::lock() else {
                    return false;
                };
                for (i, scan) in picked.into_iter().zip(scans) {
                    if clean::STOP.load(Ordering::Relaxed) {
                        break;
                    }
                    let _ = tx.send(Msg::Start(i));
                    rctx.request_repaint();
                    let started = std::time::Instant::now();
                    let s = match (delete, scan) {
                        (false, _) => clean::run(&targets[i], false),
                        (true, Some(scan)) => clean::apply(&targets[i], &scan),
                        // Never delete what wasn't scanned and shown first.
                        (true, None) => continue,
                    };
                    let what = format!("{} ({})", targets[i].name, targets[i].id);
                    let ms = started.elapsed().as_millis();
                    if delete {
                        clean::receipt(&format!("{what} in {ms} ms"), &s);
                    } else {
                        sys::log(&format!("scan {what}: {} files, {ms} ms", s.files));
                    }
                    let _ = tx.send(Msg::One(i, s));
                }
                true
            },
            move |a, ran| {
                if !ran {
                    a.note(
                        false,
                        "Another clean is running (automatic or scheduled). Try again in a minute.",
                    );
                    return;
                }
                a.recent = None;
                let mut total = Stats::default();
                a.results.iter().flatten().for_each(|s| total.add(s));
                // BleachBit-style totals at the end of the file list.
                if !a.log.is_empty() {
                    let (d, f) = if delete {
                        ("Disk space recovered", "Files deleted")
                    } else {
                        ("Disk space to be recovered", "Files to be deleted")
                    };
                    a.log.push(LogRow {
                        kind: Kind::Head,
                        text: format!("{d}: {}", size(total.bytes)),
                        bytes: 0,
                    });
                    a.log.push(LogRow {
                        kind: Kind::Note,
                        text: format!("{f}: {}", total.files),
                        bytes: 0,
                    });
                    if total.skipped > 0 {
                        a.log.push(LogRow {
                            kind: Kind::Note,
                            text: format!(
                                "Skipped (in use, excluded or need administrator): {}",
                                total.skipped
                            ),
                            bytes: 0,
                        });
                    }
                }
                a.last_run = Some((delete, total.clone()));
                a.current = None;
                a.st = settings::update(|s| {
                    s.last_scan = sys::now();
                    if delete {
                        s.total_cleaned += total.bytes;
                        s.junk_found = 0;
                    } else {
                        s.junk_found = total.bytes;
                    }
                });
            },
        );
    }

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Start(i) => self.current = Some(i),
                // A result for a list that has since been reloaded is dropped.
                Msg::One(i, s) if i < self.results.len() && i < self.targets.len() => {
                    self.log_item(i, &s);
                    self.results[i] = Some(s);
                    self.progress.0 += 1;
                }
                Msg::One(..) => {}
                Msg::Apply(f) => f(self),
            }
        }
        if self.sampled.elapsed().as_secs_f32() >= 1.0 {
            let (i, t) = sys::cpu_times();
            let (di, dt) = (
                i.saturating_sub(self.cpu_prev.0),
                t.saturating_sub(self.cpu_prev.1),
            );
            self.cpu = if dt == 0 {
                0.0
            } else {
                1.0 - di as f32 / dt as f32
            };
            self.cpu_prev = (i, t);
            self.ram = sys::ram_percent();
            self.sampled = std::time::Instant::now();
            self.history.push_back((self.cpu, self.ram));
            if self.history.len() > 60 {
                self.history.pop_front();
            }
        }
    }

    fn busy(&self) -> bool {
        self.busy.is_some()
    }

    fn busy_line(&self, ui: &mut egui::Ui) {
        let Some(label) = &self.busy else { return };
        let (d, t) = self.progress;
        let text = match (self.current, self.seen.load(Ordering::Relaxed)) {
            (Some(i), _) => format!("{label}: {}…", self.targets[i].name),
            (None, n) if n > 0 => format!("{label}… {n} files checked"),
            _ => format!("{label}…"),
        };
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(muted(text));
            if self.current.is_some() && ui.small_button("Stop").clicked() {
                clean::STOP.store(true, Ordering::Relaxed);
            }
        });
        if self.current.is_some() && t > 0 {
            ui.add(
                egui::ProgressBar::new(d as f32 / t as f32)
                    .desired_height(5.0)
                    .fill(ACCENT),
            );
        }
    }

    fn startup_counts(&self) -> (usize, usize) {
        self.startup.as_ref().map_or((0, 0), |v| {
            (
                v.iter().filter(|i| i.enabled).count(),
                v.iter().filter(|i| !i.enabled).count(),
            )
        })
    }

    fn default_targets(&self) -> Vec<usize> {
        (0..self.targets.len())
            .filter(|&i| self.targets[i].default_on)
            .collect()
    }

    /// Page layout: header on top, action bar pinned to the bottom, body fills what's left.
    /// Nothing is sized by guesswork, so nothing gets cut off at any display scaling.
    fn page(
        &mut self,
        ui: &mut egui::Ui,
        heading: &str,
        sub: &str,
        bottom: fn(&mut App, &mut egui::Ui),
        body: fn(&mut App, &mut egui::Ui),
    ) {
        ui.label(title(heading, 26.0));
        if !sub.is_empty() {
            ui.label(muted(sub));
        }
        ui.add_space(8.0);
        egui::Panel::bottom(("bottom", heading))
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 8,
                bottom: 0,
            }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| bottom(self, ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| body(self, ui));
    }

    // ---------- Dashboard & cleaning ----------

    fn dashboard(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.dashboard_body(ui));
    }

    /// Health score, 0..100, from things Scour actually measured: junk above the
    /// Smart Cleaning limit and programs starting with Windows. None before the first scan.
    fn score(&self) -> Option<u32> {
        if self.st.last_scan == 0 {
            return None;
        }
        let limit = (self.st.threshold_mb * 1024 * 1024).max(1) as f32;
        let junk = (self.st.junk_found as f32 / limit * 15.0).min(30.0);
        let startup = (self.startup_counts().0.saturating_sub(6) as f32 * 2.0).min(20.0);
        Some((100.0 - junk - startup).round() as u32)
    }

    fn dashboard_body(&mut self, ui: &mut egui::Ui) {
        let gap = 14.0;
        let right_w = 200.0;
        let left_w = (ui.available_width() - right_w - gap).max(420.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            ui.vertical(|ui| {
                ui.set_min_width(left_w);
                ui.set_max_width(left_w);
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                self.health_card(ui);
                let w = (left_w - 2.0 * gap) / 3.0;
                let (_, asleep) = self.startup_counts();
                let browsers: u64 = self
                    .targets
                    .iter()
                    .zip(&self.results)
                    .filter(|(t, _)| t.group == "Browsers")
                    .filter_map(|(_, r)| r.as_ref())
                    .map(|r| r.bytes)
                    .sum();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    stat(ui, "Junk Files", &size(self.st.junk_found), w);
                    stat(ui, "Startup Items", &format!("{asleep} asleep"), w);
                    stat(
                        ui,
                        "Browser Cache",
                        &if self.last_run.is_some() {
                            size(browsers)
                        } else {
                            "—".into()
                        },
                        w,
                    );
                });
                let mut go = None;
                card(ui, |ui| {
                    ui.label(RichText::new("One-Click Actions").size(16.0).color(TEXT));
                    let ow = ui.available_width() / 3.0 - 8.0;
                    ui.horizontal(|ui| {
                        if orb(ui, ic::SPEED, "Speed Up", ow).clicked() {
                            go = Some(Page::Startup);
                        }
                        // Scan first and show the list; the clean happens from Custom Clean.
                        if orb(ui, ic::DRIVE, "Free Space", ow).clicked() && !self.busy() {
                            let d = self.default_targets();
                            for (i, on) in self.on.iter_mut().enumerate() {
                                *on = d.contains(&i);
                            }
                            go = Some(Page::Custom);
                            self.run_clean(ui.ctx(), d, false);
                        }
                        if orb(ui, ic::SHIELD, "Privacy Shield", ow).clicked() {
                            go = Some(Page::Privacy);
                        }
                    });
                });
                if let Some(p) = go {
                    self.open(p);
                }
            });
            card(ui, |ui| {
                ui.set_width(right_w - 36.0);
                ui.label(RichText::new("Performance Monitor").size(16.0).color(TEXT));
                ui.add_space(6.0);
                let cpu: Vec<f32> = self.history.iter().map(|h| h.0).collect();
                let ram: Vec<f32> = self.history.iter().map(|h| h.1).collect();
                ui.label(muted(format!("CPU  {:.0}%", self.cpu * 100.0)));
                sparkline(ui, &cpu, 120.0, GLOW);
                ui.add_space(10.0);
                ui.label(muted(format!("RAM  {:.0}%", self.ram * 100.0)));
                sparkline(ui, &ram, 120.0, ACCENT);
                ui.add_space(4.0);
                ui.label(RichText::new("Last 60 seconds").size(12.0).color(MUTED));
            });
        });
        if self.st.smart || self.st.browser_close {
            let s = if self.st.paused_until > sys::now() {
                "Background helper is paused.".to_string()
            } else if self.st.bg_status.is_empty() {
                "Background helper is on.".to_string()
            } else {
                format!(
                    "Background helper: {} ({})",
                    self.st.bg_status,
                    sys::ago(self.st.bg_status_at).to_lowercase()
                )
            };
            ui.add_space(8.0);
            ui.label(muted(s));
        }
    }

    fn health_card(&mut self, ui: &mut egui::Ui) {
        let score = self.score();
        card(ui, |ui| {
            ui.label(RichText::new("System Health Check").size(16.0).color(TEXT));
            ui.horizontal(|ui| {
                ring(ui, 150.0, score.map_or(0.0, |s| s as f32 / 100.0));
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(14.0);
                    let (head, line) = match score {
                        None => ("Not scanned yet".to_string(), "Run a scan to see how your PC is doing."),
                        Some(s) if s >= 90 => (format!("{s}% Optimized"), "Your system is running smoothly."),
                        Some(s) if s >= 70 => (format!("{s}% Optimized"), "A little cleanup will help."),
                        Some(s) => (format!("{s}% Optimized"), "Time for a cleanup."),
                    };
                    ui.label(RichText::new(head).size(28.0).family(semibold()).color(TEXT))
                        .on_hover_text("Based on junk compared with your Smart Cleaning limit, and how many programs start with Windows.");
                    ui.label(muted(line));
                    ui.label(muted(format!("Last scan: {}.", sys::ago(self.st.last_scan).to_lowercase())));
                    ui.add_space(8.0);
                    let busy = self.busy();
                    if ui.horizontal(|ui| button(ui, "Run Smart Scan", ACCENT, !busy)).inner.clicked() {
                        let all = self.default_targets();
                        self.run_clean(ui.ctx(), all, false);
                        self.task(ui.ctx(), None, startup::list, |a, v| a.startup = Some(v));
                    }
                });
            });
            self.busy_line(ui);
        });
    }

    fn health(&mut self, ui: &mut egui::Ui) {
        self.page(
            ui,
            "Health Check",
            "Find and remove junk files in one step.",
            App::health_bottom,
            App::health_body,
        );
    }

    fn health_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        if self.busy() {
            return;
        }
        let all = self.default_targets();
        ui.horizontal(|ui| match self.last_run.clone() {
            None => {
                if button(ui, "Scan PC", ACCENT, true).clicked() {
                    self.run_clean(ui.ctx(), all, false);
                }
            }
            Some((true, t)) => {
                if button(ui, "Scan again", RAISED, true).clicked() {
                    self.run_clean(ui.ctx(), all, false);
                }
                if t.skipped > 0 {
                    ui.label(muted(format!(
                        "{} files were in use or need administrator rights, so they were skipped.",
                        t.skipped
                    )));
                }
            }
            Some((false, t)) => {
                if button(ui, "Clean now", ACCENT, t.files > 0 && self.scanned(&all)).clicked() {
                    self.confirm = Some(Confirm::Clean(all));
                }
                if button(ui, "Review details", RAISED, true).clicked() {
                    self.open(Page::Custom);
                }
            }
        });
    }

    fn health_body(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| match self.last_run.clone() {
                None => {
                    // The 3D ring fills as each item is scanned.
                    let (done, all) = self.progress;
                    let v = if self.busy() && all > 0 { done as f32 / all as f32 } else { 0.0 };
                    ui.horizontal(|ui| {
                        ring(ui, 120.0, v);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(26.0);
                            ui.label(title(if self.busy() { "Checking your PC" } else { "Ready when you are" }, 19.0));
                            ui.label(muted("Scans temporary files, browser and app caches, the Recycle Bin and more. Nothing is deleted until you choose to."));
                        });
                    });
                }
                Some((deleted, total)) => {
                    let (big, color, line) = if deleted {
                        (size(total.bytes), SUCCESS, format!("freed from {} files", total.files))
                    } else if total.files == 0 {
                        ("All clean".into(), SUCCESS, "nothing to remove right now".into())
                    } else {
                        (size(total.bytes), DATA, format!("of junk found in {} files", total.files))
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(big).size(34.0).family(semibold()).color(color));
                        ui.label(muted(line));
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for group in clean::GROUPS {
                            let mut g = Stats::default();
                            self.targets.iter().zip(&self.results).filter(|(t, _)| t.group == group).filter_map(|(_, r)| r.as_ref()).for_each(|s| g.add(s));
                            egui::Frame::new().fill(RAISED).corner_radius(8).inner_margin(12).show(ui, |ui| {
                                ui.set_min_width(110.0);
                                ui.label(muted(group));
                                ui.label(title(&size(g.bytes), 16.0));
                            });
                        }
                    });
                }
            });
        });
    }

    fn custom(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Custom Clean", "Choose exactly what to clean. Hover over the info icon to see what each item is and what you lose. Close your browsers first.", App::custom_bottom, App::custom_body);
    }

    fn custom_bottom(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        if busy {
            self.busy_line(ui);
        } else if let Some((deleted, t)) = &self.last_run {
            let verb = if *deleted { "Freed" } else { "Found" };
            let extra = if t.skipped > 0 {
                format!(
                    " · {} skipped (in use, excluded, or need administrator)",
                    t.skipped
                )
            } else {
                String::new()
            };
            ui.label(
                RichText::new(format!(
                    "{verb} {} in {} files{extra}",
                    size(t.bytes),
                    t.files
                ))
                .color(TEXT),
            );
        }
        let picked: Vec<usize> = (0..self.on.len()).filter(|&i| self.on[i]).collect();
        ui.horizontal(|ui| {
            if !sys::is_admin()
                && small_button(ui, "Restart as administrator", !busy)
                    .on_hover_text(
                        "Needed for Windows Update files, Delivery Optimization and Windows.old",
                    )
                    .clicked()
                && sys::relaunch_as_admin()
            {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ready = self.scanned(&picked);
                if button(ui, "Run Cleaner", ACCENT, !busy && ready)
                    .on_disabled_hover_text(
                        "Press Analyze first: Scour only deletes files it has shown you.",
                    )
                    .clicked()
                {
                    self.confirm = Some(Confirm::Clean(picked.clone()));
                }
                if button(ui, "Analyze", RAISED, !busy && !picked.is_empty()).clicked() {
                    self.run_clean(ui.ctx(), picked, false);
                }
            });
        });
    }

    /// BleachBit-style two panes: items to tick on the left, every file found on the right.
    fn custom_body(&mut self, ui: &mut egui::Ui) {
        // Fixed share of the width: the item list stays readable, the file list gets the rest.
        let w = (ui.available_width() * 0.46).clamp(250.0, 420.0);
        egui::Panel::left("clean-items")
            .resizable(false)
            .exact_size(w)
            .show_separator_line(true)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 0,
                right: 10,
                top: 0,
                bottom: 0,
            }))
            .show(ui, |ui| self.custom_items(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 10,
                right: 0,
                top: 0,
                bottom: 0,
            }))
            .show(ui, |ui| self.custom_log(ui));
    }

    /// Add one item's result to the file list.
    fn log_item(&mut self, i: usize, s: &Stats) {
        if s.files == 0 && s.samples.is_empty() {
            return;
        }
        self.log.push(LogRow {
            kind: Kind::Head,
            text: self.targets[i].name.clone(),
            bytes: s.bytes,
        });
        self.log.extend(s.samples.iter().map(|(p, b)| LogRow {
            kind: Kind::File,
            text: sys::redact(&p.display().to_string()),
            bytes: *b,
        }));
        if s.samples.len() >= clean::SAMPLES && s.files > s.samples.len() as u64 {
            self.log.push(LogRow {
                kind: Kind::Note,
                text: format!("… and {} more files", s.files - s.samples.len() as u64),
                bytes: 0,
            });
        }
    }

    fn custom_log(&mut self, ui: &mut egui::Ui) {
        let deleted = self.last_run.as_ref().is_some_and(|(d, _)| *d);
        let files = self.log.iter().filter(|r| r.kind == Kind::File).count();
        ui.label(title(
            &if self.log.is_empty() {
                "Files".to_string()
            } else if deleted {
                format!("Cleaned · {files} files")
            } else {
                format!("Would be removed · {files} files")
            },
            15.0,
        ));
        if self.log.is_empty() {
            ui.add_space(6.0);
            ui.label(muted(if self.busy() {
                "Scanning… files appear here as each item finishes."
            } else {
                "Tick items on the left and press Analyze. Every file that would be removed is listed here, with its size, before anything is deleted."
            }));
            return;
        }
        ui.add_space(4.0);
        let font = egui::FontId::proportional(12.5);
        let row_h = ui.fonts_mut(|f| f.row_height(&font)) + 4.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, row_h, self.log.len(), |ui, range| {
                for r in &self.log[range] {
                    ui.horizontal(|ui| {
                        ui.set_height(row_h);
                        if r.kind == Kind::Head {
                            ui.label(
                                RichText::new(&r.text)
                                    .font(font.clone())
                                    .strong()
                                    .color(TEXT),
                            );
                            if r.bytes > 0 {
                                ui.label(
                                    RichText::new(size(r.bytes)).font(font.clone()).color(DATA),
                                );
                            }
                            return;
                        }
                        // Size column, then the file name, then its folder (dimmed, cut from the end).
                        let (w, _) =
                            ui.allocate_exact_size(vec2(74.0, row_h), egui::Sense::hover());
                        let what = match (&r.kind, r.bytes) {
                            (_, b) if b > 0 => size(b),
                            (Kind::File, _) => "inside".into(),
                            _ => String::new(),
                        };
                        ui.painter().text(
                            w.right_center() - vec2(10.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            what,
                            font.clone(),
                            DATA,
                        );
                        let (name, folder) = match r.text.rsplit_once('\\') {
                            Some((d, n)) if r.kind == Kind::File && !n.is_empty() => (n, d),
                            _ => (r.text.as_str(), ""),
                        };
                        ui.label(RichText::new(name).font(font.clone()).color(TEXT))
                            .on_hover_text(&r.text);
                        if !folder.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(folder).font(font.clone()).color(MUTED),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&r.text);
                        }
                    });
                }
            });
    }

    fn custom_items(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let admin = sys::is_admin();
        let expert = self.st.expert;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in clean::GROUPS {
                    let n = self.targets.iter().filter(|t| t.group == group).count();
                    if n == 0 {
                        continue;
                    }
                    card(ui, |ui| {
                        let mut items = |ui: &mut egui::Ui| {
                            for (i, t) in self
                                .targets
                                .iter()
                                .enumerate()
                                .filter(|(_, t)| t.group == group)
                            {
                                ui.horizontal(|ui| {
                                    let why = if t.expert && !expert {
                                        Some("Expert mode")
                                    } else if t.admin && !admin {
                                        Some("admin")
                                    } else {
                                        None
                                    };
                                    let label = match why {
                                        Some(w) => format!("{} ({w})", t.name),
                                        None => t.name.clone(),
                                    };
                                    // Long names wrap instead of pushing the size off the card.
                                    let reserve = if self.results[i].is_some() { 92.0 } else { 26.0 };
                                    let text_w = (ui.available_width() - reserve).max(80.0);
                                    let on = &mut self.on[i];
                                    ui.allocate_ui_with_layout(
                                        vec2(text_w, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                            ui.add_enabled(
                                                !busy && why.is_none(),
                                                egui::Checkbox::new(on, RichText::new(label).color(TEXT)),
                                            )
                                            .on_disabled_hover_text(match why {
                                                Some("admin") => "Needs administrator rights: use Restart as administrator below.",
                                                _ => "Turn on Expert mode in Settings to use this.",
                                            });
                                        },
                                    );
                                    ui.label(icon(ic::INFO, 13.0, MUTED)).on_hover_text(&t.note);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some(s) = &self.results[i] {
                                            if s.bytes > 0 {
                                                ui.label(RichText::new(size(s.bytes)).color(DATA));
                                            } else if s.files > 0 {
                                                ui.label(
                                                    RichText::new(format!("{} items", s.files))
                                                        .color(DATA),
                                                );
                                            } else {
                                                ui.label(muted("Clean"));
                                            }
                                        }
                                    });
                                });
                            }
                        };
                        // Long community lists start folded so the page stays readable.
                        if group == "Community" {
                            egui::CollapsingHeader::new(title(
                                &format!("Community rules ({n} apps found on this PC)"),
                                15.0,
                            ))
                            .id_salt("community")
                            .show(ui, |ui| items(ui));
                        } else {
                            ui.label(title(group, 15.0));
                            items(ui);
                        }
                    });
                    ui.add_space(8.0);
                }
            });
    }

    /// Reload the list of cleaning items (after rules, custom folders or Expert mode change).
    /// Load every cleaner (built-in, yours, community) off the window's thread.
    fn reload_targets(&mut self) {
        // Busy while loading: no scan can start against a list that is about to change.
        self.busy = Some("Loading cleaners".into());
        let (tx, ctx) = (self.tx.clone(), self.repaint.clone());
        std::thread::spawn(move || {
            let t = clean::targets();
            let _ = tx.send(Msg::Apply(Box::new(move |a: &mut App| {
                if a.busy.as_deref() == Some("Loading cleaners") {
                    a.busy = None;
                }
                a.set_targets(t);
            })));
            ctx.request_repaint();
        });
    }

    fn set_targets(&mut self, t: Vec<clean::Target>) {
        self.on = t.iter().map(|t| t.default_on).collect();
        self.results = vec![None; t.len()];
        self.targets = Arc::new(t);
        self.last_run = None;
        self.log.clear();
    }

    // ---------- Optimizer & startup ----------

    fn load_startup(&mut self, ctx: &egui::Context) {
        self.task(
            ctx,
            Some("Reading startup programs"),
            || (startup::list(), startup::context_menu()),
            |a, (v, c)| {
                a.startup = Some(v);
                a.ctx_menu = Some(c);
            },
        );
    }

    fn toggle_startup(&mut self, ctx: &egui::Context, idx: usize, on: bool) {
        let Some(item) = self.startup.as_ref().and_then(|v| v.get(idx)).cloned() else {
            return;
        };
        self.task(
            ctx,
            Some("Applying"),
            move || startup::set_enabled(&item, on),
            move |a, r| match r {
                Ok(()) => {
                    if let Some(i) = a.startup.as_mut().and_then(|v| v.get_mut(idx)) {
                        i.enabled = on;
                    }
                }
                Err(e) => a.note(false, e),
            },
        );
    }

    fn ensure_startup(&mut self, ui: &mut egui::Ui) -> bool {
        if self.startup.is_some() && self.ctx_menu.is_some() {
            return true;
        }
        if !self.busy() {
            self.load_startup(ui.ctx());
        }
        false
    }

    fn optimizer_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let (on, off) = self.startup_counts();
        ui.horizontal(|ui| {
            ui.label(muted(format!("{on} awake · {off} asleep")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_button(ui, "Refresh", !self.busy()).clicked() {
                    self.startup = None;
                }
            });
        });
    }

    fn startup_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Startup & Speed", "Everything that starts with Windows: startup programs, scheduled tasks and right-click menu add-ons. Put programs to sleep so they stop slowing down startup; they stay installed, and you can wake them any time.", App::optimizer_bottom, App::startup_body);
    }

    fn startup_body(&mut self, ui: &mut egui::Ui) {
        if !self.ensure_startup(ui) {
            return;
        }
        ui.horizontal(|ui| {
            for (i, t) in ["Windows startup", "Scheduled tasks", "Context menu"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.startup_tab, i, *t);
            }
        });
        let busy = self.busy();
        let mut act = None;
        let tab = self.startup_tab;
        list(ui, |ui| {
            if tab == 2 {
                for (i, (name, area)) in self.ctx_menu.iter().flatten().enumerate() {
                    row(
                        ui,
                        i,
                        |ui| {
                            ui.label(RichText::new(name).color(TEXT));
                        },
                        |ui| {
                            ui.label(muted(area));
                        },
                    );
                }
                ui.label(muted(
                    "Shown for reference. To remove an entry, uninstall the program that added it.",
                ));
                return;
            }
            let mut any = false;
            for (i, it) in self
                .startup
                .iter()
                .flatten()
                .enumerate()
                .filter(|(_, it)| matches!(it.source, startup::Source::Task(_)) == (tab == 1))
            {
                any = true;
                row(
                    ui,
                    i,
                    |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&it.name).color(TEXT));
                            ui.label(
                                RichText::new(format!(
                                    "{}  ·  {}",
                                    it.kind(),
                                    sys::redact(&it.command)
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        });
                    },
                    |ui| {
                        let mut on = it.enabled;
                        let label = if on { "Enabled" } else { "Disabled" };
                        if ui
                            .add_enabled(!busy, egui::Checkbox::new(&mut on, label))
                            .changed()
                        {
                            act = Some((i, on));
                        }
                    },
                );
            }
            if !any {
                ui.label(muted("Nothing here."));
            }
        });
        if let Some((i, on)) = act {
            self.toggle_startup(ui.ctx(), i, on);
        }
    }

    // ---------- Updates ----------

    fn drivers_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Drivers", "Advanced. Windows Update already installs most drivers by itself; use this to check for optional ones.", App::drivers_bottom, App::drivers_body);
    }

    fn drivers_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        let picked = self.drivers.iter().flatten().filter(|d| d.on).count();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.drivers.as_ref().is_some_and(|d| !d.is_empty())
                && button(ui, "Install selected", ACCENT, !busy && picked > 0).clicked()
            {
                self.confirm = Some(Confirm::Drivers);
            }
            if button(
                ui,
                if self.drivers.is_some() {
                    "Scan again"
                } else {
                    "Scan drivers"
                },
                if self.drivers.is_some() {
                    RAISED
                } else {
                    ACCENT
                },
                !busy,
            )
            .clicked()
            {
                self.task(
                    ui.ctx(),
                    Some("Searching Windows Update"),
                    updates::drivers,
                    |a, r| match r {
                        Ok(v) => a.drivers = Some(v),
                        Err(e) => a.note(false, e),
                    },
                );
            }
        });
    }

    fn drivers_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        match &mut self.drivers {
            None => {
                card(ui, |ui| {
                    ui.label(title("Check for driver updates", 17.0));
                    ui.label(muted(
                        "Uses Microsoft's Windows Update catalog. This can take a minute.",
                    ));
                });
            }
            Some(list_) if list_.is_empty() => {
                card(ui, |ui| {
                    ui.label(title("Your drivers are up to date", 17.0).color(SUCCESS));
                    ui.label(muted("Windows Update has nothing newer for this PC."));
                });
            }
            Some(list_) => {
                ui.label(muted("Nothing is selected for you: Windows Update sometimes offers generic drivers older than your PC maker's. Compare the dates first. A restore point is made before installing."));
                list(ui, |ui| {
                    for (i, d) in list_.iter_mut().enumerate() {
                        row(
                            ui,
                            i,
                            |ui| {
                                ui.add_enabled(!busy, egui::Checkbox::without_text(&mut d.on));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&d.title).color(TEXT));
                                    let cur = if d.current.is_empty() {
                                        "unknown".to_string()
                                    } else {
                                        d.current.clone()
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  offered {}  ·  installed {cur}",
                                            d.class, d.date
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                });
                            },
                            |_| {},
                        );
                    }
                });
            }
        }
    }

    fn software(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Software Updater", "Finds outdated apps, including Microsoft Store apps and ones whose version Windows can't read, and updates them with Windows' own package manager (winget). Old versions can have security holes.", App::software_bottom, App::software_body);
    }

    fn software_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        let picked: Vec<updates::Package> = self
            .packages
            .iter()
            .flatten()
            .filter(|p| p.on)
            .cloned()
            .collect();
        let mut scan = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.packages.as_ref().is_some_and(|p| !p.is_empty()) && button(ui, "Update selected", ACCENT, !busy && !picked.is_empty()).clicked() {
                let p = picked.clone();
                self.task(
                    ui.ctx(),
                    Some("Updating apps (installers may ask for permission)"),
                    move || p.into_iter().map(|p| (p.name.clone(), updates::update(&p))).collect::<Vec<_>>(),
                    |a, done| {
                        let failed: Vec<String> = done.iter().filter(|d| !d.1).map(|d| d.0.clone()).collect();
                        let ok = done.len() - failed.len();
                        a.packages = None;
                        if failed.is_empty() {
                            a.note(true, format!("Updated {ok} apps."));
                        } else {
                            a.note(false, format!("Updated {ok} apps. Could not update: {}. Close them and try again.", failed.join(", ")));
                        }
                    },
                );
            }
            scan = button(ui, if self.packages.is_some() { "Scan again" } else { "Scan apps" }, if self.packages.is_some() { RAISED } else { ACCENT }, !busy).clicked();
        });
        if scan {
            self.task(
                ui.ctx(),
                Some("Checking for updates"),
                updates::outdated,
                |a, r| match r {
                    Ok(v) => a.packages = Some(v),
                    Err(e) => a.note(false, e),
                },
            );
        }
    }

    fn software_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        match &mut self.packages {
            None => {
                card(ui, |ui| {
                    ui.label(title("Check for app updates", 17.0));
                    ui.label(muted("Browsers, PDF readers, chat apps and more."));
                });
            }
            Some(p) if p.is_empty() => {
                card(ui, |ui| {
                    ui.label(title("All your apps are up to date", 17.0).color(SUCCESS));
                });
            }
            Some(p) => list(ui, |ui| {
                for (i, p) in p.iter_mut().enumerate() {
                    row(
                        ui,
                        i,
                        |ui| {
                            ui.add_enabled(!busy, egui::Checkbox::without_text(&mut p.on));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&p.name).color(TEXT));
                                ui.label(RichText::new(&p.id).size(12.0).color(MUTED));
                            });
                        },
                        |ui| {
                            ui.label(RichText::new(&p.available).color(SUCCESS));
                            ui.label(muted(format!("{}  →", p.current)));
                        },
                    );
                }
            }),
        }
    }

    // ---------- Registry ----------

    fn registry(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Registry", "Advanced. Removes leftovers that point to programs that no longer exist. Windows doesn't need registry cleaning to run well; a backup is always saved first.", App::registry_bottom, App::registry_body);
    }

    fn registry_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        let picked = self.issues.iter().flatten().filter(|i| i.on).count();
        let mut scan = false;
        ui.horizontal(|ui| {
            if let Some(dir) = self.last_backup.clone() {
                if small_button(ui, "Undo last fix", !busy).clicked() {
                    let d = dir.clone();
                    self.task(
                        ui.ctx(),
                        Some("Restoring"),
                        move || registry::restore(&d),
                        |a, r| match r {
                            Ok(()) => a.note(
                                true,
                                "Undo complete. The registry is back to how it was before the fix.",
                            ),
                            Err(e) => a.note(false, e),
                        },
                    );
                }
                if small_button(ui, "Open backups", true).clicked() {
                    let _ = sys::hidden("explorer.exe").arg(&dir).spawn();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.issues.as_ref().is_some_and(|v| !v.is_empty())
                    && button(ui, "Fix selected", ACCENT, !busy && picked > 0).clicked()
                {
                    self.confirm = Some(Confirm::Fix);
                }
                scan = button(
                    ui,
                    if self.issues.is_some() {
                        "Scan again"
                    } else {
                        "Scan for issues"
                    },
                    if self.issues.is_some() {
                        RAISED
                    } else {
                        ACCENT
                    },
                    !busy,
                )
                .clicked();
            });
        });
        if scan {
            self.task(
                ui.ctx(),
                Some("Scanning the registry"),
                registry::scan,
                |a, v| a.issues = Some(v),
            );
        }
    }

    fn registry_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        match &mut self.issues {
            None => {
                card(ui, |ui| {
                    ui.label(title("Scan for registry issues", 17.0));
                    ui.label(muted("Checks startup entries, application paths and the program name cache. Entries are only listed when their file is definitely gone."));
                });
            }
            Some(v) if v.is_empty() => {
                card(ui, |ui| {
                    ui.label(title("No issues found", 17.0).color(SUCCESS));
                    ui.label(muted(
                        "Every entry Scour checks points to a file that exists.",
                    ));
                });
            }
            Some(v) => {
                let picked = v.iter().filter(|i| i.on).count();
                let mut all = picked == v.len();
                if ui
                    .checkbox(
                        &mut all,
                        RichText::new(format!("{} issues found", v.len())).color(TEXT),
                    )
                    .changed()
                {
                    v.iter_mut().for_each(|i| i.on = all);
                }
                list(ui, |ui| {
                    for (n, issue) in v.iter_mut().enumerate() {
                        row(
                            ui,
                            n,
                            |ui| {
                                ui.add_enabled(!busy, egui::Checkbox::without_text(&mut issue.on));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(sys::redact(&issue.file)).color(TEXT));
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  {}",
                                            issue.category, issue.key
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                });
                            },
                            |_| {},
                        );
                    }
                });
            }
        }
    }

    // ---------- Tools ----------

    fn uninstaller(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Uninstaller", "Each program's own uninstaller runs; then Scour offers to move what it left behind to the Recycle Bin.", App::uninstaller_bottom, App::uninstaller_body);
    }

    fn uninstaller_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        ui.horizontal(|ui| {
            ui.label(icon(ic::SEARCH, 14.0, MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter programs")
                    .desired_width(240.0),
            )
            .widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::SearchInput, true, "Filter programs")
            });
            ui.label(muted(format!(
                "{} installed",
                self.apps.as_ref().map_or(0, Vec::len)
            )));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_button(ui, "Refresh", !self.busy()).clicked() {
                    self.apps = None;
                }
            });
        });
    }

    fn uninstaller_body(&mut self, ui: &mut egui::Ui) {
        if self.apps.is_none() {
            if !self.busy() {
                self.task(
                    ui.ctx(),
                    Some("Reading installed programs"),
                    apps::list,
                    |a, v| a.apps = Some(v),
                );
            }
            return;
        }
        let busy = self.busy();
        let f = self.filter.to_lowercase();
        let mut pick = None;
        list(ui, |ui| {
            for (i, a) in self.apps.iter().flatten().enumerate().filter(|(_, a)| {
                f.is_empty()
                    || a.name.to_lowercase().contains(&f)
                    || a.publisher.to_lowercase().contains(&f)
            }) {
                row(
                    ui,
                    i,
                    |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&a.name).color(TEXT));
                            let kind = if matches!(a.kind, apps::Kind::Store { .. }) {
                                "Store app"
                            } else {
                                "Program"
                            };
                            let sz = if a.size_kb > 0 {
                                format!("  ·  {}", size(a.size_kb * 1024))
                            } else {
                                String::new()
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{kind}  ·  {}  ·  {}{sz}",
                                    a.publisher, a.version
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        });
                    },
                    |ui| {
                        if small_button(ui, "Uninstall", !busy).clicked() {
                            pick = Some(i);
                        }
                    },
                );
            }
        });
        if let Some(i) = pick
            && let Some(app) = self.apps.as_ref().and_then(|v| v.get(i)).cloned()
        {
            self.confirm = Some(Confirm::Uninstall(app));
        }
    }

    fn plugins_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Browser Plugins", "Extensions in each browser and profile, with what they're allowed to do. Use Manage to turn them off or remove them in the browser.", App::plugins_bottom, App::plugins_body);
    }

    fn plugins_bottom(&mut self, ui: &mut egui::Ui) {
        let risky = self
            .exts
            .iter()
            .flatten()
            .filter(|e| !e.risks.is_empty())
            .count();
        ui.horizontal(|ui| {
            ui.label(muted(format!(
                "{} extensions · {risky} with powerful permissions",
                self.exts.as_ref().map_or(0, Vec::len)
            )));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_button(ui, "Refresh", true).clicked() {
                    self.exts = None;
                }
            });
        });
    }

    fn plugins_body(&mut self, ui: &mut egui::Ui) {
        let Some(exts) = self.exts.clone() else {
            if !self.busy() {
                self.task(
                    ui.ctx(),
                    Some("Reading browser extensions"),
                    plugins::list,
                    |a, v| a.exts = Some(v),
                );
            }
            return;
        };
        let mut open = None;
        list(ui, |ui| {
            if exts.is_empty() {
                ui.label(muted("No browser extensions found."));
            }
            for b in [
                "Google Chrome",
                "Microsoft Edge",
                "Brave",
                "Vivaldi",
                "Firefox",
            ] {
                let mine: Vec<&plugins::Extension> =
                    exts.iter().filter(|e| e.browser == b).collect();
                if mine.is_empty() {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(title(b, 15.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_button(ui, "Manage", true).clicked() {
                            open = Some(b);
                        }
                    });
                });
                for (i, e) in mine.iter().enumerate() {
                    row(
                        ui,
                        i,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&e.name).color(TEXT));
                                for r in &e.risks {
                                    ui.horizontal(|ui| {
                                        ui.label(icon(ic::WARNING, 12.0, AMBER));
                                        ui.label(RichText::new(*r).size(12.0).color(AMBER));
                                    });
                                }
                            });
                        },
                        |ui| {
                            if let Some(on) = e.enabled {
                                ui.label(
                                    RichText::new(if on { "On" } else { "Off" }).color(if on {
                                        SUCCESS
                                    } else {
                                        MUTED
                                    }),
                                );
                            }
                            ui.label(muted(format!("Profile: {}", e.profile)));
                        },
                    );
                }
                ui.add_space(8.0);
            }
        });
        if let Some(b) = open {
            plugins::open_manager(b);
        }
    }

    fn disk_page(&mut self, ui: &mut egui::Ui) {
        self.page(
            ui,
            "Disk Analyzer",
            "See what takes up space: by file type, as a map of folders, or the largest files.",
            App::disk_bottom,
            App::disk_body,
        );
    }

    fn disk_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        ui.horizontal(|ui| {
            let l = ui.label(RichText::new("Folder or drive:").color(TEXT));
            ui.add(egui::TextEdit::singleline(&mut self.disk_root).desired_width(280.0))
                .labelled_by(l.id);
            if button(ui, "Analyze", ACCENT, !busy).clicked() {
                let (root, stop, seen) = (
                    PathBuf::from(&self.disk_root),
                    self.stop.clone(),
                    self.seen.clone(),
                );
                self.tree_dir = None;
                self.task(
                    ui.ctx(),
                    Some("Analyzing"),
                    move || disk::analyze(&root, &stop, &seen),
                    |a, r| a.analysis = Some(Arc::new(r)),
                );
            }
            if busy && small_button(ui, "Stop", true).clicked() {
                self.stop.store(true, Ordering::Relaxed);
            }
        });
    }

    fn disk_body(&mut self, ui: &mut egui::Ui) {
        let Some(an) = self.analysis.clone() else {
            card(ui, |ui| {
                ui.label(muted(
                    "Choose a folder or drive (for example C:\\) and press Analyze.",
                ));
            });
            return;
        };
        ui.horizontal(|ui| {
            for (i, t) in ["By type", "Folder map", "Largest files"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.disk_tab, i, *t);
            }
        });
        let colors = [
            ACCENT,
            AMBER,
            Color32::from_rgb(0xB1, 0x6C, 0xEA),
            SUCCESS,
            Color32::from_rgb(0x4D, 0xC9, 0xC9),
            DANGER,
            MUTED,
        ];
        match self.disk_tab {
            0 => {
                let total: u64 = an.cats.iter().map(|c| c.0).sum::<u64>().max(1);
                list(ui, |ui| {
                    card(ui, |ui| {
                        for (i, (b, n)) in an.cats.iter().enumerate() {
                            let name = disk::CATEGORIES.get(i).map_or("Other", |c| c.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    vec2(90.0, 20.0),
                                    egui::Label::new(RichText::new(name).color(TEXT)),
                                );
                                let w = (ui.available_width() - 180.0).max(60.0);
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(w, 10.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, 5, RAISED);
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        r.min,
                                        vec2(w * *b as f32 / total as f32, 10.0),
                                    ),
                                    5,
                                    colors[i],
                                );
                                ui.label(RichText::new(size(*b)).color(TEXT));
                                ui.label(muted(format!("{n} files")));
                            });
                        }
                    });
                });
            }
            1 => {
                let dir = self.tree_dir.clone().unwrap_or_else(|| an.root.clone());
                ui.horizontal(|ui| {
                    if small_button(ui, "Up", dir != an.root).clicked() {
                        self.tree_dir = dir.parent().map(PathBuf::from);
                    }
                    ui.label(RichText::new(sys::redact(&dir.display().to_string())).color(TEXT));
                    ui.label(muted(size(an.sizes.get(&dir).copied().unwrap_or(0))));
                });
                let kids = an.children(&dir);
                let (rect, _) = ui.allocate_exact_size(
                    ui.available_size().max(vec2(100.0, 100.0)),
                    egui::Sense::hover(),
                );
                let boxes = disk::treemap(
                    &kids.iter().map(|k| k.1).collect::<Vec<_>>(),
                    rect.width(),
                    rect.height(),
                );
                for (i, ((p, b), (x, y, w, h))) in kids.iter().zip(boxes).enumerate() {
                    let r =
                        egui::Rect::from_min_size(rect.min + vec2(x, y), vec2(w, h)).shrink(1.0);
                    let folder = an.is_folder(p);
                    let resp = ui.interact(r, ui.scope_id().with(("tm", i)), egui::Sense::click());
                    let base = colors[i % (colors.len() - 1)];
                    let fill = if resp.hovered() {
                        base
                    } else {
                        base.gamma_multiply(0.75)
                    };
                    ui.painter().rect_filled(r, 3, fill);
                    let name = p
                        .file_name()
                        .map_or("…".into(), |n| n.to_string_lossy().into_owned());
                    if w > 60.0 && h > 28.0 {
                        ui.painter().with_clip_rect(r).text(
                            r.min + vec2(6.0, 4.0),
                            egui::Align2::LEFT_TOP,
                            format!("{name}\n{}", size(*b)),
                            egui::FontId::proportional(12.0),
                            Color32::BLACK,
                        );
                    }
                    let resp = resp.on_hover_text(format!(
                        "{}\n{}{}",
                        sys::redact(&p.display().to_string()),
                        size(*b),
                        if folder { "\nClick to open" } else { "" }
                    ));
                    if resp.clicked() && folder {
                        self.tree_dir = Some(p.clone());
                    }
                }
            }
            _ => list(ui, |ui| {
                for (i, (p, b)) in an.largest.iter().enumerate() {
                    row(
                        ui,
                        i,
                        |ui| {
                            if ui
                                .link(
                                    RichText::new(sys::redact(&p.display().to_string()))
                                        .color(TEXT),
                                )
                                .on_hover_text("Show in folder")
                                .clicked()
                            {
                                let _ = sys::hidden("explorer.exe")
                                    .arg(format!("/select,{}", p.display()))
                                    .spawn();
                            }
                        },
                        |ui| {
                            ui.label(RichText::new(size(*b)).color(DATA));
                        },
                    );
                }
            }),
        }
    }

    fn dupes_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Duplicate Finder", "Files with exactly the same content (1 MB and larger), checked byte by byte. Removed copies go to the Recycle Bin, and one copy is always kept.", App::dupes_bottom, App::dupes_body);
    }

    fn dupes_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        let picked: usize = self
            .dupes
            .iter()
            .flatten()
            .flatten()
            .filter(|f| f.2)
            .count();
        let safe = self.dupes.iter().flatten().all(|g| g.iter().any(|f| !f.2));
        ui.horizontal(|ui| {
            let l = ui.label(RichText::new("Folder:").color(TEXT));
            ui.add(egui::TextEdit::singleline(&mut self.dupe_root).desired_width(240.0))
                .labelled_by(l.id);
            if button(
                ui,
                "Find duplicates",
                if self.dupes.is_some() { RAISED } else { ACCENT },
                !busy,
            )
            .clicked()
            {
                let (root, stop, seen) = (
                    PathBuf::from(&self.dupe_root),
                    self.stop.clone(),
                    self.seen.clone(),
                );
                self.task(
                    ui.ctx(),
                    Some("Comparing files"),
                    move || disk::duplicates(&root, &stop, &seen),
                    |a, g| {
                        a.dupes = Some(
                            g.into_iter()
                                .map(|v| v.into_iter().map(|(p, s)| (p, s, false)).collect())
                                .collect(),
                        );
                    },
                );
            }
            if busy && small_button(ui, "Stop", true).clicked() {
                self.stop.store(true, Ordering::Relaxed);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.dupes.as_ref().is_some_and(|d| !d.is_empty())
                    && button(
                        ui,
                        "Move to Recycle Bin",
                        ACCENT,
                        !busy && picked > 0 && safe,
                    )
                    .clicked()
                {
                    self.confirm = Some(Confirm::DeleteDupes);
                }
            });
        });
    }

    fn dupes_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let Some(groups) = &mut self.dupes else {
            card(ui, |ui| {
                ui.label(muted(
                    "Choose a folder (your user folder is filled in) and press Find duplicates.",
                ));
            });
            return;
        };
        if groups.is_empty() {
            card(ui, |ui| {
                ui.label(title("No duplicates found", 17.0).color(SUCCESS));
            });
            return;
        }
        let wasted: u64 = groups.iter().map(|g| g[0].1 * (g.len() as u64 - 1)).sum();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} groups · {} could be freed · select:",
                    groups.len(),
                    size(wasted)
                ))
                .color(TEXT),
            );
            let modified = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            for (label, rule) in [
                ("Keep newest", 0),
                ("Keep oldest", 1),
                ("Keep shortest path", 2),
            ] {
                if small_button(ui, label, !busy).clicked() {
                    for g in groups.iter_mut() {
                        let keep = match rule {
                            0 => (0..g.len()).max_by_key(|&i| modified(&g[i].0)),
                            1 => (0..g.len()).min_by_key(|&i| modified(&g[i].0)),
                            _ => (0..g.len()).min_by_key(|&i| g[i].0.as_os_str().len()),
                        };
                        for (i, f) in g.iter_mut().enumerate() {
                            f.2 = Some(i) != keep;
                        }
                    }
                }
            }
            if small_button(ui, "None", !busy).clicked() {
                groups.iter_mut().flatten().for_each(|f| f.2 = false);
            }
        });
        list(ui, |ui| {
            for g in groups.iter_mut() {
                card(ui, |ui| {
                    ui.label(title(
                        &format!("{} copies · {} each", g.len(), size(g[0].1)),
                        14.0,
                    ));
                    for f in g.iter_mut() {
                        ui.checkbox(
                            &mut f.2,
                            RichText::new(sys::redact(&f.0.display().to_string())).color(TEXT),
                        );
                    }
                    if g.iter().all(|f| f.2) {
                        ui.label(
                            RichText::new("Keep at least one copy: untick one of these.")
                                .color(DANGER),
                        );
                    }
                });
                ui.add_space(6.0);
            }
        });
    }

    fn restore_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "System Restore", "Restore points let Windows roll back system changes. Viewing and changing them asks for administrator permission.", App::restore_bottom, App::restore_body);
    }

    fn restore_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let busy = self.busy();
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Show restore points", RAISED, !busy).clicked() {
                self.task(ui.ctx(), Some("Reading restore points"), tools::restore_points, |a, r| match r {
                    Ok(v) => a.points = Some(v),
                    Err(e) => a.note(false, e),
                });
            }
            if button(ui, "Create restore point", ACCENT, !busy).clicked() {
                self.task(ui.ctx(), Some("Creating a restore point"), tools::create_point, |a, r| match r {
                    Ok((v, new)) => {
                        a.points = Some(v);
                        if new {
                            a.note(true, "Restore point created.");
                        } else {
                            a.note(false, "Windows didn't make a new one: it allows one every 24 hours, or System Protection is off for this drive.");
                        }
                    }
                    Err(e) => a.note(false, e),
                });
            }
            if button(ui, "Open System Restore", RAISED, true).clicked() {
                tools::open_system_restore();
            }
        });
    }

    fn restore_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let mut del = None;
        match &self.points {
            None => card(ui, |ui| {
                ui.label(muted("Press Show restore points to list them."));
            }),
            Some(p) if p.is_empty() => card(ui, |ui| {
                ui.label(muted("No restore points yet."));
            }),
            Some(points) => list(ui, |ui| {
                for (i, p) in points.iter().enumerate() {
                    row(
                        ui,
                        i,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&p.desc).color(TEXT));
                                ui.label(RichText::new(&p.time).size(12.0).color(MUTED));
                            });
                        },
                        |ui| {
                            if small_button(ui, "Delete", !busy).clicked() {
                                del = Some(p.seq);
                            }
                        },
                    );
                }
            }),
        }
        if let Some(s) = del {
            self.confirm = Some(Confirm::DeletePoint(s));
        }
    }

    fn wiper(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Drive Wiper", "Makes already-deleted files much harder or impossible to recover. Your current files are not touched.", App::wiper_bottom, App::wiper_body);
    }

    fn wiper_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        ui.label(muted("Wiping a whole drive is not offered: it would erase everything on it, including Windows. Overwriting a hard drive can take hours."));
    }

    fn wiper_body(&mut self, ui: &mut egui::Ui) {
        if !privacy_page::expert_gate(self, ui, "Drive Wiper") {
            return;
        }
        let Some(drives) = self.drives.clone() else {
            if !self.busy() {
                self.task(ui.ctx(), Some("Reading drives"), tools::drives, |a, v| {
                    a.drives = Some(v)
                });
            }
            return;
        };
        let busy = self.busy();
        let mut pick = None;
        list(ui, |ui| {
            for (i, d) in drives.iter().enumerate() {
                row(
                    ui,
                    i,
                    |ui| {
                        ui.vertical(|ui| {
                        ui.label(title(&format!("Drive {}:", d.letter), 15.0));
                        let media = match d.media.as_str() {
                            "HDD" => "Hard drive: free space will be overwritten",
                            "SSD" => "Solid-state drive: the drive is asked to erase freed blocks (TRIM)",
                            _ => "Windows can't tell the drive type: choose the method that matches it",
                        };
                        ui.label(RichText::new(format!("{} free of {}  ·  {media}", size(d.free), size(d.size))).size(12.0).color(MUTED));
                    });
                    },
                    |ui| match d.media.as_str() {
                        "HDD" => {
                            if small_button(ui, "Wipe free space", !busy).clicked() {
                                pick = Some((i, true));
                            }
                        }
                        "SSD" => {
                            if small_button(ui, "Erase freed blocks", !busy).clicked() {
                                pick = Some((i, false));
                            }
                        }
                        _ => {
                            if small_button(ui, "It's an SSD", !busy).clicked() {
                                pick = Some((i, false));
                            }
                            if small_button(ui, "It's a hard drive", !busy).clicked() {
                                pick = Some((i, true));
                            }
                        }
                    },
                );
            }
        });
        if let Some((i, hdd)) = pick {
            self.confirm = Some(Confirm::Wipe(i, hdd));
        }
    }

    // ---------- Settings ----------

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        self.page(
            ui,
            "Settings",
            "Automatic cleaning, privacy and updates. Changes take effect when you press Save.",
            App::settings_bottom,
            App::settings_body,
        );
    }

    fn settings_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        let t = &self.draft.time;
        let valid_time = t.len() == 5
            && t.as_bytes()[2] == b':'
            && t[..2].parse::<u8>().is_ok_and(|h| h < 24)
            && t[3..].parse::<u8>().is_ok_and(|m| m < 60);
        self.draft.exclusions = self
            .exclusions_text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        ui.horizontal(|ui| {
            if !valid_time {
                ui.label(
                    RichText::new("Enter the time as HH:MM, for example 20:00.").color(DANGER),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(
                    ui,
                    "Save",
                    ACCENT,
                    !self.busy() && valid_time && self.draft != self.st,
                )
                .clicked()
                {
                    let d = self.draft.clone();
                    // Only the user's choices change; counters the background helper keeps are preserved.
                    let s = settings::update(|s| {
                        s.smart = d.smart;
                        s.smart_auto = d.smart_auto;
                        s.threshold_mb = d.threshold_mb;
                        s.schedule = d.schedule.clone();
                        s.time = d.time.clone();
                        s.weekday = d.weekday.clone();
                        s.browser_close = d.browser_close;
                        s.browser_cookies = d.browser_cookies;
                        s.exclusions = d.exclusions.clone();
                        s.update_check = d.update_check;
                        s.expert = d.expert;
                        s.secure_delete = d.secure_delete;
                        s.shred_menu = d.shred_menu;
                        s.custom_paths = d.custom_paths.clone();
                    });
                    self.st = s.clone();
                    self.draft = s.clone();
                    self.reload_targets();
                    self.task(
                        ui.ctx(),
                        Some("Saving"),
                        move || auto::apply(&s),
                        |a, r| match r {
                            Ok(()) if auto::runs_from_temporary_place() => a.note(false, "Saved. Scour is running from your Downloads or Temp folder: if you move or delete it, automatic cleaning stops. Install Scour, or keep it in a permanent folder."),
                        Ok(()) => a.note(true, "Settings saved."),
                            Err(e) => a.note(false, e),
                        },
                    );
                }
            });
        });
    }

    fn settings_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let d = &mut self.draft;
            card(ui, |ui| {
                ui.label(title("Smart Cleaning", 15.0));
                ui.label(muted("Watches for junk in the background while you're signed in."));
                ui.checkbox(&mut d.smart, "Watch for junk files");
                ui.add_enabled_ui(d.smart, |ui| {
                    ui.horizontal(|ui| {
                        let l = ui.label(RichText::new("Act when junk is over").color(TEXT));
                        ui.add(egui::DragValue::new(&mut d.threshold_mb).range(100..=10_000).speed(10).suffix(" MB")).labelled_by(l.id);
                    });
                    ui.radio_value(&mut d.smart_auto, false, "Ask me first");
                    ui.radio_value(&mut d.smart_auto, true, "Clean automatically");
                    ui.label(muted("Automatic and scheduled cleaning only ever remove the items ticked by default in Custom Clean, and each one is listed under Recent cleans."));
                });
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(title("Recent cleans", 15.0));
                // Read the log once, not on every frame.
                let r = self.recent.get_or_insert_with(|| clean::recent(8)).clone();
                if r.is_empty() {
                    ui.label(muted("Nothing cleaned yet."));
                }
                for l in r {
                    ui.label(RichText::new(l).family(mono()).size(11.5).color(MUTED));
                }
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(title("Scheduled Cleaning", 15.0));
                ui.label(muted("Cleans the items that are ticked by default in Custom Clean."));
                ui.horizontal_wrapped(|ui| {
                    for (v, l) in [("off", "Off"), ("daily", "Daily"), ("weekly", "Weekly"), ("logon", "When I sign in")] {
                        ui.radio_value(&mut d.schedule, v.to_string(), l);
                    }
                });
                if d.schedule == "daily" || d.schedule == "weekly" {
                    ui.horizontal(|ui| {
                        if d.schedule == "weekly" {
                            egui::ComboBox::from_id_salt("day").selected_text(&d.weekday).show_ui(ui, |ui| {
                                for day in ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"] {
                                    ui.selectable_value(&mut d.weekday, day.to_string(), day);
                                }
                            });
                        }
                        ui.label(RichText::new("at").color(TEXT));
                        ui.add(egui::TextEdit::singleline(&mut d.time).desired_width(60.0).hint_text("20:00"))
                            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Clean at time (HH:MM)"));
                        ui.label(muted("(24-hour time)"));
                    });
                }
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(title("Browser Privacy", 15.0));
                ui.checkbox(&mut d.browser_close, "Clean history and cache when a browser closes (Chrome, Edge, Brave, Vivaldi; cache only for Firefox)");
                ui.add_enabled_ui(d.browser_close, |ui| {
                    ui.checkbox(&mut d.browser_cookies, "Also delete cookies (signs you out of websites)");
                });
                ui.label(muted("If browser sync is on, synced history may come back from your account."));
            });
            ui.add_space(8.0);
            let paused = self.st.paused_until > sys::now();
            card(ui, |ui| {
                ui.label(title("Background helper", 15.0));
                let state = if !(self.st.smart || self.st.browser_close) {
                    "Off (turn on Smart Cleaning or Browser Privacy to use it).".to_string()
                } else if paused {
                    "Paused.".into()
                } else if self.st.bg_status.is_empty() {
                    "On. Nothing done yet.".into()
                } else {
                    format!("On. Last: {} ({}).", self.st.bg_status, sys::ago(self.st.bg_status_at).to_lowercase())
                };
                ui.label(RichText::new(state).color(TEXT));
                ui.horizontal(|ui| {
                    if paused {
                        if small_button(ui, "Resume", !busy).clicked() {
                            self.st = settings::update(|s| s.paused_until = 0);
                        }
                    } else if small_button(ui, "Pause for 24 hours", !busy && (self.st.smart || self.st.browser_close)).clicked() {
                        self.st = settings::update(|s| s.paused_until = sys::now() + 86_400);
                    }
                });
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                let l = ui.label(title("Exclusions", 15.0));
                ui.label(muted("One per line. Any file whose path contains this text is never cleaned, for example a folder name."));
                ui.add(egui::TextEdit::multiline(&mut self.exclusions_text).desired_rows(3).desired_width(f32::INFINITY)).labelled_by(l.id);
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                let l = ui.label(title("Custom folders to clean", 15.0));
                ui.label(muted("One folder per line. Everything inside is deleted when you clean \"Your custom folders\" in Custom Clean. Drives, Windows, Program Files and your main user folders are refused."));
                ui.add(egui::TextEdit::multiline(&mut self.custom_text).desired_rows(2).desired_width(f32::INFINITY)).labelled_by(l.id);
                let bad: Vec<&str> = self.custom_text.lines().map(str::trim).filter(|l| !l.is_empty() && !clean::safe_custom(std::path::Path::new(l))).collect();
                if !bad.is_empty() {
                    ui.label(RichText::new(format!("Ignored (too broad or not a full path): {}", bad.join(", "))).color(AMBER));
                }
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(title("Expert mode and privacy", 15.0));
                ui.checkbox(&mut self.draft.expert, "Expert mode: unlock saved passwords, folder view history, Deep Scan, decoy files, and the Drive Wiper, Registry and Drivers pages");
                ui.checkbox(&mut self.draft.secure_delete, "Overwrite deleted entries inside browser databases (slower, more private)");
                ui.add_enabled(sys::portable_dir().is_none(), egui::Checkbox::new(&mut self.draft.shred_menu, "Add \"Shred with Scour\" to Explorer's right-click menu"));
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(title("Community cleaning rules", 15.0));
                ui.label(muted("Winapp2.ini is a free list of cleaning rules for thousands of apps, kept up to date by CCleaner and BleachBit users. Scour downloads it only when you press the button, and shows the apps found on this PC under Community in Custom Clean (never ticked for you)."));
                ui.horizontal_wrapped(|ui| {
                    let have = winapp2::downloaded();
                    if small_button(ui, if have.is_some() { "Update community rules" } else { "Download community rules" }, !busy).clicked() {
                        self.task(ui.ctx(), Some("Downloading community rules"), winapp2::download, |a, r| match r {
                            Ok(n) => {
                                a.reload_targets();
                                a.note(true, format!("Community rules ready: {n} apps on this PC."));
                            }
                            Err(e) => a.note(false, e),
                        });
                    }
                    if small_button(ui, "Open my rules folder", true).on_hover_text("Put your own rule files here: .toml (same format as Scour's built-in cleaners) or .xml (CleanerML)").clicked() {
                        let d = sys::data_dir().join("cleaners");
                        let _ = std::fs::create_dir_all(&d);
                        let _ = sys::hidden("explorer.exe").arg(d).spawn();
                    }
                    if let Some(b) = have {
                        ui.label(muted(format!("Downloaded ({}).", size(b))));
                    }
                });
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(title("Updates and privacy", 15.0));
                ui.checkbox(&mut self.draft.update_check, "Check GitHub for a new version once a day");
                ui.label(muted("This is Scour's only connection of its own. GitHub sees your IP address, like visiting any website. Scour never collects or sends anything else."));
                ui.horizontal_wrapped(|ui| {
                    if small_button(ui, "Clean history", true).clicked() {
                        let _ = sys::hidden("notepad.exe").arg(sys::logs_dir().join("scour.log")).spawn();
                    }
                    if small_button(ui, "Open logs folder", true).clicked() {
                        let _ = sys::hidden("explorer.exe").arg(sys::logs_dir()).spawn();
                    }
                    ui.label(muted(format!("Scour {VERSION}")));
                });
            });
        });
    }

    fn open(&mut self, p: Page) {
        self.page = p;
        self.notice = None;
    }

    // ---------- Dialogs ----------

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut text) = self.report.clone() {
            let mut close = false;
            egui::Modal::new(egui::Id::unique("scour-report")).frame(modal_frame()).show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(title("Report a problem", 17.0));
                ui.label(muted("This is everything that would be shared. Edit it freely; your user name is already hidden. Nothing is sent unless you submit it on GitHub."));
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY).desired_rows(12))
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, "Report text"));
                });
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // The full report goes into a file (a link can't carry a long crash report);
                    // the user attaches it to the GitHub issue themselves.
                    if !sys::REPO.is_empty() && button(ui, "Save and open GitHub", ACCENT, true).clicked() {
                        let f = sys::logs_dir().join(format!("scour-report-{}.txt", sys::now()));
                        if std::fs::write(&f, &text).is_ok() {
                            let _ = sys::hidden("explorer.exe").arg(sys::logs_dir()).spawn();
                            let note = format!("Please attach the file {} from the folder that just opened.", f.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()));
                            sys::open_url(&format!("https://github.com/{}/issues/new?template=bug.yml&diagnostics={}", sys::REPO, sys::url_encode(&note)));
                            close = true;
                        }
                    }
                    if button(ui, "Copy", RAISED, true).clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                    if button(ui, "Cancel", RAISED, true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                });
            });
            self.report = if close { None } else { Some(text) };
        }
        self.confirm_dialog(ctx);
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let (head, body, action, danger): (String, String, &str, bool) = match c {
            Confirm::Clean(picked) => {
                let mut t = Stats::default();
                picked.iter().filter_map(|&i| self.results.get(i).cloned().flatten()).for_each(|s| t.add(&s));
                let bin = picked.iter().any(|&i| self.targets.get(i).is_some_and(|t| t.recycle_bin));
                (
                    format!("Delete {} items ({})?", t.files, size(t.bytes)),
                    format!("Files are removed exactly as Analyze listed them, permanently: they don't go to the Recycle Bin. Files that changed since Analyze, files in use and your exclusions are skipped. Browser data and privacy trails are cleaned as a whole category{}.", if bin { ", and the Recycle Bin is emptied" } else { "" }),
                    "Delete",
                    true,
                )
            }
            Confirm::Fix => ("Fix registry issues?".into(), "A backup of every changed key is saved first, and you can undo the fix afterwards.".into(), "Fix issues", false),
            Confirm::Uninstall(app) => {
                let name = app.name.clone();
                (format!("Uninstall {name}?"), "The program's own uninstaller will open. Follow its steps; Windows may ask for permission.".into(), "Uninstall", true)
            }
            Confirm::Leftover(p) => ("Remove leftover folder?".into(), format!("The program is gone but left this folder behind:\n{}\nIt will be moved to the Recycle Bin.", sys::redact(&p.display().to_string())), "Move to Recycle Bin", false),
            Confirm::DeleteDupes => ("Move duplicates to the Recycle Bin?".into(), "The ticked copies go to the Recycle Bin, so you can restore them. At least one copy of every file is kept.".into(), "Move", false),
            Confirm::DeletePoint(_) => ("Delete this restore point?".into(), "You won't be able to roll Windows back to it. This can't be undone.".into(), "Delete", true),
            Confirm::Wipe(i, hdd) => {
                let l = self.drives.as_ref().and_then(|v| v.get(*i)).map_or(String::new(), |d| d.letter.clone());
                let how = if *hdd { "Free space will be overwritten. Keep the PC on until it finishes; it can take hours." } else { "The drive will be asked to erase all freed blocks (TRIM, which tells an SSD to erase space it no longer uses). It takes a minute." };
                (format!("Wipe free space on {l}:?"), format!("{how} Your current files stay."), "Wipe", true)
            }
            Confirm::Shred(p) => ("Shred permanently?".into(), format!("{}\n\nThe data is overwritten before it's deleted. This can't be undone. On SSDs, run Drive Wiper's TRIM afterwards for the best result.", sys::redact(&p.display().to_string())), "Shred", true),
            Confirm::DeleteDeep => ("Move these files to the Recycle Bin?".into(), "The ticked files go to the Recycle Bin, so you can restore them if needed.".into(), "Move", false),
            Confirm::Drivers => ("Install the selected drivers?".into(), "A restore point is created first. Windows will ask for administrator permission, and a restart may be needed.".into(), "Install", false),
            Confirm::Privacy(c) => (format!("Change {} privacy settings?", c.len()), self.privacy_confirm_text(c), "Apply", false),
            Confirm::NoPoint(_) => ("Go on without a restore point?".into(), "Windows didn't make a new restore point. Usually System Protection is off for drive C:, or one was already made in the last 24 hours. You can still undo Scour's changes from Scour, but Windows can't roll back to just before them.".into(), "Continue anyway", true),
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("scour-confirm"))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(title(&head, 17.0));
                ui.add_space(4.0);
                ui.label(muted(body));
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, action, if danger { DANGER } else { ACCENT }, true).clicked() {
                        choice = Some(true);
                    }
                    if button(ui, "Cancel", RAISED, true).clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                });
            });
        match choice {
            Some(true) => {
                if let Some(c) = self.confirm.take() {
                    self.confirmed(ctx, c);
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    fn confirmed(&mut self, ctx: &egui::Context, c: Confirm) {
        match c {
            Confirm::Clean(picked) => self.run_clean(ctx, picked, true),
            Confirm::Fix => {
                let list = self.issues.clone().unwrap_or_default();
                self.task(ctx, Some("Fixing"), move || registry::fix(&list), |a, r| match r {
                    Ok(f) => {
                        a.last_backup = Some(f.backup);
                        a.issues = None;
                        let extra = if f.skipped > 0 { format!(" {} changed since the scan or need administrator rights, so they were left alone.", f.skipped) } else { String::new() };
                        a.note(true, format!("Fixed {} issues. A backup was saved first.{extra}", f.fixed));
                    }
                    Err(e) => a.note(false, e),
                });
            }
            Confirm::Uninstall(app) => {
                self.task(ctx, Some("Waiting for the uninstaller"), move || {
                    let r = apps::uninstall(&app);
                    let rest = apps::list();
                    let left = apps::leftover(&app, &rest);
                    (app.name, r, rest, left)
                }, |a, (name, r, rest, left)| {
                    a.apps = Some(rest);
                    match r {
                        Ok(true) => a.note(true, format!("{name} was uninstalled.")),
                        Ok(false) => a.note(false, format!("{name} is still installed. The uninstaller may have been cancelled, or it's still finishing.")),
                        Err(e) => a.note(false, e),
                    }
                    if let Some(p) = left {
                        a.confirm = Some(Confirm::Leftover(p));
                    }
                });
            }
            Confirm::Leftover(p) => {
                self.task(
                    ctx,
                    Some("Moving to the Recycle Bin"),
                    move || sys::recycle(&[&p]),
                    |a, ok| {
                        if ok {
                            a.note(true, "Leftover folder moved to the Recycle Bin.");
                        } else {
                            a.note(false, "Some leftover files are in use and were kept.");
                        }
                    },
                );
            }
            Confirm::DeleteDupes => {
                let picked: Vec<PathBuf> = self
                    .dupes
                    .iter()
                    .flatten()
                    .flatten()
                    .filter(|f| f.2)
                    .map(|f| f.0.clone())
                    .collect();
                self.task(
                    ctx,
                    Some("Moving to the Recycle Bin"),
                    move || {
                        let refs: Vec<&std::path::Path> =
                            picked.iter().map(|p| p.as_path()).collect();
                        (sys::recycle(&refs), picked.len())
                    },
                    |a, (ok, n)| {
                        if let Some(g) = &mut a.dupes {
                            for grp in g.iter_mut() {
                                grp.retain(|f| !f.2 || f.0.exists());
                            }
                            g.retain(|grp| grp.len() > 1);
                        }
                        if ok {
                            a.note(true, format!("{n} files moved to the Recycle Bin."));
                        } else {
                            a.note(
                                false,
                                "Some files could not be moved (in use or cancelled).",
                            );
                        }
                    },
                );
            }
            Confirm::DeletePoint(seq) => {
                self.task(
                    ctx,
                    Some("Deleting restore point"),
                    move || tools::delete_point(seq),
                    |a, r| match r {
                        Ok(v) => {
                            a.points = Some(v);
                            a.note(true, "Restore point deleted.");
                        }
                        Err(e) => a.note(false, e),
                    },
                );
            }
            Confirm::Wipe(i, hdd) => {
                let Some(d) = self.drives.as_ref().and_then(|v| v.get(i)).cloned() else {
                    return;
                };
                self.task(
                    ctx,
                    Some("Wiping free space"),
                    move || tools::wipe_free_space(&d, hdd),
                    |a, r| match r {
                        Ok(m) => a.note(true, m),
                        Err(e) => a.note(false, e),
                    },
                );
            }
            Confirm::Shred(p) => {
                self.task(
                    ctx,
                    Some("Shredding"),
                    move || shred::shred(&p),
                    |a, (n, b, bad)| {
                        let extra = if bad > 0 {
                            format!(" {bad} could not be shredded (in use or protected).")
                        } else {
                            String::new()
                        };
                        a.note(
                            bad == 0,
                            format!("Shredded {n} files ({}).{extra}", size(b)),
                        );
                        a.shred_path.clear();
                    },
                );
            }
            Confirm::DeleteDeep => {
                let picked: Vec<PathBuf> = self
                    .deep
                    .iter()
                    .flatten()
                    .filter(|f| f.2)
                    .map(|f| f.0.clone())
                    .collect();
                self.task(
                    ctx,
                    Some("Moving to the Recycle Bin"),
                    move || {
                        let refs: Vec<&std::path::Path> =
                            picked.iter().map(|p| p.as_path()).collect();
                        (sys::recycle(&refs), picked.len())
                    },
                    |a, (ok, n)| {
                        if let Some(d) = &mut a.deep {
                            d.retain(|f| f.0.exists());
                        }
                        a.note(
                            ok,
                            if ok {
                                format!("{n} files moved to the Recycle Bin.")
                            } else {
                                "Some files could not be moved (in use or cancelled).".into()
                            },
                        );
                    },
                );
            }
            Confirm::Drivers => {
                let ids: Vec<String> = self
                    .drivers
                    .iter()
                    .flatten()
                    .filter(|d| d.on)
                    .map(|d| d.id.clone())
                    .collect();
                self.install_drivers(ctx, ids, false);
            }
            Confirm::Privacy(c) => self.privacy_apply(ctx, c, false),
            Confirm::NoPoint(Retry::Privacy(c)) => self.privacy_apply(ctx, c, true),
            Confirm::NoPoint(Retry::Drivers(ids)) => self.install_drivers(ctx, ids, true),
        }
    }

    fn install_drivers(&mut self, ctx: &egui::Context, ids: Vec<String>, force: bool) {
        let again = ids.clone();
        self.task(
            ctx,
            Some("Installing drivers"),
            move || updates::install_drivers(&ids, force),
            move |a, r| match r {
                Ok(m) => {
                    a.drivers = None;
                    a.note(true, m);
                }
                Err(e) if e == elevated::NO_POINT => {
                    a.confirm = Some(Confirm::NoPoint(Retry::Drivers(again)));
                }
                Err(e) => a.note(false, e),
            },
        );
    }

    fn open_report(&mut self) {
        let mut t = format!(
            "What happened:\n\n\nWhat you expected:\n\n\n--- Diagnostics ---\n{}\nPage: {:?}\n",
            sys::diagnostics(),
            self.page
        );
        if let Some((_, crash)) = sys::last_crash() {
            t += &format!(
                "\n--- Last crash ---\n{}\n",
                crash.chars().take(20_000).collect::<String>()
            );
        }
        self.report = Some(sys::redact(&t));
    }

    // ---------- Frame ----------

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        // Compact header: more room for the page list.
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            logo(ui, 44.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Scour")
                        .size(22.0)
                        .family(semibold())
                        .color(TEXT),
                );
                ui.label(caps(&format!("Version {VERSION}")));
            });
        });
        ui.add_space(14.0);
        let q = self.search.to_lowercase();
        let mut go = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let advanced: &NavList = if self.st.expert { ADVANCED_PAGES } else { &[] };
                for (heading, pages) in [
                    ("", MAIN_PAGES),
                    ("Tools", TOOL_PAGES),
                    ("Advanced", advanced),
                ] {
                    let shown: Vec<_> = pages
                        .iter()
                        .filter(|(_, _, l)| q.is_empty() || l.to_lowercase().contains(&q))
                        .collect();
                    if shown.is_empty() {
                        continue;
                    }
                    if !heading.is_empty() {
                        ui.add_space(8.0);
                        ui.label(caps(&format!("  {heading}")));
                    }
                    for (p, g, l) in shown {
                        if nav(ui, *g, l, self.page == *p).clicked() {
                            go = Some(*p);
                        }
                    }
                }
                ui.add_space(8.0);
                if (q.is_empty() || "settings".contains(&q))
                    && nav(ui, ic::SETTINGS, "Settings", self.page == Page::Settings).clicked()
                {
                    go = Some(Page::Settings);
                }
            });
        if let Some(p) = go {
            self.open(p);
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some((v, url)) = self.update.clone()
                && ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("Scour {v} is available")).color(ACCENT_TEXT),
                        )
                        .fill(ACCENT)
                        .corner_radius(14),
                    )
                    .on_hover_text("Opens the download page on GitHub")
                    .clicked()
            {
                sys::open_url(&url);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let gear = egui::Button::new(icon(ic::SETTINGS, 18.0, TEXT))
                    .frame(false)
                    .min_size(vec2(32.0, 32.0));
                if ui.add(gear).on_hover_text("Settings").clicked() {
                    self.open(Page::Settings);
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Report a problem").color(MUTED))
                            .frame(false),
                    )
                    .clicked()
                {
                    self.open_report();
                }
                egui::Frame::new()
                    .fill(RAISED)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(icon(ic::SEARCH, 14.0, MUTED));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.search)
                                    .hint_text("Search")
                                    .frame(egui::Frame::NONE)
                                    .desired_width(170.0),
                            );
                            r.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::SearchInput,
                                    true,
                                    "Search pages",
                                )
                            });
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                let q = self.search.to_lowercase();
                                let hit = MAIN_PAGES
                                    .iter()
                                    .chain(TOOL_PAGES)
                                    .chain(ADVANCED_PAGES)
                                    .find(|(_, _, l)| l.to_lowercase().contains(&q))
                                    .map(|p| p.0);
                                if let Some(p) = hit {
                                    self.search.clear();
                                    self.open(p);
                                }
                            }
                        });
                    });
            });
        });
        if let Some((ok, msg)) = self.notice.clone() {
            let color = if ok { SUCCESS } else { AMBER };
            egui::Frame::new()
                .fill(color.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(msg).color(TEXT)).wrap());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Dismiss").color(MUTED))
                                        .frame(false),
                                )
                                .on_hover_text("Dismiss")
                                .clicked()
                            {
                                self.notice = None;
                            }
                        });
                    });
                });
        }
        ui.add_space(6.0);
    }

    /// The whole window (also used by the layout tests).
    fn draw(&mut self, ui: &mut egui::Ui) {
        let frame_start = std::time::Instant::now();
        self.draw_inner(ui);
        // Debug builds: report frames slow enough to feel like a freeze.
        let ms = frame_start.elapsed().as_millis();
        if cfg!(debug_assertions) && ms > 100 {
            sys::log(&format!("slow frame: {ms} ms on {:?}", self.page));
        }
    }

    fn draw_inner(&mut self, ui: &mut egui::Ui) {
        self.poll();
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        background(&ctx);
        egui::Panel::left("nav")
            .exact_size(226.0)
            .resizable(false)
            .show_separator_line(false)
            // Floating rail with rounded corners, inset from the window edge.
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_premultiplied(12, 13, 18, 16))
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(20)
                    .outer_margin(egui::Margin {
                        left: 10,
                        right: 0,
                        top: 10,
                        bottom: 10,
                    })
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 10,
                        top: 14,
                        bottom: 10,
                    })
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(90),
                    }),
            )
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 18,
                right: 20,
                top: 10,
                bottom: 14,
            }))
            .show(ui, |ui| {
                self.top_bar(ui);
                match self.page {
                    Page::Dashboard => self.dashboard(ui),
                    Page::Health => self.health(ui),
                    Page::Custom => self.custom(ui),
                    Page::Software => self.software(ui),
                    Page::Uninstaller => self.uninstaller(ui),
                    Page::Startup => self.startup_page(ui),
                    Page::Plugins => self.plugins_page(ui),
                    Page::Disk => self.disk_page(ui),
                    Page::Duplicates => self.dupes_page(ui),
                    Page::Restore => self.restore_page(ui),
                    Page::Wiper => self.wiper(ui),
                    Page::Privacy => self.privacy_page(ui),
                    Page::WinPrivacy => self.windows_privacy(ui),
                    Page::DeepScan => self.deep_page(ui),
                    Page::Registry => self.registry(ui),
                    Page::Drivers => self.drivers_page(ui),
                    Page::Settings => self.settings_page(ui),
                }
            });
        self.dialogs(&ctx);
    }
}

fn modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(18)
        .inner_margin(20)
        .shadow(egui::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: Color32::from_black_alpha(140),
        })
}

/// A scrolling list that fills the space it's given.
fn list(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, add);
}

/// A list row: content on the left, controls on the right, zebra striping.
fn row(
    ui: &mut egui::Ui,
    i: usize,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    let fill = if i.is_multiple_of(2) {
        CARD
    } else {
        Color32::from_rgba_premultiplied(10, 11, 14, 12)
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                left(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), right);
            });
        });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--elevated") => {
            sys::install_crash_handler("admin task");
            elevated::main(&args[2..]);
            return Ok(());
        }
        Some("--clean") => {
            sys::install_crash_handler("scheduled clean");
            auto::clean_now();
            return Ok(());
        }
        Some("--remove-automation") => {
            // Used by the uninstaller: removes Scour's sign-in entries and scheduled task.
            let _ = auto::apply(&settings::Settings::default());
            // The background helper sees this within 20 seconds and exits; wait for it so the
            // uninstaller can delete Scour.exe.
            settings::update(|s| {
                s.smart = false;
                s.browser_close = false;
            });
            for _ in 0..30 {
                if sys::try_lock(&sys::data_dir().join("background.lock"), true).is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            return Ok(());
        }
        Some("--background") => {
            auto::background();
            return Ok(());
        }
        _ => {}
    }
    if cli::main(&args[1..]) {
        return Ok(());
    }
    sys::install_crash_handler("app");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([960.0, 620.0])
        .with_min_inner_size([800.0, 540.0])
        .with_title(format!("Scour {VERSION}"));
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/scour.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Scour",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    /// Every page's main button must be fully on screen at the smallest window size,
    /// at 100%, 125%, 150% and 175% display scaling.
    #[test]
    fn main_buttons_visible_at_all_scalings() {
        let checks: &[(Page, &str)] = &[
            (Page::Dashboard, "Run Smart Scan"),
            (Page::Health, "Scan PC"),
            (Page::Custom, "Run Cleaner"),
            (Page::Software, "Scan apps"),
            (Page::Registry, "Scan for issues"),
            (Page::Drivers, "Scan drivers"),
            (Page::Disk, "Analyze"),
            (Page::Duplicates, "Find duplicates"),
            (Page::Restore, "Create restore point"),
            (Page::Settings, "Save"),
            (Page::Privacy, "Show sites with cookies"),
            (Page::WinPrivacy, "Use recommended"),
            (Page::DeepScan, "Open Settings"),
        ];
        for scale in [1.0, 1.25, 1.5, 1.75] {
            for (page, label) in checks {
                let mut app: Option<App> = None;
                let size = vec2(800.0, 540.0);
                let mut h = egui_kittest::Harness::builder()
                    .with_size(size)
                    .with_pixels_per_point(scale)
                    .build_ui(|ui| {
                        let a = app.get_or_insert_with(|| App::new(ui.ctx()));
                        a.page = *page;
                        a.draw(ui);
                    });
                h.run_steps(3);
                let node = h.get_by_label(label);
                let r = node.rect();
                assert!(
                    r.min.x >= 0.0
                        && r.min.y >= 0.0
                        && r.max.x <= size.x + 0.5
                        && r.max.y <= size.y + 0.5,
                    "{label:?} on {page:?} is cut off at {scale}x: {r:?}"
                );
            }
        }
    }
}
