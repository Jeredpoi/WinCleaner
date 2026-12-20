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
        theme::T_HOVER,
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
    let (bg, fg, stroke) = if o.disabled {
        match kind {
            Kind::Primary => (p.bg3, p.t3, Stroke::new(1.0, p.line)),
            _ => (alpha(bg, 0.5), alpha(fg, 0.5), stroke),
        }
    } else {
        (bg, fg, stroke)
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
    let h = anim(ui.ctx(), resp.id.with("h"), resp.hovered(), theme::T_HOVER);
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
    let t = anim(ui.ctx(), resp.id.with("on"), on, theme::T_TOGGLE);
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
        let v = ui
            .ctx()
            .animate_bool_with_time(resp.id, *on, theme::T_TOGGLE);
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

/// A labelled switch row: title, optional hint, switch on the right. The label is
/// centred on the switch when there is no hint.
pub fn switch_row(ui: &mut Ui, p: &Pal, title: &str, hint: &str, on: &mut bool) -> bool {
    let mut changed = false;
    let h = if hint.is_empty() { 28.0 } else { 40.0 };
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(w, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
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
        },
    );
    changed
}

// --- trust ---------------------------------------------------------------------------------------

/// Plain-language name of a trust level (what a normal person understands).
pub fn trust_name(l: Lang, t: Trust) -> &'static str {
    match t {
        Trust::High => l.tr("Безопасно", "Safe"),
        Trust::Medium => l.tr("Проверьте", "Review"),
        Trust::Low => l.tr("Защищено", "Protected"),
    }
}

/// The technical word for the level, kept as a secondary hint in tooltips.
pub fn trust_level_word(l: Lang, t: Trust) -> &'static str {
    match t {
        Trust::High => l.tr("Высокий уровень доверия", "High trust level"),
        Trust::Medium => l.tr("Средний уровень доверия", "Medium trust level"),
        Trust::Low => l.tr("Низкий уровень доверия", "Low trust level"),
    }
}

/// One line: what it means.
pub fn trust_meaning(l: Lang, t: Trust) -> &'static str {
    match t {
        Trust::High => l.tr(
            "Windows и программы создадут это заново сами. Удалять можно спокойно.",
            "Windows and apps recreate this on their own. Safe to delete.",
        ),
        Trust::Medium => l.tr(
            "Скорее всего лишнее, но вы могли этим пользоваться. Посмотрите, что внутри.",
            "Probably not needed, but you may use it. Take a look first.",
        ),
        Trust::Low => l.tr(
            "Может сломать систему или программы. Мы это не показываем и не удаляем.",
            "Could break Windows or apps. We never show or delete these.",
        ),
    }
}

/// What the app does with it by default.
pub fn trust_default(l: Lang, t: Trust) -> &'static str {
    match t {
        Trust::High => l.tr("Галочка стоит сама", "Ticked for you"),
        Trust::Medium => l.tr("Галочку ставите вы", "You tick it yourself"),
        Trust::Low => l.tr("Выбрать нельзя", "Cannot be selected"),
    }
}

#[allow(dead_code)]
pub fn trust_hint(l: Lang, t: Trust) -> (&'static str, &'static str) {
    (trust_name(l, t), trust_meaning(l, t))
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
    badge_ex(ui, p, l, t, false)
}

/// Width of [`badge`] for the given level (so rows can reserve room for it).
pub fn badge_width(ui: &Ui, l: Lang, t: Trust, icon_only: bool) -> f32 {
    if icon_only {
        return 24.0;
    }
    let g = ui.painter().layout_no_wrap(
        trust_name(l, t).to_owned(),
        FontId::new(11.5, theme::semi()),
        Color32::WHITE,
    );
    6.0 + 12.0 + 5.0 + g.size().x + 7.0
}

