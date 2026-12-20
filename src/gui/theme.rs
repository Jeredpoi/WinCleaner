//! Colors and global egui styling.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals, vec2};

pub const BG: Color32 = Color32::from_rgb(12, 16, 23);
pub const SIDEBAR: Color32 = Color32::from_rgb(16, 21, 30);
pub const CARD: Color32 = Color32::from_rgb(21, 28, 40);
pub const CARD_HOVER: Color32 = Color32::from_rgb(27, 36, 52);
pub const LINE: Color32 = Color32::from_rgb(36, 46, 64);
pub const TEXT: Color32 = Color32::from_rgb(234, 239, 247);
pub const MUTED: Color32 = Color32::from_rgb(130, 143, 165);
pub const GOOD: Color32 = Color32::from_rgb(52, 211, 153);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);

/// `(name, start, end)` gradient pairs the user can choose from.
pub const ACCENTS: [(&str, Color32, Color32); 6] = [
    (
        "Aurora",
        Color32::from_rgb(0, 224, 176),
        Color32::from_rgb(124, 92, 255),
    ),
    (
        "Ocean",
        Color32::from_rgb(56, 189, 248),
        Color32::from_rgb(99, 102, 241),
    ),
    (
        "Sunset",
        Color32::from_rgb(251, 146, 60),
        Color32::from_rgb(236, 72, 153),
    ),
    (
        "Lime",
        Color32::from_rgb(163, 230, 53),
        Color32::from_rgb(16, 185, 129),
    ),
    (
        "Rose",
        Color32::from_rgb(251, 113, 133),
        Color32::from_rgb(168, 85, 247),
    ),
    (
        "Gold",
        Color32::from_rgb(250, 204, 21),
        Color32::from_rgb(249, 115, 22),
    ),
];

pub fn accent(idx: usize) -> (Color32, Color32) {
    let (_, a, b) = ACCENTS[idx.min(ACCENTS.len() - 1)];
    (a, b)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn apply(ctx: &egui::Context, accent_idx: usize) {
    let (a, _) = accent(accent_idx);
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(10, 13, 19);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = with_alpha(a, 0.35);
    v.selection.stroke = Stroke::new(1.0, a);
    v.hyperlink_color = a;
    let r = CornerRadius::same(10);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = CARD_HOVER;
    v.widgets.inactive.weak_bg_fill = CARD_HOVER;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.hovered.bg_fill = Color32::from_rgb(34, 45, 66);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(34, 45, 66);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, with_alpha(a, 0.7));
    v.widgets.active.bg_fill = with_alpha(a, 0.4);
    v.widgets.active.weak_bg_fill = with_alpha(a, 0.4);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
    });
}
