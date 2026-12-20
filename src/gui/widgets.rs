//! Components of the "Components" board: buttons, checkbox, switch, trust badge,
//! progress, cards, number+unit field, segmented control, tooltips.

use super::icons::{self, Icon};
use super::theme::{self, Pal, alpha, anim, mix};
use crate::config::Lang;
use crate::rules::Trust;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Painter, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn semi(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(theme::semi())
        .size(size)
        .color(color)
}

pub fn text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).size(size).color(color)
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).monospace().size(size).color(color)
}

pub fn pointer(r: &Response) {
    if r.hovered() {
        r.ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// Keyboard focus ring: 2 px accent outline, 2 px away from the control.
pub fn focus_ring(ui: &Ui, p: &Pal, r: &Response, rect: Rect, radius: u8) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(radius + 2),
            Stroke::new(2.0, p.acc),
            StrokeKind::Outside,
        );
    }
}

pub fn card<R>(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.bg2)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(theme::R_CARD))
        .inner_margin(egui::Margin::same(16))
        .show(ui, add)
        .inner
}

// --- buttons ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, Default)]
pub struct Btn {
    pub icon: Option<Icon>,
    /// 28–30 px high instead of 36.
    pub compact: bool,
    /// 40 px high (the main call to action of a screen).
    pub big: bool,
    pub loading: bool,
    pub disabled: bool,
}

pub fn button(ui: &mut Ui, p: &Pal, label: &str, kind: Kind, o: Btn) -> Response {
    let h = if o.big {
        40.0
    } else if o.compact {
        28.0
    } else {
        36.0
    };
    let font = FontId::new(13.0, theme::semi());
    let shown = if o.loading { "…" } else { label };
    let galley = ui
        .painter()
        .layout_no_wrap(shown.to_owned(), font.clone(), Color32::WHITE);
    let icon_w = if o.icon.is_some() { 20.0 } else { 0.0 };
    let w = galley.size().x + icon_w + 2.0 * if o.compact { 12.0 } else { 16.0 };
    let sense = if o.disabled || o.loading {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(h), h), sense);
    let hover = anim(
        ui.ctx(),
        resp.id.with("h"),
        resp.hovered() && !o.disabled,
        0.10,
    );
    let pressed = resp.is_pointer_button_down_on() && !o.disabled;
    let (bg, fg, stroke) = match kind {
        Kind::Primary => (
            mix(
                p.acc,
                if p.dark {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                },
                0.10 * hover,
            ),
            p.acc_t,
            Stroke::NONE,
        ),
        Kind::Secondary => (mix(p.bg2, p.bg3, hover), p.t1, Stroke::new(1.0, p.line2)),
        Kind::Ghost => (alpha(p.bg3, hover), p.t2, Stroke::NONE),
        Kind::Danger => (
            alpha(p.lo, 0.10 + 0.10 * hover),
            p.lo,
            Stroke::new(1.0, alpha(p.lo, 0.5)),
        ),
    };
    let bg = if pressed {
        mix(bg, Color32::BLACK, 0.12)
    } else {
        bg
    };
    let (bg, fg) = if o.disabled {
        (alpha(bg, 0.5), alpha(fg, 0.45))
    } else {
        (bg, fg)
    };
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(theme::R_BTN),
        bg,
        stroke,
        StrokeKind::Inside,
    );
    let mut x = rect.center().x - (galley.size().x + icon_w) / 2.0;
    if let Some(ic) = o.icon {
        icons::draw(pt, ic, pos2(x + 8.0, rect.center().y), 16.0, fg);
        x += icon_w;
    }
    let galley = pt.layout_no_wrap(shown.to_owned(), font, fg);
    pt.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    focus_ring(ui, p, &resp, rect, theme::R_BTN);
    if !o.disabled {
        pointer(&resp);
    }
    resp
}

/// 32×32 icon-only button (always give it a tooltip / accessible label).
pub fn icon_button(ui: &mut Ui, p: &Pal, icon: Icon, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let h = anim(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.10);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(theme::R_BTN), alpha(p.bg3, h));
    icons::draw(ui.painter(), icon, rect.center(), 16.0, mix(p.t3, p.t1, h));
    focus_ring(ui, p, &resp, rect, theme::R_BTN);
    pointer(&resp);
    resp.on_hover_text(tip)
}

