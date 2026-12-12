//! Look and feel: frosted glass on dark ink paper, mono captions, one blue accent,
//! Segoe UI fonts, Fluent icons, and the shared widgets.

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

// Dark ink paper: neutral charcoal with grain, frosted glass, paper-white primary
// actions and one electric-blue accent. Glass surfaces are translucent white.
pub const CARD: Color32 = Color32::from_rgba_premultiplied(14, 14, 14, 15);
pub const RAISED: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 26);
pub const HOVER: Color32 = Color32::from_rgba_premultiplied(36, 36, 36, 40);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 44);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEE);
pub const MUTED: Color32 = Color32::from_rgb(0x9E, 0xA1, 0xA8);
/// Primary actions: warm paper with ink text (contrast 15:1).
pub const ACCENT: Color32 = Color32::from_rgb(0xEC, 0xE8, 0xDF);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0x15, 0x16, 0x1A);
/// The one accent: ring, charts, selection, focus.
pub const GLOW: Color32 = Color32::from_rgb(0x6F, 0x92, 0xFF);
/// Sizes and amounts found.
pub const DATA: Color32 = Color32::from_rgb(0xD3, 0xDC, 0xFF);
/// Warnings only.
pub const AMBER: Color32 = Color32::from_rgb(0xE8, 0xB8, 0x6A);
pub const SUCCESS: Color32 = Color32::from_rgb(0x7C, 0xD3, 0xA8);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x55, 0x5F);
/// Opaque surface for dialogs.
pub const SURFACE: Color32 = Color32::from_rgb(0x19, 0x1A, 0x1E);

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
    pub const HIDE: char = '\u{ED1A}';
}

static ICONS: AtomicBool = AtomicBool::new(false);
static LOGO: OnceLock<egui::TextureHandle> = OnceLock::new();
static GRAIN: OnceLock<egui::TextureHandle> = OnceLock::new();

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

pub fn mono() -> FontFamily {
    FontFamily::Name("mono".into())
}

/// Small spaced-out monospace caption ("TOOLS", "JUNK FILES").
pub fn caps(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .family(mono())
        .size(11.0)
        .extra_letter_spacing(1.4)
        .color(MUTED)
}

/// Paint a soft drop shadow under `r` (reserved before the widget so it sits beneath it).
fn lift(ui: &egui::Ui, slot: egui::layers::ShapeIdx, r: Rect, radius: u8, strength: u8) {
    let sh = egui::Shadow {
        offset: [0, 3],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(strength),
    };
    ui.painter().set(slot, sh.as_shape(r, radius));
}

/// The lit top edge that makes glass and buttons read as raised.
pub fn sheen(ui: &egui::Ui, r: Rect, radius: f32, alpha: u8) {
    ui.painter().line_segment(
        [
            Pos2::new(r.left() + radius, r.top() + 1.0),
            Pos2::new(r.right() - radius, r.top() + 1.0),
        ],
        Stroke::new(1.0, Color32::from_white_alpha(alpha)),
    );
}

fn pill(
    ui: &mut egui::Ui,
    b: egui::Button,
    enabled: bool,
    radius: u8,
    primary: bool,
) -> egui::Response {
    let slot = ui.painter().add(egui::Shape::Noop);
    let r = ui.add_enabled(enabled, b);
    if enabled {
        let k = if primary { 110 } else { 60 };
        lift(
            ui,
            slot,
            r.rect,
            radius,
            if r.hovered() { k + 30 } else { k },
        );
        sheen(ui, r.rect, radius as f32, if primary { 200 } else { 50 });
    }
    r
}

/// Pill button. `fill` picks the kind: ACCENT = primary, DANGER = destructive, anything else = glass.
pub fn button(ui: &mut egui::Ui, text: &str, fill: Color32, enabled: bool) -> egui::Response {
    let (bg, fg, stroke) = match fill {
        ACCENT => (ACCENT, ACCENT_TEXT, Color32::from_white_alpha(160)),
        DANGER => (DANGER, Color32::WHITE, DANGER),
        _ => (RAISED, TEXT, BORDER),
    };
    let b = egui::Button::new(RichText::new(text).family(semibold()).color(fg))
        .fill(bg)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(18)
        .min_size(vec2(124.0, 34.0));
    pill(ui, b, enabled, 18, fill == ACCENT)
}

