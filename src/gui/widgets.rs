//! Custom-drawn widgets: toggle, gradient button/ring/bars, checkbox, cards.

use super::theme::{self, lerp, with_alpha};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Mesh, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

/// Rounded rectangle filled with a horizontal gradient (triangle fan with per-vertex colors).
pub fn gradient_rect(p: &Painter, rect: Rect, radius: f32, a: Color32, b: Color32) {
    let r = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let corners = [
        (rect.right() - r, rect.top() + r, -0.5 * PI),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (rect.left() + r, rect.bottom() - r, 0.5 * PI),
        (rect.left() + r, rect.top() + r, PI),
    ];
    for (cx, cy, start) in corners {
        for i in 0..=8 {
            let ang = start + 0.5 * PI * (i as f32 / 8.0);
            pts.push(pos2(cx + r * ang.cos(), cy + r * ang.sin()));
        }
    }
    let color_at = |x: f32| lerp(a, b, (x - rect.left()) / rect.width().max(1.0));
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), lerp(a, b, 0.5));
    for pt in &pts {
        mesh.colored_vertex(*pt, color_at(pt.x));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(mesh));
}

/// A soft glow under a rect (a few translucent rounded rects).
pub fn glow(p: &Painter, rect: Rect, radius: f32, color: Color32, strength: f32) {
    for i in 1..=6 {
        let e = i as f32 * 3.0;
        p.rect_filled(
            rect.expand(e),
            CornerRadius::same((radius + e) as u8),
            with_alpha(color, strength * 0.05 / i as f32 * 2.0),
        );
    }
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::same(18))
        .show(ui, add)
        .inner
}

/// Animated iOS-style switch.
pub fn toggle(ui: &mut Ui, on: &mut bool, accent: (Color32, Color32)) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.18);
    let p = ui.painter();
    if t > 0.0 {
        gradient_rect(p, rect, 13.0, accent.0, accent.1);
    }
    p.rect_filled(
        rect,
        CornerRadius::same(13),
        with_alpha(Color32::from_rgb(52, 63, 84), 1.0 - t),
    );
    let x = egui::lerp(rect.left() + 13.0..=rect.right() - 13.0, t);
    p.circle_filled(pos2(x, rect.center().y), 9.5, Color32::WHITE);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Rounded checkbox with an animated check mark. Returns the response of its whole `rect`.
pub fn check(ui: &Ui, rect: Rect, on: bool, id: egui::Id, accent: (Color32, Color32)) {
    let t = ui.ctx().animate_bool_with_time(id, on, 0.16);
    let p = ui.painter();
    p.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.5, lerp(theme::MUTED, accent.0, t)),
        StrokeKind::Inside,
    );
    if t > 0.0 {
        gradient_rect(
            p,
            rect.shrink(1.0),
            6.0,
            with_alpha_solid(accent.0, t),
            with_alpha_solid(accent.1, t),
        );
        let c = rect.center();
        let s = rect.width() / 2.0;
        let pts = [
            c + vec2(-0.42 * s, 0.02 * s),
            c + vec2(-0.1 * s, 0.34 * s),
            c + vec2(0.46 * s, -0.3 * s),
        ];
        p.add(Shape::line(
            pts.to_vec(),
            Stroke::new(2.2, with_alpha(Color32::WHITE, t)),
        ));
    }
}

fn with_alpha_solid(c: Color32, t: f32) -> Color32 {
    lerp(theme::CARD, c, t)
}

/// Big call-to-action button with gradient and glow. Returns `true` when clicked.
pub fn big_button(
    ui: &mut Ui,
    text: &str,
    width: f32,
    accent: (Color32, Color32),
    enabled: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 48.0), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered() && enabled, 0.15);
    let p = ui.painter();
    if enabled {
        glow(p, rect, 24.0, accent.0, 0.4 + h * 1.4);
        let r = rect.expand(h * 1.5);
        gradient_rect(p, r, 24.0, accent.0, accent.1);
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(17.0),
            Color32::from_rgb(8, 12, 18),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    } else {
        p.rect_filled(rect, CornerRadius::same(24), theme::CARD_HOVER);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(17.0),
            theme::MUTED,
        );
    }
    enabled && resp.clicked()
}

/// Quiet secondary button.
pub fn ghost_button(ui: &mut Ui, text: &str, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.15);
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(20),
        lerp(theme::CARD, theme::CARD_HOVER, h),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(20),
        Stroke::new(1.0, lerp(theme::LINE, theme::MUTED, h)),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(15.0),
        theme::TEXT,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Gradient arc ring. `start`/`sweep` are in turns (1.0 = full circle), starting at 12 o'clock.
pub fn ring(
    p: &Painter,
    center: Pos2,
    radius: f32,
    thick: f32,
    start: f32,
    sweep: f32,
    (a, b): (Color32, Color32),
) {
    p.circle_stroke(
        center,
        radius,
        Stroke::new(thick, Color32::from_rgb(25, 33, 47)),
    );
    let steps = ((sweep.abs() * 240.0) as usize).max(2);
    for i in 0..=steps {
        let f = i as f32 / steps as f32;
        let ang = (start + sweep * f) * TAU - PI / 2.0;
        let pt = center + vec2(ang.cos(), ang.sin()) * radius;
        p.circle_filled(pt, thick / 2.0, lerp(a, b, f));
    }
}

/// Thin horizontal progress bar with gradient fill.
pub fn bar(p: &Painter, rect: Rect, frac: f32, a: Color32, b: Color32) {
    let h = rect.height() / 2.0;
    p.rect_filled(
        rect,
        CornerRadius::same(h as u8),
        Color32::from_rgb(28, 37, 53),
    );
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { rect.height() } else { 0.0 });
    if w > 0.0 {
        gradient_rect(
            p,
            Rect::from_min_size(rect.min, vec2(w, rect.height())),
            h,
            a,
            b,
        );
    }
}

pub fn pointer_on_hover(resp: &Response) {
    if resp.hovered() {
        resp.ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}
