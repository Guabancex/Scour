//! Look and feel: glass panels on a night-sky background (from the Scour mockup),
//! Segoe UI fonts, Fluent icons, and the shared widgets.

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

// Glass surfaces are translucent white over the background.
pub const CARD: Color32 = Color32::from_rgba_premultiplied(18, 18, 22, 22);
pub const RAISED: Color32 = Color32::from_rgba_premultiplied(30, 30, 36, 36);
pub const HOVER: Color32 = Color32::from_rgba_premultiplied(44, 44, 52, 52);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(60, 60, 70, 70);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF5, 0xFF);
pub const MUTED: Color32 = Color32::from_rgb(0xC4, 0xC8, 0xE8);
/// Primary actions: light lavender pill with dark text (contrast 12:1).
pub const ACCENT: Color32 = Color32::from_rgb(0xDC, 0xE1, 0xFF);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0x1A, 0x1E, 0x44);
/// Highlights (ring, charts, selected tab).
pub const GLOW: Color32 = Color32::from_rgb(0xA9, 0xB4, 0xFF);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xC4, 0x6B);
pub const SUCCESS: Color32 = Color32::from_rgb(0x7D, 0xE8, 0xA6);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
const SKY_TOP: Color32 = Color32::from_rgb(0x0B, 0x10, 0x2A);
const SKY_BOTTOM: Color32 = Color32::from_rgb(0x1A, 0x13, 0x3A);

/// Segoe Fluent Icons code points.
pub mod ic {
    pub const HOME: char = '\u{E80F}';
    pub const HEART: char = '\u{EB51}';
    pub const BROOM: char = '\u{E75C}';
    pub const WRENCH: char = '\u{E90F}';
    pub const SPEED: char = '\u{EC4A}';
    pub const DEVICES: char = '\u{E772}';
    pub const SYNC: char = '\u{E895}';
    pub const TRASH: char = '\u{E74D}';
    pub const POWER: char = '\u{E7E8}';
    pub const PUZZLE: char = '\u{EA86}';
    pub const PIE: char = '\u{EB05}';
    pub const COPY: char = '\u{E8C8}';
    pub const HISTORY: char = '\u{E81C}';
    pub const LOCK: char = '\u{E72E}';
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const SHIELD: char = '\u{EA18}';
    pub const DRIVE: char = '\u{EDA2}';
    pub const INFO: char = '\u{E946}';
    pub const WARNING: char = '\u{E7BA}';
}

static ICONS: AtomicBool = AtomicBool::new(false);
static LOGO: OnceLock<egui::TextureHandle> = OnceLock::new();

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

fn icons_family() -> FontFamily {
    FontFamily::Name("icons".into())
}

pub fn icon(c: char, size: f32, color: Color32) -> RichText {
    let s = if ICONS.load(Ordering::Relaxed) {
        c.to_string()
    } else {
        String::new()
    };
    RichText::new(s)
        .family(icons_family())
        .size(size)
        .color(color)
}

pub fn title(text: &str, size: f32) -> RichText {
    RichText::new(text)
        .size(size)
        .family(semibold())
        .color(TEXT)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(MUTED)
}

/// Pill button. `fill` picks the kind: ACCENT = primary, DANGER = destructive, anything else = glass.
pub fn button(ui: &mut egui::Ui, text: &str, fill: Color32, enabled: bool) -> egui::Response {
    let (bg, fg, stroke) = match fill {
        ACCENT => (ACCENT, ACCENT_TEXT, Color32::from_white_alpha(140)),
        DANGER => (DANGER, Color32::WHITE, DANGER),
        _ => (RAISED, TEXT, BORDER),
    };
    let b = egui::Button::new(RichText::new(text).family(semibold()).color(fg))
        .fill(bg)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(18)
        .min_size(vec2(124.0, 34.0));
    ui.add_enabled(enabled, b)
}

pub fn small_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(TEXT))
        .fill(RAISED)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(14)
        .min_size(vec2(84.0, 28.0));
    ui.add_enabled(enabled, b)
}

pub fn small_button_fill(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    enabled: bool,
) -> egui::Response {
    if fill != ACCENT {
        return small_button(ui, text, enabled);
    }
    let b = egui::Button::new(RichText::new(text).color(ACCENT_TEXT))
        .fill(ACCENT)
        .corner_radius(14)
        .min_size(vec2(84.0, 28.0));
    ui.add_enabled(enabled, b)
}

pub fn glass() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(16)
        .inner_margin(18)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(70),
        })
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    glass()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(add).inner
        })
        .inner
}