pub fn small_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(TEXT))
        .fill(RAISED)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(14)
        .min_size(vec2(84.0, 28.0));
    pill(ui, b, enabled, 14, false)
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
    pill(ui, b, enabled, 14, true)
}

pub fn glass() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(14)
        .inner_margin(18)
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(60),
        })
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = glass().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(add).inner
    });
    sheen(ui, r.response.rect, 14.0, 40);
    r.inner
}

/// Sidebar entry: icon + label; the selected one is a lit glass pill.
pub fn nav(ui: &mut egui::Ui, glyph: char, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let p = ui.painter();
    if selected {
        // Fluent-style selection: lit glass pill plus a short accent bar on the left.
        p.rect(
            rect,
            10,
            Color32::from_white_alpha(16),
            Stroke::new(1.0, Color32::from_white_alpha(34)),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            Rect::from_center_size(rect.left_center() + vec2(3.0, 0.0), vec2(3.0, 16.0)),
            2,
            GLOW,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, 10, RAISED);
    }
    if ICONS.load(Ordering::Relaxed) {
        p.text(
            rect.left_center() + vec2(14.0, 0.0),
            Align2::LEFT_CENTER,
            glyph,
            FontId::new(16.0, icons_family()),
            if selected { GLOW } else { MUTED },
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
    let r = glass()
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(w - 34.0);
            ui.vertical(|ui| {
                ui.label(caps(caption));
                let (num, unit) = value.split_once(' ').unwrap_or((value, ""));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(num).size(28.0).family(mono()).color(TEXT));
                    ui.label(caps(unit).size(12.0));
                });
            });
        });
    sheen(ui, r.response.rect, 14.0, 40);
}

/// Fan mesh: `inner` at `c + off`, fading to `outer` on an ellipse of radii `rx`, `ry` around `c`.
fn glow(
    p: &egui::Painter,
    c: Pos2,
    off: egui::Vec2,
    rx: f32,
    ry: f32,
    inner: Color32,
    outer: Color32,
) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(c + off, inner);
    let n = 64;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + vec2(a.cos() * rx, a.sin() * ry), outer);
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Frosted glass lens action button: lit from the top, hairline rim, and a thin
/// accent arc like a HUD reticle that brightens and turns on hover.
pub fn orb(ui: &mut egui::Ui, glyph: char, label: &str, w: f32) -> egui::Response {
    use std::f32::consts::PI;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click());
    let h = ui.ctx().animate_bool(resp.id, resp.hovered());
    let c = Pos2::new(rect.center().x, rect.top() + 40.0 - h * 2.0);
    let r = 31.0;
    let p = ui.painter();
    glow(
        p,
        c + vec2(0.0, r * 1.05),
        vec2(0.0, 0.0),
        r * 0.8,
        r * 0.18,
        Color32::from_black_alpha(90),
        Color32::TRANSPARENT,
    );
    let press = if resp.is_pointer_button_down_on() {
        0.6
    } else {
        1.0
    };
    glow(
        p,
        c,
        vec2(0.0, -r * 0.55),
        r,
        r,
        Color32::from_white_alpha((70.0 + 30.0 * h) as u8).gamma_multiply(press),
        Color32::from_white_alpha(16),
    );
    p.circle_stroke(c, r, Stroke::new(1.0, Color32::from_white_alpha(70)));
    // HUD arc: a thin accent segment just outside the rim.
    let spin = h * 0.6;
    let pts: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = -PI * 0.85 + spin + i as f32 / 24.0 * PI * 0.55;
            c + vec2(a.cos(), a.sin()) * (r + 6.0)
        })
        .collect();
    p.add(egui::Shape::line(
        pts,
        Stroke::new(1.5, GLOW.gamma_multiply(0.45 + 0.55 * h)),
    ));
    if ICONS.load(Ordering::Relaxed) {
        p.text(
            c + vec2(0.0, 1.0),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(23.0, icons_family()),
            TEXT,
        );
    }
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 12.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        TEXT,
    );
    if resp.has_focus() {
        p.circle_stroke(c, r + 5.0, Stroke::new(2.0, GLOW));
    }
    let name = label.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Flat progress ring (0..1): thin track, solid accent arc with round ends, logo inside.