pub fn badge_ex(ui: &mut Ui, p: &Pal, l: Lang, t: Trust, icon_only: bool) -> Response {
    let col = p.trust_color(t);
    let name = trust_name(l, t);
    let g = ui
        .painter()
        .layout_no_wrap(name.to_owned(), FontId::new(11.5, theme::semi()), col);
    let w = badge_width(ui, l, t, icon_only);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    let pt = ui.painter();
    pt.rect_filled(rect, CornerRadius::same(theme::R_BADGE), alpha(col, 0.14));
    if icon_only {
        trust_glyph(pt, p, rect.center(), 11.0, t);
    } else {
        trust_glyph(pt, p, pos2(rect.left() + 12.0, rect.center().y), 11.0, t);
        pt.galley(
            pos2(rect.left() + 23.0, rect.center().y - g.size().y / 2.0),
            g,
            col,
        );
    }
    resp.on_hover_ui(|ui| {
        ui.set_max_width(260.0);
        ui.label(semi(name, 12.5, p.t1));
        ui.label(text(trust_meaning(l, t), 12.0, p.t2));
        ui.label(text(trust_level_word(l, t), 11.5, p.t3));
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

/// Follows `target` exponentially with time constant `tau` seconds (frame-rate
/// independent); instant under Reduce Motion.
pub fn follow(ctx: &egui::Context, id: egui::Id, target: f32, tau: f32) -> f32 {
    let cur: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(target);
    let dt = ctx.input(|i| i.stable_dt).min(0.1);
    let next = if theme::reduce_motion() {
        target
    } else {
        cur + (target - cur) * (1.0 - (-dt / tau.max(0.001)).exp())
    };
    let next = if (target - next).abs() < target.abs().max(1.0) * 0.0005 {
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

/// Progress bars: like [`follow`] with a fixed 0.18 s time constant, starting at 0.
pub fn chase(ctx: &egui::Context, id: egui::Id, target: f32) -> f32 {
    let has: Option<f32> = ctx.data(|d| d.get_temp(id));
    if has.is_none() {
        ctx.data_mut(|d| d.insert_temp(id, 0.0f32));
    }
    follow(ctx, id, target, 0.18)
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
                    let t = anim(ui.ctx(), r.id, on, theme::T_CHIP);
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

// --- chips, spinners, rings, skeletons -----------------------------------------------------

/// Cuts `s` to `max_w` px with a trailing ellipsis.
pub fn ellipsize(ui: &Ui, s: &str, font: &FontId, max_w: f32) -> String {
    let w = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if w(s) <= max_w {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let t: String = chars[..mid].iter().collect::<String>() + "…";
        if w(&t) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_owned() + "…"
}

/// Cuts the middle of a path: `C:\Users\…\Cache`.
pub fn ellipsize_middle(ui: &Ui, s: &str, font: &FontId, max_w: f32) -> String {
    let w = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if w(s) <= max_w {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut keep = n;
    while keep > 4 {
        keep -= 1;
        let head = keep / 2;
        let tail = keep - head;
        let t: String = chars[..head].iter().collect::<String>()
            + "…"
            + &chars[n - tail..].iter().collect::<String>();
        if w(&t) <= max_w {
            return t;
        }
    }
    "…".to_owned()
}

/// Filter chip: label plus a small count. Returns the response (click to select).
pub fn chip(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    count: Option<usize>,
    on: bool,
    dot: Option<Color32>,
) -> Response {
    let (rect, r) = chip_alloc(ui, label, count, dot.is_some());
    chip_paint(ui, p, &r, rect, label, count, on, dot);
    r
}

fn chip_font() -> FontId {
    FontId::new(12.0, theme::semi())
}

pub fn chip_width(ui: &Ui, label: &str, count: Option<usize>, dot: bool) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), chip_font(), Color32::WHITE);
    let c = count.map_or(0.0, |n| {
        ui.painter()
            .layout_no_wrap(
                n.to_string(),
                FontId::new(11.5, egui::FontFamily::Proportional),
                Color32::WHITE,
            )
            .size()
            .x
            + 6.0
    });
    g.size().x + c + 24.0 + if dot { 14.0 } else { 0.0 }
}

fn chip_alloc(ui: &mut Ui, label: &str, count: Option<usize>, dot: bool) -> (Rect, Response) {
    ui.allocate_exact_size(
        vec2(chip_width(ui, label, count, dot), 28.0),
        Sense::click(),
    )
}

#[allow(clippy::too_many_arguments)]
fn chip_paint(
    ui: &Ui,
    p: &Pal,
    r: &Response,
    rect: Rect,
    label: &str,
    count: Option<usize>,
    on: bool,
    dot: Option<Color32>,
) {
    let a = anim(ui.ctx(), r.id, on, theme::T_CHIP);
    let h = anim(ui.ctx(), r.id.with("h"), r.hovered(), theme::T_HOVER);
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(14),
        mix(alpha(p.bg3, h * 0.7), alpha(p.acc, 0.16), a),
        Stroke::new(1.0, mix(p.line2, p.acc, a)),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + 12.0;
    if let Some(c) = dot {
        pt.circle_filled(pos2(x + 3.0, rect.center().y), 3.5, c);
        x += 14.0;
    }
    let col = mix(p.t2, p.t1, a.max(h * 0.6));
    let g = pt.layout_no_wrap(label.to_owned(), chip_font(), col);
    let gw = g.size().x;
    pt.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, col);
    if let Some(n) = count {
        pt.text(
            pos2(x + gw + 6.0, rect.center().y),
            Align2::LEFT_CENTER,
            n.to_string(),
            FontId::new(11.5, egui::FontFamily::Proportional),
            p.t3,
        );
    }
    focus_ring(ui, p, r, rect, 14);
    pointer(r);
}

pub fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() * r) / 3.0).ceil().max(4.0) as usize;
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

/// Small rotating arc (a "working" indicator).
pub fn spinner(pt: &Painter, ctx: &egui::Context, c: Pos2, size: f32, color: Color32) {
    let t = ctx.input(|i| i.time) as f32;
    let a0 = t * std::f32::consts::TAU / 0.9;
    pt.add(Shape::line(
        arc_points(c, size / 2.0 - 1.0, a0, a0 + std::f32::consts::PI * 1.5),
        Stroke::new(1.8, color),
    ));
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
}

/// Progress ring: track, arc for `frac` and (while unfinished) a small chasing highlight.
pub fn ring(ui: &Ui, p: &Pal, c: Pos2, radius: f32, width: f32, frac: f32, working: bool) {
    let pt = ui.painter();
    let tau = std::f32::consts::TAU;
    pt.circle_stroke(c, radius, Stroke::new(width, p.bg3));
    let start = -std::f32::consts::FRAC_PI_2;
    let f = frac.clamp(0.0, 1.0);
    if f > 0.002 {
        pt.add(Shape::line(
            arc_points(c, radius, start, start + tau * f),
            Stroke::new(width, p.acc),
        ));
    }
    if working && !theme::reduce_motion() {
        let t = ui.ctx().input(|i| i.time) as f32;
        let a0 = start + t * tau / 1.6;
        pt.add(Shape::line(
            arc_points(c, radius, a0, a0 + 0.55),
            Stroke::new(width, alpha(mix(p.acc, Color32::WHITE, 0.55), 0.55)),
        ));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
}

/// Grey placeholder bar with a light sweep (loading state).
pub fn skeleton(ui: &mut Ui, p: &Pal, w: f32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    skeleton_at(ui, p, rect);
}

pub fn skeleton_at(ui: &Ui, p: &Pal, rect: Rect) {
    let pt = ui.painter();
    pt.rect_filled(rect, CornerRadius::same(6), p.bg3);
    if !theme::reduce_motion() {
        let t = ui.ctx().input(|i| i.time) as f32 % 1.2 / 1.2;
        let x = egui::lerp(rect.left() - 60.0..=rect.right(), t);
        let sweep = Rect::from_min_max(
            pos2(x.max(rect.left()), rect.top()),
            pos2((x + 60.0).min(rect.right()), rect.bottom()),
        );
        if sweep.width() > 0.0 {
            pt.rect_filled(sweep, CornerRadius::same(6), alpha(p.t1, 0.05));
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// "Your PC asks the knowledge base about a checksum" illustration: PC → cloud, a dashed
/// line marching right, little packets flying over it, three LEDs blinking on the cloud.
/// `on` is 0..1 (animated by the caller): when off, everything calms down to a solid line.
pub fn cloud_anim(ui: &mut Ui, p: &Pal, l: Lang, on: f32) {
    let w = ui.available_width().min(520.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 132.0), Sense::hover());
    let now = ui.ctx().input(|i| i.time) as f32;
    let still = theme::reduce_motion();
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(theme::R_CARD),
        p.bg2,
        Stroke::new(1.0, p.line),
        StrokeKind::Inside,
    );
    let cy = rect.center().y + 6.0;
    let pc = pos2(rect.left() + 64.0, cy);
    let cloud = pos2(rect.right() - 64.0, cy);
    icons::draw(pt, Icon::System, pc, 44.0, mix(p.t3, p.t1, on));
    icons::draw(pt, Icon::Cloud, cloud, 52.0, mix(p.t3, p.hi, on));
    pt.text(
        pc + vec2(0.0, 34.0),
        Align2::CENTER_CENTER,
        l.tr("Ваш ПК", "Your PC"),
        FontId::new(11.5, egui::FontFamily::Proportional),
        p.t3,
    );
    pt.text(
        cloud + vec2(0.0, 34.0),
        Align2::CENTER_CENTER,
        l.tr("База знаний", "Knowledge base"),
        FontId::new(11.5, egui::FontFamily::Proportional),
        p.t3,
    );
    // The wire.
    let (x0, x1) = (pc.x + 36.0, cloud.x - 40.0);
    let off = if still { 0.0 } else { now * 40.0 };
    let line = [pos2(x0, cy), pos2(x1, cy)];
    let col = mix(p.t3, p.acc, on);
    if on > 0.05 {
        for s in Shape::dashed_line_with_offset(
            &line,
            Stroke::new(1.5, alpha(col, 0.35 + 0.65 * on)),
            &[6.0],
            &[6.0],
            off,
        ) {
            pt.add(s);
        }
    } else {
        pt.line_segment(line, Stroke::new(1.5, alpha(p.t3, 0.6)));
    }
    // Packets: two pills per 1.1 s loop, offset by half a loop.
    if on > 0.02 {
        for (k, label) in [(0.0f32, "sha256"), (0.5, l.tr("имя", "name"))] {
            let ph = if still {
                0.3 + 0.4 * k
            } else {
                ((now / 1.1) + k).fract()
            };
            let x = egui::lerp(x0..=x1, ph);
            let fade = (ph * 6.0).min(1.0).min(((1.0 - ph) * 6.0).min(1.0)) * on;
            let g = pt.layout_no_wrap(label.to_owned(), FontId::monospace(10.5), alpha(p.t1, fade));
            let r = Rect::from_center_size(pos2(x, cy - 14.0), g.size() + vec2(12.0, 6.0));
            pt.rect(
                r,
                CornerRadius::same(7),
                alpha(p.acc, 0.22 * fade),
                Stroke::new(1.0, alpha(p.acc, 0.7 * fade)),
                StrokeKind::Inside,
            );
            pt.galley(r.center() - g.size() / 2.0, g, alpha(p.t1, fade));
        }
    }
    // LEDs on the cloud: alpha .2 ↔ 1 over 1.2 s, each 0.3 s later than the previous.
    for i in 0..3 {
        let ph = if still {
            1.0
        } else {
            ((now - 0.3 * i as f32) / 1.2 * std::f32::consts::TAU).sin() * 0.5 + 0.5
        };
        let a = (0.2 + 0.8 * ph) * on + 0.15 * (1.0 - on);
        let c = pos2(cloud.x - 10.0 + 10.0 * i as f32, cloud.y - 38.0);
        pt.circle_filled(c, 3.0, alpha(mix(p.t3, p.hi, on), a));
    }
    if !still {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
}