// --- checkbox / switch -----------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Off,
    On,
    Mixed,
    /// Protected: cannot be ticked.
    Locked,
}

/// 16 px box in a 32×32 click zone. Returns `true` when toggled by the user.
pub fn checkbox(ui: &mut Ui, p: &Pal, state: Check, disabled: bool) -> bool {
    let sense = if state == Check::Locked || disabled {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (zone, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), sense);
    let on = matches!(state, Check::On | Check::Mixed);
    let t = anim(ui.ctx(), resp.id.with("on"), on, 0.12);
    let hover = anim(
        ui.ctx(),
        resp.id.with("h"),
        resp.hovered() && sense == Sense::click(),
        0.10,
    );
    let b = Rect::from_center_size(zone.center(), vec2(16.0, 16.0));
    let pt = ui.painter();
    let r = CornerRadius::same(theme::R_CHECK);
    match state {
        Check::Locked => {
            pt.rect_stroke(b, r, Stroke::new(1.0, p.line2), StrokeKind::Inside);
            icons::draw(pt, Icon::Lock, b.center(), 12.0, p.t3);
        }
        _ => {
            let border = mix(mix(p.line2, p.t3, hover), p.acc, t);
            pt.rect(
                b,
                r,
                alpha(p.acc, t),
                Stroke::new(1.5, border),
                StrokeKind::Inside,
            );
            if state == Check::Mixed {
                pt.line_segment(
                    [b.center() - vec2(4.0, 0.0), b.center() + vec2(4.0, 0.0)],
                    Stroke::new(2.0, p.acc_t),
                );
            } else if t > 0.0 {
                // The check stroke is drawn progressively (0 → 1).
                let a = b.center() + vec2(-4.0, 0.5);
                let m = b.center() + vec2(-1.2, 3.2);
                let e = b.center() + vec2(4.2, -3.0);
                let first = (t * 2.0).min(1.0);
                let second = (t * 2.0 - 1.0).max(0.0);
                let mut pts = vec![a, a + (m - a) * first];
                if second > 0.0 {
                    pts.push(m + (e - m) * second);
                }
                pt.add(Shape::line(pts, Stroke::new(2.0, p.acc_t)));
            }
        }
    }
    focus_ring(ui, p, &resp, b, theme::R_CHECK);
    if sense == Sense::click() {
        pointer(&resp);
    }
    resp.clicked()
}

pub fn toggle(ui: &mut Ui, p: &Pal, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = {
        let v = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
        if theme::reduce_motion() {
            f32::from(u8::from(*on))
        } else {
            v
        }
    };
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(10),
        mix(p.bg3, p.acc, t),
        Stroke::new(1.0, mix(p.line2, p.acc, t)),
        StrokeKind::Inside,
    );
    let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    pt.circle_filled(pos2(x, rect.center().y), 7.0, mix(p.t2, p.acc_t, t));
    focus_ring(ui, p, &resp, rect, 10);
    pointer(&resp);
    resp
}

/// A labelled switch row: title, optional hint, switch on the right.
pub fn switch_row(ui: &mut Ui, p: &Pal, title: &str, hint: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(semi(title, 13.0, p.t1));
            if !hint.is_empty() {
                ui.label(text(hint, 12.0, p.t3));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = toggle(ui, p, on).changed();
        });
    });
    changed
}

// --- trust ---------------------------------------------------------------------------------------

pub fn trust_name(l: Lang, t: Trust) -> &'static str {
    match t {
        Trust::High => l.tr("Высокий", "High"),
        Trust::Medium => l.tr("Средний", "Medium"),
        Trust::Low => l.tr("Низкий", "Low"),
    }
}

