//! Design tokens (see the "Tokens" board of the design): two palettes, accent
//! presets, spacing, radii, sizes and the motion curve.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Colour roles. `hi / me / lo` are reserved for trust levels and statuses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pal {
    pub dark: bool,
    pub bg0: Color32,
    pub bg1: Color32,
    pub bg2: Color32,
    pub bg3: Color32,
    pub line: Color32,
    pub line2: Color32,
    pub t1: Color32,
    pub t2: Color32,
    pub t3: Color32,
    pub acc: Color32,
    pub acc_t: Color32,
    pub hi: Color32,
    pub me: Color32,
    pub lo: Color32,
}

/// Accent presets (dark-theme hue); the light theme uses the same hue, darker.
pub const ACCENTS: [(&str, &str, u32); 5] = [
    ("Индиго", "Indigo", 0x6B8DFF),
    ("Небо", "Sky", 0x4CB5E8),
    ("Янтарь", "Amber", 0xE5964A),
    ("Орхидея", "Orchid", 0xC77DDB),
    ("Лайм", "Lime", 0x8FCB5A),
];

pub fn accent_color(idx: usize, dark: bool) -> Color32 {
    let (_, _, hex) = ACCENTS[idx.min(ACCENTS.len() - 1)];
    if dark {
        return rgb(hex);
    }
    if idx == 0 {
        return rgb(0x2B58E6);
    }
    mix(rgb(hex), Color32::BLACK, 0.30)
}

impl Pal {
    pub fn new(dark: bool, accent: usize) -> Self {
        let acc = accent_color(accent, dark);
        if dark {
            Self {
                dark,
                bg0: rgb(0x0D0F12),
                bg1: rgb(0x13161A),
                bg2: rgb(0x191D22),
                bg3: rgb(0x20252B),
                line: rgb(0x262B32),
                line2: rgb(0x343B45),
                t1: rgb(0xE9ECF0),
                t2: rgb(0xA5AEBA),
                t3: rgb(0x86909C),
                acc,
                acc_t: rgb(0x0A1022),
                hi: rgb(0x4CCB9F),
                me: rgb(0xE9B64A),
                lo: rgb(0xF27A86),
            }
        } else {
            Self {
                dark,
                bg0: rgb(0xE6E9EE),
                bg1: rgb(0xF5F6F8),
                bg2: rgb(0xFFFFFF),
                bg3: rgb(0xEDEFF3),
                line: rgb(0xDCE0E6),
                line2: rgb(0xC3CAD3),
                t1: rgb(0x13171C),
                t2: rgb(0x454E59),
                t3: rgb(0x5D6773),
                acc,
                acc_t: Color32::WHITE,
                hi: rgb(0x0B7554),
                me: rgb(0x85570A),
                lo: rgb(0xB0243A),
            }
        }
    }

    pub fn trust_color(&self, t: crate::rules::Trust) -> Color32 {
        match t {
            crate::rules::Trust::High => self.hi,
            crate::rules::Trust::Medium => self.me,
            crate::rules::Trust::Low => self.lo,
        }
    }
}

// Spacing / radii / sizes (logical px).
pub const R_CHECK: u8 = 4;
pub const R_BADGE: u8 = 6;
pub const R_BTN: u8 = 8;
pub const R_CARD: u8 = 10;
pub const R_MODAL: u8 = 12;
pub const ROW_H: f32 = 44.0;
pub const FILE_ROW_H: f32 = 32.0;
pub const GROUP_H: f32 = 34.0;
pub const NAV_H: f32 = 36.0;
pub const SIDEBAR_W: f32 = 200.0;
pub const PAD: f32 = 24.0;
pub const GAP: f32 = 12.0;

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

// --- motion -------------------------------------------------------------------------

// Durations (seconds). Micro-interactions stay short; the "moments" (scan, results,
// onboarding) are deliberately slower so the user can follow what happens.
pub const T_HOVER: f32 = 0.12;
pub const T_TOGGLE: f32 = 0.18;
pub const T_CHIP: f32 = 0.16;
pub const T_EXPAND: f32 = 0.26;
pub const T_PAGE: f32 = 0.24;
pub const T_STEP: f32 = 0.32;
pub const T_COUNT: f32 = 0.9;
/// A scan is shown for at least this long, however fast the disk is.
pub const MIN_SCAN_VISIBLE: f64 = 6.0;
/// Same, when Windows asks for reduced motion (no motion, but no instant flash either).
pub const MIN_SCAN_REDUCED: f64 = 2.5;

static REDUCE_MOTION: AtomicBool = AtomicBool::new(false);

pub fn set_reduce_motion(on: bool) {
    REDUCE_MOTION.store(on, Ordering::Relaxed);
}

pub fn reduce_motion() -> bool {
    REDUCE_MOTION.load(Ordering::Relaxed)
}

/// The one easing curve of the app: `1 − (1 − x)³`.
pub fn ease_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

pub fn ease_in_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

/// Animated 0..1 value that follows `on` (instant when Reduce Motion is on).
pub fn anim(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    if reduce_motion() {
        return f32::from(u8::from(on));
    }
    ease_out(ctx.animate_bool_with_time(id, on, secs))
}

/// Progress of a one-shot animation started at `t0` (seconds of `ctx.input.time`).
pub fn since(ctx: &egui::Context, t0: f64, secs: f32) -> f32 {
    if reduce_motion() {
        return 1.0;
    }
    let x = ((ctx.input(|i| i.time) - t0) as f32 / secs).clamp(0.0, 1.0);
    if x < 1.0 {
        ctx.request_repaint();
    }
    ease_out(x)
}

// --- fonts and egui style -----------------------------------------------------------

pub fn semi() -> FontFamily {
    FontFamily::Name("Semi".into())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        "Inter",
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    );
    add(
        "InterSemi",
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    );
    add(
        "JBM",
        include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
    );
    // egui's built-in fonts stay as fall-backs for any glyph the subsets lack.
    let fallback = |fonts: &FontDefinitions, fam: &FontFamily| -> Vec<String> {
        fonts.families.get(fam).cloned().unwrap_or_default()
    };
    let prop = fallback(&fonts, &FontFamily::Proportional);
    let mono = fallback(&fonts, &FontFamily::Monospace);
    let mut p = vec!["Inter".to_owned()];
    p.extend(prop.iter().cloned());
    let mut s = vec!["InterSemi".to_owned()];
    s.extend(prop);
    let mut m = vec!["JBM".to_owned()];
    m.extend(mono);
    fonts.families.insert(FontFamily::Proportional, p);
    fonts.families.insert(semi(), s);
    fonts.families.insert(FontFamily::Monospace, m);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, p: &Pal) {
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg1;
    v.window_fill = p.bg2;
    v.extreme_bg_color = p.bg3;
    v.faint_bg_color = p.bg2;
    v.override_text_color = Some(p.t1);
    v.selection.bg_fill = alpha(p.acc, 0.3);
    v.selection.stroke = Stroke::new(1.0, p.acc);
    v.hyperlink_color = p.acc;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(R_MODAL);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(R_BTN);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.inactive.bg_fill = p.bg3;
    v.widgets.inactive.weak_bg_fill = p.bg3;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.line2);
    v.widgets.hovered.bg_fill = p.bg3;
    v.widgets.hovered.weak_bg_fill = p.bg3;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.line2);
    v.widgets.active.bg_fill = p.bg3;
    v.widgets.active.weak_bg_fill = p.bg3;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
        s.interaction.tooltip_delay = 0.4;
        s.interaction.show_tooltips_only_when_still = false;
        use egui::{FontId, TextStyle};
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(13.0));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(13.0));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.0));
    });
}
