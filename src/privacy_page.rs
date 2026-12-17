//! Privacy Tools (cookie manager, shredder, decoy files) and Deep Scan pages.

use crate::ui::*;
use crate::{App, Confirm, db, settings, shred, sys};
use eframe::egui::{self, Align, Layout, RichText};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Pages that are locked until Expert mode is on show this instead of their tools.
pub fn expert_gate(app: &mut App, ui: &mut egui::Ui, what: &str) -> bool {
    if app.st.expert {
        return true;
    }
    card(ui, |ui| {
        ui.label(title("Expert mode tool", 17.0));
        ui.label(muted(format!("{what} can remove things you might want to keep, so it's locked by default. Turn on Expert mode in Settings to use it.")));
        ui.add_space(6.0);
        if ui
            .horizontal(|ui| button(ui, "Open Settings", ACCENT, true))
            .inner
            .clicked()
        {
            app.open(crate::Page::Settings);
        }
    });
    false
}

impl App {
    pub(crate) fn privacy_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Privacy Tools", "Keep the sites you trust signed in, shred files beyond recovery, and blur your activity with decoy files.", App::privacy_bottom, App::privacy_body);
    }

    fn privacy_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
    }

    fn privacy_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| {
                ui.label(title("Cookie Manager", 16.0));
                ui.label(muted("Sites you keep stay signed in when Scour cleans cookies (Custom Clean > Cookies, or when a browser closes). Browsers must be closed to read their cookies."));
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(RichText::new("Keep site:").color(TEXT));
                    ui.add(egui::TextEdit::singleline(&mut self.new_keep).hint_text("example.com").desired_width(200.0)).labelled_by(l.id);
                    if small_button(ui, "Add", !self.new_keep.trim().is_empty()).clicked() {
                        let site = self.new_keep.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase();
                        self.st = settings::update(|s| {
                            if !s.cookie_keep.contains(&site) {
                                s.cookie_keep.push(site);
                            }
                        });
                        self.new_keep.clear();
                    }
                    if small_button(ui, "Show sites with cookies", !busy).clicked() {
                        self.task(ui.ctx(), Some("Reading cookies"), db::cookie_sites, |a, v| a.cookie_sites = Some(v));
                    }
                });
                let keep = self.st.cookie_keep.clone();
                if !keep.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(muted("Kept:"));
                        for k in &keep {
                            if ui.add(egui::Button::new(RichText::new(format!("{k}  ×")).color(TEXT)).fill(RAISED).corner_radius(12)).on_hover_text("Stop keeping this site").clicked() {
                                self.st = settings::update(|s| s.cookie_keep.retain(|x| x != k));
                            }
                        }
                    });
                }
                if let Some(sites) = self.cookie_sites.clone() {
                    if sites.is_empty() {
                        ui.label(muted("No cookies found, or every browser is still open."));
                    }
                    egui::ScrollArea::vertical().id_salt("cookies").max_height(220.0).show(ui, |ui| {
                        for (site, n) in sites {
                            let mut on = db::kept(&site, &self.st.cookie_keep);
                            ui.horizontal(|ui| {
                                if ui.checkbox(&mut on, RichText::new(&site).color(TEXT)).changed() {
                                    self.st = settings::update(|s| {
                                        if on {
                                            s.cookie_keep.push(site.clone());
                                        } else {
                                            s.cookie_keep.retain(|x| *x != site);
                                        }
                                    });
                                }
                                ui.label(muted(format!("{n} cookies")));
                            });
                        }
                    });
                }
            });
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(title("Shred files", 16.0));
                ui.label(muted("Overwrites a file or folder with random data, then deletes it, so recovery tools can't bring it back. You can also turn on \"Shred with Scour\" in Explorer's right-click menu in Settings."));
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(RichText::new("File or folder:").color(TEXT));
                    ui.add(egui::TextEdit::singleline(&mut self.shred_path).desired_width(300.0)).labelled_by(l.id);
                    let p = PathBuf::from(self.shred_path.trim().trim_matches('"'));
                    let ok = p.exists() && crate::clean::safe_custom(&p);
                    if button(ui, "Shred", crate::ui::DANGER, !busy && ok).on_disabled_hover_text("Enter an existing file or folder (not a drive or system folder)").clicked() {
                        self.confirm = Some(Confirm::Shred(p));
                    }
                });
            });
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(title("Decoy files", 16.0));
                ui.label(muted("Creates ordinary-looking text notes filled with random words, so real files are harder to pick out. Expert mode."));
                ui.add_enabled_ui(self.st.expert, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let l = ui.label(RichText::new("Folder:").color(TEXT));
                        ui.add(egui::TextEdit::singleline(&mut self.chaff_dir).desired_width(240.0)).labelled_by(l.id);
                        let c = ui.label(RichText::new("How many:").color(TEXT));
                        ui.add(egui::DragValue::new(&mut self.chaff_count).range(1..=500)).labelled_by(c.id);
                        if small_button(ui, "Create", !busy).clicked() {
                            let (dir, n) = (PathBuf::from(&self.chaff_dir), self.chaff_count);
                            self.task(ui.ctx(), Some("Creating decoy files"), move || shred::chaff(&dir, n), |a, r| match r {
                                Ok(n) => a.note(true, format!("Created {n} decoy files.")),
                                Err(e) => a.note(false, format!("Couldn't create the files: {e}")),
                            });
                        }
                    });
                });
            });
        });
    }

    pub(crate) fn deep_page(&mut self, ui: &mut egui::Ui) {
        self.page(ui, "Deep Scan", "Searches a whole folder or drive for scattered leftovers: Thumbs.db, .DS_Store, backup (.bak) and temporary files, Office lock files (~$). Windows' own folder is skipped.", App::deep_bottom, App::deep_body);
    }

    fn deep_bottom(&mut self, ui: &mut egui::Ui) {
        self.busy_line(ui);
        if !self.st.expert {
            return;
        }
        let busy = self.busy();
        let picked = self.deep.iter().flatten().filter(|f| f.2).count();
        ui.horizontal_wrapped(|ui| {
            let l = ui.label(RichText::new("Search:").color(TEXT));
            ui.add(egui::TextEdit::singleline(&mut self.deep_root).desired_width(240.0))
                .labelled_by(l.id);
            if button(
                ui,
                "Scan",
                if self.deep.is_some() { RAISED } else { ACCENT },
                !busy,
            )
            .clicked()
            {
                let (root, stop, seen) = (
                    PathBuf::from(&self.deep_root),
                    self.stop.clone(),
                    self.seen.clone(),
                );
                self.task(
                    ui.ctx(),
                    Some("Searching"),
                    move || shred::deep_scan(&root, &stop, &seen),
                    |a, v| {
                        // Nothing starts ticked: a .bak or .old file may be someone's only backup.
                        a.deep = Some(v.into_iter().map(|(p, b)| (p, b, false)).collect());
                    },
                );
            }
            if busy && small_button(ui, "Stop", true).clicked() {
                self.stop.store(true, Ordering::Relaxed);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.deep.as_ref().is_some_and(|d| !d.is_empty())
                    && button(ui, "Move to Recycle Bin", ACCENT, !busy && picked > 0).clicked()
                {
                    self.confirm = Some(Confirm::DeleteDeep);
                }
            });
        });
    }

    fn deep_body(&mut self, ui: &mut egui::Ui) {
        if !expert_gate(self, ui, "Deep Scan") {
            return;
        }
        let Some(found) = &mut self.deep else {
            card(ui, |ui| {
                ui.label(muted("Choose a folder or a drive such as D:\\ and press Scan. Nothing is removed until you choose to."));
            });
            return;
        };
        if found.is_empty() {
            card(ui, |ui| {
                ui.label(title("Nothing found", 17.0).color(SUCCESS));
            });
            return;
        }
        let total: u64 = found.iter().filter(|f| f.2).map(|f| f.1).sum();
        ui.label(
            RichText::new(format!("{} files · {} selected", found.len(), size(total))).color(TEXT),
        );
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for f in found.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut f.2,
                            RichText::new(sys::redact(&f.0.display().to_string())).color(TEXT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(muted(size(f.1)));
                        });
                    });
                }
            });
    }
}