/// Sidebar entry: icon + label; the selected one is a lit glass pill.
pub fn nav(ui: &mut egui::Ui, glyph: char, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect(
            rect,
            12,
            Color32::from_rgba_unmultiplied(150, 160, 255, 70),
            Stroke::new(1.0, Color32::from_white_alpha(90)),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, 12, RAISED);
    }
    if ICONS.load(Ordering::Relaxed) {
        p.text(
            rect.left_center() + vec2(14.0, 0.0),
            Align2::LEFT_CENTER,
            glyph,
            FontId::new(16.0, icons_family()),
            if selected { Color32::WHITE } else { GLOW },
        );
    }
    p.text(
        rect.left_center() + vec2(42.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        if selected { Color32::WHITE } else { TEXT },
    );
    if resp.has_focus() {
        p.rect_stroke(rect, 12, Stroke::new(2.0, GLOW), egui::StrokeKind::Inside);
    }
    let name = label.to_string();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Glass stat tile: caption, big number, small unit ("1.2 GB").
pub fn stat(ui: &mut egui::Ui, caption: &str, value: &str, w: f32) {
    glass()
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(w - 34.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(caption).size(15.0).color(TEXT));
                let (num, unit) = value.split_once(' ').unwrap_or((value, ""));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(RichText::new(num).size(28.0).family(semibold()).color(TEXT));
                    ui.label(RichText::new(unit).size(18.0).color(MUTED));
                });
            });
        });
}