pub fn trust_hint(l: Lang, t: Trust) -> (&'static str, &'static str) {
    match t {
        Trust::High => (
            l.tr("Высокий уровень", "High level"),
            l.tr(
                "Проверенное правило. Можно удалять автоматически.",
                "A verified rule. Safe to delete automatically.",
            ),
        ),
        Trust::Medium => (
            l.tr("Средний уровень", "Medium level"),
            l.tr(
                "Нужна проверка. Удаляется только с вашего согласия, в фоне — никогда.",
                "Needs a look. Deleted only with your consent, never in the background.",
            ),
        ),
        Trust::Low => (
            l.tr("Низкий уровень", "Low level"),
            l.tr(
                "Защищённый или неизвестный файл. Не рекомендуем удалять.",
                "Protected or unknown file. We recommend keeping it.",
            ),
        ),
    }
}

/// Shape + colour: circle with a tick (high), diamond with a dot (medium), square with a lock (low).
pub fn trust_glyph(pt: &Painter, p: &Pal, c: Pos2, size: f32, t: Trust) {
    let col = p.trust_color(t);
    let r = size / 2.0;
    match t {
        Trust::High => {
            pt.circle_stroke(c, r - 0.75, Stroke::new(1.5, col));
            pt.add(Shape::line(
                vec![
                    c + vec2(-r * 0.42, 0.0),
                    c + vec2(-r * 0.1, r * 0.34),
                    c + vec2(r * 0.46, -r * 0.3),
                ],
                Stroke::new(1.5, col),
            ));
        }
        Trust::Medium => {
            let d = r;
            pt.add(Shape::closed_line(
                vec![
                    c + vec2(0.0, -d),
                    c + vec2(d, 0.0),
                    c + vec2(0.0, d),
                    c + vec2(-d, 0.0),
                ],
                Stroke::new(1.5, col),
            ));
            pt.circle_filled(c, 1.6, col);
        }
        Trust::Low => {
            let b = Rect::from_center_size(c, vec2(size - 1.5, size - 1.5));
            pt.rect_stroke(
                b,
                CornerRadius::same(2),
                Stroke::new(1.5, col),
                StrokeKind::Inside,
            );
            icons::draw(pt, Icon::Lock, c, size * 0.62, col);
        }
    }
}

/// Trust badge (glyph + label), 20 px high, with a tooltip after 400 ms.
pub fn badge(ui: &mut Ui, p: &Pal, l: Lang, t: Trust) -> Response {
    let col = p.trust_color(t);
    let name = trust_name(l, t);
    let g = ui
        .painter()
        .layout_no_wrap(name.to_owned(), FontId::new(11.5, theme::semi()), col);
    let w = 6.0 + 12.0 + 5.0 + g.size().x + 7.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    let pt = ui.painter();
    pt.rect_filled(rect, CornerRadius::same(theme::R_BADGE), alpha(col, 0.14));
    trust_glyph(pt, p, pos2(rect.left() + 12.0, rect.center().y), 11.0, t);
    pt.galley(
        pos2(rect.left() + 23.0, rect.center().y - g.size().y / 2.0),
        g,
        col,
    );
    let (title, body) = trust_hint(l, t);
    resp.on_hover_ui(|ui| {
        ui.set_max_width(240.0);
        ui.label(semi(title, 12.5, p.t1));
        ui.label(text(body, 12.0, p.t2));
    })
}

// --- progress / misc --------------------------------------------------------------------------

/// Thin bar; `frac` is eased toward its target by the caller (lerp 0.18 per frame).
pub fn progress(ui: &mut Ui, p: &Pal, frac: f32, color: Color32, height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let pt = ui.painter();
    let r = CornerRadius::same((height / 2.0) as u8);
    pt.rect_filled(rect, r, p.bg3);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2((rect.width() * f).max(height), height));
        pt.rect_filled(fill, r, color);
    }
}

/// Follows `target` with `lerp 0.18` per frame (no springs); instant under Reduce Motion.
pub fn chase(ctx: &egui::Context, id: egui::Id, target: f32) -> f32 {
    let cur: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let next = if theme::reduce_motion() {
        target
    } else {
        cur + (target - cur) * 0.18
    };
    let next = if (target - next).abs() < 0.0005 {
        target
    } else {
        next
    };
    if next != target {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, next));
    next
}

