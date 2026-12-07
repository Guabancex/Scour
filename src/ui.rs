//! Look and feel: glass panels and 3D accents on a deep navy backdrop,
//! Segoe UI fonts, Fluent icons, and the shared widgets.

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

// One cool family (deep navy → indigo → sky blue) plus neutrals, so nothing clashes.
// Glass surfaces are translucent white over the background.
pub const CARD: Color32 = Color32::from_rgba_premultiplied(18, 19, 24, 22);
pub const RAISED: Color32 = Color32::from_rgba_premultiplied(30, 32, 40, 36);
pub const HOVER: Color32 = Color32::from_rgba_premultiplied(44, 47, 58, 52);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(58, 60, 72, 68);
pub const TEXT: Color32 = Color32::from_rgb(0xF3, 0xF5, 0xFB);
pub const MUTED: Color32 = Color32::from_rgb(0xB6, 0xBE, 0xD8);
/// Primary actions: light blue pill with dark text (contrast 13:1).
pub const ACCENT: Color32 = Color32::from_rgb(0xD8, 0xE3, 0xFF);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0x0E, 0x17, 0x38);
/// Highlights (ring, charts, selection, focus).
pub const GLOW: Color32 = Color32::from_rgb(0x8F, 0xB1, 0xFF);
/// Sizes and amounts found.
pub const DATA: Color32 = Color32::from_rgb(0xBF, 0xD1, 0xFF);
/// Warnings only.
pub const AMBER: Color32 = Color32::from_rgb(0xF2, 0xC2, 0x7A);
pub const SUCCESS: Color32 = Color32::from_rgb(0x7E, 0xDC, 0xB4);
pub const DANGER: Color32 = Color32::from_rgb(0xEC, 0x5B, 0x68);
/// Opaque surface for dialogs.
pub const SURFACE: Color32 = Color32::from_rgb(0x15, 0x1B, 0x36);
/// Base colour of the 3D spheres.
const ORB: Color32 = Color32::from_rgb(0x2E, 0x5B, 0xF0);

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
    let r = glass().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(add).inner
    });
    sheen(ui, r.response.rect, 16.0, 46);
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
            12,
            Color32::from_rgba_unmultiplied(140, 170, 255, 46),
            Stroke::new(1.0, Color32::from_white_alpha(60)),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            Rect::from_center_size(rect.left_center() + vec2(3.0, 0.0), vec2(3.0, 16.0)),
            2,
            GLOW,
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
    let r = glass()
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
    sheen(ui, r.response.rect, 16.0, 46);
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

/// A glossy 3D sphere lit from the top left: body gradient, specular highlight,
/// light bounced up from below, and (optionally) a contact shadow.
pub fn sphere(p: &egui::Painter, c: Pos2, r: f32, base: Color32, shadow: bool) {
    if shadow {
        glow(
            p,
            c + vec2(0.0, r * 1.02),
            vec2(0.0, 0.0),
            r * 0.85,
            r * 0.22,
            Color32::from_black_alpha(120),
            Color32::TRANSPARENT,
        );
    }
    let hi = base.lerp_to_gamma(Color32::WHITE, 0.5);
    let lo = base.lerp_to_gamma(Color32::BLACK, 0.62);
    glow(p, c, vec2(-0.32 * r, -0.38 * r), r, r, hi, lo);
    glow(
        p,
        c + vec2(0.0, 0.62 * r),
        vec2(0.0, 0.0),
        0.55 * r,
        0.22 * r,
        GLOW.gamma_multiply(0.45),
        Color32::TRANSPARENT,
    );
    glow(
        p,
        c + vec2(-0.3 * r, -0.48 * r),
        vec2(0.0, 0.0),
        0.36 * r,
        0.2 * r,
        Color32::from_white_alpha(170),
        Color32::TRANSPARENT,
    );
    p.circle_stroke(c, r - 0.5, Stroke::new(1.0, Color32::from_white_alpha(46)));
}