/// Round glass action button with an icon and a caption underneath.
pub fn orb(ui: &mut egui::Ui, glyph: char, label: &str, w: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 108.0), Sense::click());
    let c = Pos2::new(rect.center().x, rect.top() + 38.0);
    let p = ui.painter();
    let fill = if resp.hovered() { HOVER } else { RAISED };
    p.circle(
        c,
        34.0,
        fill,
        Stroke::new(1.5, Color32::from_white_alpha(110)),
    );
    p.circle_stroke(c, 30.0, Stroke::new(1.0, Color32::from_white_alpha(30)));
    if ICONS.load(Ordering::Relaxed) {
        p.text(
            c,
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(26.0, icons_family()),
            Color32::WHITE,
        );
    }
    p.text(
        Pos2::new(c.x, rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        TEXT,
    );
    if resp.has_focus() {
        p.circle_stroke(c, 38.0, Stroke::new(2.0, GLOW));
    }
    let name = label.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Progress ring (0..1) with the Scour logo inside.
pub fn ring(ui: &mut egui::Ui, d: f32, value: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(d, d), Sense::hover());
    let c = rect.center();
    let r = d / 2.0 - 6.0;
    let p = ui.painter();
    p.circle_stroke(c, r, Stroke::new(9.0, Color32::from_white_alpha(28)));
    let n = 72;
    let end = (n as f32 * value.clamp(0.0, 1.0)) as usize;
    let pts: Vec<Pos2> = (0..=end)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    if pts.len() > 1 {
        p.add(egui::Shape::line(pts, Stroke::new(9.0, GLOW)));
    }
    p.circle_stroke(c, r + 7.0, Stroke::new(1.0, Color32::from_white_alpha(40)));
    if let Some(t) = LOGO.get() {
        let s = d * 0.56;
        p.image(
            t.id(),
            Rect::from_center_size(c, vec2(s, s)),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// The app logo (from assets/logo.png), or nothing if it couldn't be loaded.
pub fn logo(ui: &mut egui::Ui, size: f32) {
    if let Some(t) = LOGO.get() {
        ui.add(egui::Image::new((t.id(), vec2(size, size))).corner_radius(size * 0.2));
    }
}

/// Area chart of values 0..1 (newest on the right).
pub fn sparkline(ui: &mut egui::Ui, values: &[f32], h: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    for i in 1..4 {
        let x = rect.left() + rect.width() * i as f32 / 4.0;
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(14)),
        );
    }
    if values.len() < 2 {
        return;
    }
    let step = rect.width() / (values.len() - 1) as f32;
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            Pos2::new(
                rect.left() + i as f32 * step,
                rect.bottom() - v.clamp(0.0, 1.0) * (h - 4.0),
            )
        })
        .collect();
    let mut mesh = egui::Mesh::default();
    let (top, bottom) = (color.gamma_multiply(0.45), color.gamma_multiply(0.04));
    for (i, q) in pts.iter().enumerate() {
        mesh.colored_vertex(*q, top);
        mesh.colored_vertex(Pos2::new(q.x, rect.bottom()), bottom);
        if i > 0 {
            let k = (i as u32) * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
    p.add(egui::Shape::line(pts, Stroke::new(2.0, color)));
}

/// Night-sky background with soft nebula glow and stars, painted behind everything.
pub fn background(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), SKY_TOP);
    m.colored_vertex(rect.right_top(), Color32::from_rgb(0x10, 0x1E, 0x3A));
    m.colored_vertex(rect.right_bottom(), SKY_BOTTOM);
    m.colored_vertex(rect.left_bottom(), Color32::from_rgb(0x12, 0x10, 0x30));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    for (fx, fy, r, col) in [
        (
            0.78,
            0.30,
            0.45,
            Color32::from_rgba_unmultiplied(70, 170, 190, 40),
        ),
        (
            0.35,
            0.75,
            0.5,
            Color32::from_rgba_unmultiplied(140, 90, 200, 40),
        ),
        (
            0.15,
            0.2,
            0.3,
            Color32::from_rgba_unmultiplied(80, 90, 200, 30),
        ),
    ] {
        let c = Pos2::new(
            rect.left() + rect.width() * fx,
            rect.top() + rect.height() * fy,
        );
        let rr = rect.width().max(rect.height()) * r;
        let mut g = egui::Mesh::default();
        g.colored_vertex(c, col);
        let n = 48;
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            g.colored_vertex(c + vec2(a.cos(), a.sin()) * rr, Color32::TRANSPARENT);
            if i > 0 {
                g.add_triangle(0, i, i + 1);
            }
        }
        p.add(egui::Shape::mesh(g));
    }
    let mut seed: u32 = 0x9E37_79B9;
    for _ in 0..160 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let x = (seed >> 8) as f32 / (1u32 << 24) as f32;
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let y = (seed >> 8) as f32 / (1u32 << 24) as f32;
        let a = 40 + (seed % 150) as u8;
        p.circle_filled(
            Pos2::new(
                rect.left() + x * rect.width(),
                rect.top() + y * rect.height(),
            ),
            if seed.is_multiple_of(9) { 1.4 } else { 0.8 },
            Color32::from_white_alpha(a),
        );
    }
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut semi = fonts.families[&FontFamily::Proportional].clone();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    let mut load = |name: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(bytes) = std::fs::read(dir.join(f)) {
                fonts
                    .font_data
                    .insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };
    let regular = load("segoe", &["segoeui.ttf"]);
    let bold = load("segoe-semibold", &["seguisb.ttf"]);
    let icons = load("fluent", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    if regular {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
    }
    if bold {
        semi.insert(0, "segoe-semibold".into());
    }
    // Fallbacks so Chinese, Japanese and Korean file names don't show as boxes.
    for (name, files) in [
        ("yahei", &["msyh.ttc", "msyh.ttf"][..]),
        ("yugothic", &["YuGothM.ttc", "yugothm.ttc"][..]),
        ("malgun", &["malgun.ttf"][..]),
    ] {
        if load(name, files) {
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push(name.into());
            semi.push(name.into());
        }
    }
    fonts.families.insert(semibold(), semi);
    fonts.families.insert(
        icons_family(),
        if icons {
            vec!["fluent".into()]
        } else {
            fonts.families[&FontFamily::Proportional].clone()
        },
    );
    ICONS.store(icons, Ordering::Relaxed);
    ctx.set_fonts(fonts);

    if LOGO.get().is_none()
        && let Ok(img) = image::load_from_memory(include_bytes!("../assets/logo.png"))
    {
        let rgba = img.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        let _ = LOGO.set(ctx.load_texture("scour-logo", ci, egui::TextureOptions::LINEAR));
    }

    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(0x1E, 0x22, 0x4A);
        v.extreme_bg_color = Color32::from_rgba_unmultiplied(8, 10, 30, 170);
        v.faint_bg_color = CARD;
        v.selection.bg_fill = Color32::from_rgb(0x6F, 0x7C, 0xF0);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = GLOW;
        v.widgets.noninteractive.fg_stroke.color = TEXT;
        v.widgets.noninteractive.bg_stroke.color = BORDER;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = 8.into();
            w.fg_stroke.color = TEXT;
        }
        v.widgets.inactive.bg_fill = RAISED;
        v.widgets.inactive.weak_bg_fill = RAISED;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_white_alpha(90));
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, GLOW);
        v.widgets.active.bg_fill = Color32::from_white_alpha(60);
    });
}

pub fn size(b: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", units[i])
    }
}
