//! Small helpers shared by the Journal, Folder rules, Automation and Settings pages:
//! ellipsised text, label/control rows, pills, plurals.

use super::theme::{self, Pal, alpha};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Painter, Pos2, Rect, Ui, pos2, vec2,
};
use eframe::epaint::text::LayoutJob;
use std::sync::Arc;

/// Width of the label column of a settings row.
pub const LABEL_W: f32 = 150.0;
/// Height of a settings row; controls are centred in it.
pub const FORM_ROW_H: f32 = 36.0;

/// One line of text cut with an ellipsis at `max_w`.
pub fn trunc(
    pt: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = max_w.max(8.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    pt.layout_job(job)
}

/// Paints `text` left-aligned and vertically centred at `left_center`, ellipsised to
/// `max_w`. Returns the width actually used.
pub fn paint_trunc(
    pt: &Painter,
    left_center: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> f32 {
    let g = trunc(pt, text, font, color, max_w);
    let w = g.size().x;
    pt.galley(
        pos2(left_center.x, left_center.y - g.size().y / 2.0),
        g,
        color,
    );
    w
}

/// Same, right-aligned at `right_center`.
pub fn paint_trunc_right(
    pt: &Painter,
    right_center: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let g = trunc(pt, text, font, color, max_w);
    pt.galley(
        pos2(
            right_center.x - g.size().x,
            right_center.y - g.size().y / 2.0,
        ),
        g,
        color,
    );
}

/// Russian plural: 1 файл, 2 файла, 5 файлов.
pub fn plural_ru(n: u64, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let (m10, m100) = (n % 10, n % 100);
    if m10 == 1 && m100 != 11 {
        one
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        few
    } else {
        many
    }
}

/// `1 204 files` / `1 204 файла` with thin-space thousands.
pub fn count(
    ru: bool,
    n: u64,
    one: (&'static str, &'static str, &'static str),
    en: (&str, &str),
) -> String {
    let num = group_digits(n);
    if ru {
        format!("{num} {}", plural_ru(n, one.0, one.1, one.2))
    } else {
        format!("{num} {}", if n == 1 { en.0 } else { en.1 })
    }
}

pub fn files(ru: bool, n: u64) -> String {
    count(ru, n, ("файл", "файла", "файлов"), ("file", "files"))
}

pub fn categories(ru: bool, n: u64) -> String {
    count(
        ru,
        n,
        ("категория", "категории", "категорий"),
        ("category", "categories"),
    )
}

pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

/// `38 с`, `4 мин 12 с`.
pub fn fmt_dur(ru: bool, ms: u64) -> String {
    let s = (ms + 500) / 1000;
    if s < 1 {
        return if ru { "< 1 с" } else { "< 1 s" }.to_owned();
    }
    let (m, s) = (s / 60, s % 60);
    match (m, ru) {
        (0, true) => format!("{s} с"),
        (0, false) => format!("{s} s"),
        (_, true) => format!("{m} мин {s} с"),
        (_, false) => format!("{m} min {s} s"),
    }
}

/// A small rounded label; returns its width. Painter-only so rows can place it freely.
pub fn paint_pill(pt: &Painter, p: &Pal, left_center: Pos2, label: &str, color: Color32) -> f32 {
    let _ = p;
    let g = pt.layout_no_wrap(label.to_owned(), FontId::new(11.5, theme::semi()), color);
    let w = g.size().x + 16.0;
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - 10.0), vec2(w, 20.0));
    pt.rect_filled(rect, CornerRadius::same(theme::R_BADGE), alpha(color, 0.14));
    pt.galley(
        pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
        g,
        color,
    );
    w
}

/// `label  ·····  control` row: fixed label column, controls centred on one baseline.
pub fn form_row(ui: &mut Ui, p: &Pal, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), FORM_ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(FORM_ROW_H);
            ui.allocate_ui_with_layout(
                vec2(LABEL_W, FORM_ROW_H),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(LABEL_W);
                    ui.label(super::widgets::text(label, 13.0, p.t2));
                },
            );
            add(ui);
        },
    );
}

/// Painter-level chevron pointing right (`open` = 0) or down (`open` = 1).
pub fn chevron(pt: &Painter, c: Pos2, open: f32, color: Color32) {
    let a = open * std::f32::consts::FRAC_PI_2;
    let rot = |v: egui::Vec2| vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos());
    let pts = [vec2(-2.5, -4.5), vec2(2.5, 0.0), vec2(-2.5, 4.5)].map(|v| c + rot(v));
    pt.add(egui::Shape::line(
        pts.to_vec(),
        egui::Stroke::new(1.6, color),
    ));
}