/// 3D sphere action button with an icon and a caption underneath. Lifts on hover.
pub fn orb(ui: &mut egui::Ui, glyph: char, label: &str, w: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click());
    let up = ui.ctx().animate_bool(resp.id, resp.hovered()) * 3.0;
    let c = Pos2::new(rect.center().x, rect.top() + 40.0 - up);
    let p = ui.painter();
    let base = if resp.is_pointer_button_down_on() {
        ORB.lerp_to_gamma(Color32::BLACK, 0.2)
    } else {
        ORB.lerp_to_gamma(GLOW, up / 3.0 * 0.25)
    };
    sphere(p, c, 32.0, base, true);
    if ICONS.load(Ordering::Relaxed) {
        p.text(
            c + vec2(0.0, 1.0),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(24.0, icons_family()),
            Color32::WHITE,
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
        p.circle_stroke(c, 37.0, Stroke::new(2.0, GLOW));
    }
    let name = label.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A shaded tube along a circle from angle `a0` to `a1`: darker at both edges, lit along
/// the middle and brighter on the top half, so it reads as a raised 3D band.
fn tube(
    p: &egui::Painter,
    c: Pos2,
    r: f32,
    w: f32,
    (a0, a1): (f32, f32),
    (from, to): (Color32, Color32),
) {
    let n = (((a1 - a0).abs() / std::f32::consts::TAU) * 96.0)
        .ceil()
        .max(2.0) as u32;
    let mut m = egui::Mesh::default();
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let a = a0 + (a1 - a0) * t;
        let dir = vec2(a.cos(), a.sin());
        let lit = 0.82 + 0.18 * -a.sin(); // light from above
        let col = from.lerp_to_gamma(to, t).gamma_multiply(lit);
        let edge = col.lerp_to_gamma(Color32::BLACK, 0.45);
        let mid = col.lerp_to_gamma(Color32::WHITE, 0.18);
        m.colored_vertex(c + dir * (r - w / 2.0), edge);
        m.colored_vertex(c + dir * (r - w / 8.0), mid);
        m.colored_vertex(c + dir * (r + w / 2.0), edge);
        if i > 0 {
            let (q, b) = (3 * (i - 1), 3 * i);
            for k in 0..2 {
                m.add_triangle(q + k, q + k + 1, b + k);
                m.add_triangle(q + k + 1, b + k + 1, b + k);
            }
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// 3D progress ring (0..1): a recessed dish holding the Scour logo, a dim tube track,
/// and a lit tube for the value with a glossy bead at its end.
pub fn ring(ui: &mut egui::Ui, d: f32, value: f32) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let (rect, _) = ui.allocate_exact_size(vec2(d, d), Sense::hover());
    let c = rect.center();
    let w = 13.0;
    let r = d / 2.0 - w / 2.0 - 4.0;
    let p = ui.painter();
    // Recessed dish: darker toward the top edge, as if shadowed by the rim.
    glow(
        p,
        c,
        vec2(0.0, r * 0.35),
        r - w / 2.0,
        r - w / 2.0,
        Color32::from_rgba_unmultiplied(40, 52, 110, 120),
        Color32::from_rgba_unmultiplied(4, 6, 18, 170),
    );
    let track = Color32::from_rgb(0x1F, 0x27, 0x4C);
    tube(p, c, r, w, (0.0, TAU), (track, track));
    let v = value.clamp(0.0, 1.0);
    if v > 0.0 {
        let (a0, a1) = (-FRAC_PI_2, -FRAC_PI_2 + v * TAU);
        tube(
            p,
            c,
            r,
            w,
            (a0, a1),
            (
                Color32::from_rgb(0x4F, 0x7B, 0xFF),
                Color32::from_rgb(0xA6, 0xC4, 0xFF),
            ),
        );
        let end = c + vec2(a1.cos(), a1.sin()) * r;
        sphere(
            p,
            end,
            w / 2.0 + 1.5,
            Color32::from_rgb(0x9C, 0xBC, 0xFF),
            false,
        );
    }
    if let Some(t) = LOGO.get() {
        let s = d * 0.5;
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

/// Deep navy backdrop with two soft blooms in the same blue/indigo family.
pub fn background(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), Color32::from_rgb(0x08, 0x0B, 0x18));
    m.colored_vertex(rect.right_top(), Color32::from_rgb(0x0B, 0x11, 0x28));
    m.colored_vertex(rect.right_bottom(), Color32::from_rgb(0x0D, 0x12, 0x2E));
    m.colored_vertex(rect.left_bottom(), Color32::from_rgb(0x0A, 0x0D, 0x22));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    let span = rect.width().max(rect.height());
    for (fx, fy, rx, ry, col) in [
        (
            0.92,
            0.02,
            0.62,
            0.42,
            Color32::from_rgba_unmultiplied(64, 110, 255, 62),
        ),
        (
            0.08,
            1.02,
            0.65,
            0.40,
            Color32::from_rgba_unmultiplied(98, 78, 240, 52),
        ),
        (
            0.55,
            0.60,
            0.40,
            0.30,
            Color32::from_rgba_unmultiplied(50, 70, 170, 22),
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
        v.window_fill = SURFACE;
        v.extreme_bg_color = Color32::from_rgba_unmultiplied(8, 10, 30, 170);
        v.faint_bg_color = CARD;
        v.selection.bg_fill = Color32::from_rgb(0x4C, 0x6F, 0xE8);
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