pub fn ring(ui: &mut egui::Ui, d: f32, value: f32) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let (rect, _) = ui.allocate_exact_size(vec2(d, d), Sense::hover());
    let c = rect.center();
    let w = 8.0;
    let r = d / 2.0 - w / 2.0 - 2.0;
    let p = ui.painter();
    let arc = |a0: f32, a1: f32| -> Vec<Pos2> {
        let n = ((a1 - a0).abs() / TAU * 120.0).ceil().max(2.0) as usize;
        (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect()
    };
    p.circle_stroke(c, r, Stroke::new(w, Color32::from_white_alpha(20)));
    let v = value.clamp(0.0, 1.0);
    if v > 0.0 {
        let (a0, a1) = (-FRAC_PI_2, -FRAC_PI_2 + v * TAU);
        p.add(egui::Shape::line(arc(a0, a1), Stroke::new(w, GLOW)));
        for a in [a0, a1] {
            p.circle_filled(c + vec2(a.cos(), a.sin()) * r, w / 2.0, GLOW);
        }
    }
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

/// Ink paper backdrop: neutral charcoal, paper grain, a faint dot grid, and two
/// quiet blooms (electric blue top right, warm paper bottom left).
pub fn background(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), Color32::from_rgb(0x10, 0x11, 0x13));
    m.colored_vertex(rect.right_top(), Color32::from_rgb(0x12, 0x13, 0x17));
    m.colored_vertex(rect.right_bottom(), Color32::from_rgb(0x15, 0x16, 0x19));
    m.colored_vertex(rect.left_bottom(), Color32::from_rgb(0x13, 0x13, 0x15));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    let span = rect.width().max(rect.height());
    for (fx, fy, rx, ry, col) in [
        (
            0.95,
            -0.05,
            0.55,
            0.38,
            Color32::from_rgba_unmultiplied(70, 105, 255, 34),
        ),
        (
            0.02,
            1.05,
            0.55,
            0.35,
            Color32::from_rgba_unmultiplied(236, 226, 205, 14),
        ),
    ] {
        let c = Pos2::new(
            rect.left() + rect.width() * fx,
            rect.top() + rect.height() * fy,
        );
        glow(
            &p,
            c,
            vec2(0.0, 0.0),
            span * rx,
            span * ry,
            col,
            Color32::TRANSPARENT,
        );
    }
    let dot = Color32::from_white_alpha(9);
    let step = 28.0;
    let mut y = rect.top() + step / 2.0;
    while y < rect.bottom() {
        let mut x = rect.left() + step / 2.0;
        while x < rect.right() {
            p.circle_filled(Pos2::new(x, y), 0.8, dot);
            x += step;
        }
        y += step;
    }
    if let Some(t) = GRAIN.get() {
        let uv = Rect::from_min_max(
            Pos2::ZERO,
            Pos2::new(rect.width() / 160.0, rect.height() / 160.0),
        );
        p.image(t.id(), rect, uv, Color32::WHITE);
    }
}

/// 160x160 tileable paper grain: white specks with low random alpha.
fn grain() -> egui::ColorImage {
    let mut seed: u32 = 0x9E37_79B9;
    let px: Vec<Color32> = (0..160 * 160)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            Color32::from_white_alpha((seed % 13) as u8)
        })
        .collect();
    egui::ColorImage::new([160, 160], px)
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
    let mono_font = load(
        "cascadia",
        &["CascadiaMono.ttf", "CascadiaCode.ttf", "consola.ttf"],
    );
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
    let mut m = fonts.families[&FontFamily::Monospace].clone();
    if mono_font {
        m.insert(0, "cascadia".into());
    }
    fonts.families.insert(mono(), m);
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

    if GRAIN.get().is_none() {
        let opts = egui::TextureOptions {
            wrap_mode: egui::TextureWrapMode::Repeat,
            ..egui::TextureOptions::NEAREST
        };
        let _ = GRAIN.set(ctx.load_texture("scour-grain", grain(), opts));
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
        v.window_fill = SURFACE;
        v.extreme_bg_color = Color32::from_rgba_unmultiplied(6, 6, 8, 170);
        v.faint_bg_color = CARD;
        v.selection.bg_fill = Color32::from_rgb(0x3F, 0x6A, 0xFF);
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