/// Segmented control; returns the index that was clicked, if any.
pub fn segmented(ui: &mut Ui, p: &Pal, options: &[&str], current: usize) -> Option<usize> {
    let mut clicked = None;
    egui::Frame::new()
        .fill(p.bg3)
        .corner_radius(CornerRadius::same(theme::R_BTN))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (i, o) in options.iter().enumerate() {
                    let on = i == current;
                    let g = ui.painter().layout_no_wrap(
                        (*o).to_owned(),
                        FontId::new(12.5, theme::semi()),
                        Color32::WHITE,
                    );
                    let (rect, r) =
                        ui.allocate_exact_size(vec2(g.size().x + 24.0, 26.0), Sense::click());
                    let t = anim(ui.ctx(), r.id, on, 0.12);
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), alpha(p.bg2, t));
                    if on {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(6),
                            Stroke::new(1.0, p.line2),
                            StrokeKind::Inside,
                        );
                    }
                    let col = mix(p.t3, p.t1, t);
                    let g = ui.painter().layout_no_wrap(
                        (*o).to_owned(),
                        FontId::new(12.5, theme::semi()),
                        col,
                    );
                    ui.painter().galley(
                        pos2(
                            rect.center().x - g.size().x / 2.0,
                            rect.center().y - g.size().y / 2.0,
                        ),
                        g,
                        col,
                    );
                    focus_ring(ui, p, &r, rect, 6);
                    pointer(&r);
                    if r.clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}

/// "number + unit" field: `[−] 14 [+]  дней`. Returns `true` when the value changed.
pub fn stepper(ui: &mut Ui, p: &Pal, value: &mut u32, min: u32, max: u32, unit: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        egui::Frame::new()
            .fill(p.bg3)
            .stroke(Stroke::new(1.0, p.line2))
            .corner_radius(CornerRadius::same(theme::R_BTN))
            .inner_margin(egui::Margin::symmetric(2, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.set_height(30.0);
                let v = &mut ui.visuals_mut().widgets;
                for wv in [&mut v.inactive, &mut v.hovered, &mut v.active] {
                    wv.bg_fill = Color32::TRANSPARENT;
                    wv.weak_bg_fill = Color32::TRANSPARENT;
                    wv.bg_stroke = Stroke::NONE;
                }
                if step_btn(ui, p, "−").clicked() && *value > min {
                    *value -= 1;
                    changed = true;
                }
                let mut v = *value;
                let r = ui.add_sized(
                    [44.0, 30.0],
                    egui::DragValue::new(&mut v).range(min..=max).speed(0.2),
                );
                if r.changed() && v != *value {
                    *value = v;
                    changed = true;
                }
                if step_btn(ui, p, "+").clicked() && *value < max {
                    *value += 1;
                    changed = true;
                }
            });
        ui.label(text(unit, 13.0, p.t2));
    });
    changed
}

fn step_btn(ui: &mut Ui, p: &Pal, s: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(26.0, 30.0), Sense::click());
    let h = anim(ui.ctx(), r.id, r.hovered(), 0.10);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        s,
        FontId::new(15.0, theme::semi()),
        mix(p.t3, p.t1, h),
    );
    pointer(&r);
    r
}

/// Hairline separator in the `line` colour.
pub fn separator(ui: &mut Ui, p: &Pal) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.line);
}

/// Single-line text field (32 px, radius 8).
pub fn field(ui: &mut Ui, p: &Pal, value: &mut String, hint: &str, width: f32) -> Response {
    egui::Frame::new()
        .fill(p.bg3)
        .stroke(Stroke::new(1.0, p.line2))
        .corner_radius(CornerRadius::same(theme::R_BTN))
        .inner_margin(egui::Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.add_sized(
                [width - 18.0, 30.0],
                egui::TextEdit::singleline(value)
                    .hint_text(RichText::new(hint).color(p.t3))
                    .frame(egui::Frame::NONE)
                    .font(FontId::monospace(12.0))
                    .align(egui::Align2::LEFT_CENTER),
            )
        })
        .inner
}
