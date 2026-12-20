//! "Automation": what the app does by itself, and the deletion mode.

#[path = "pages_widgets.rs"]
pub mod pages_widgets;

use super::App;
use super::theme::{self, mix};
use super::widgets::{self, semi, text};
use crate::config::{QuarantinePolicy, Unit};
use eframe::egui::{self, CornerRadius, Sense, Stroke, StrokeKind, Ui, vec2};
use pages_widgets as pw;

/// A selectable card with a radio dot. Returns `true` when clicked. The hint wraps to
/// two lines and is cut with an ellipsis after that, so long translations never overflow.
pub fn radio_card(ui: &mut Ui, p: &theme::Pal, selected: bool, title: &str, hint: &str) -> bool {
    let w = ui.available_width();
    let text_w = (w - 48.0 - 16.0).max(40.0);
    let mut job = egui::text::LayoutJob::simple(
        hint.to_owned(),
        egui::FontId::new(12.0, egui::FontFamily::Proportional),
        p.t3,
        text_w,
    );
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let hint_g = ui.painter().layout_job(job);
    let h = (14.0 + 18.0 + hint_g.size().y + 14.0).max(56.0);
    let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let s = theme::anim(ui.ctx(), r.id, selected, 0.12);
    let hv = theme::anim(ui.ctx(), r.id.with("h"), r.hovered(), 0.10);
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(theme::R_CARD),
        mix(p.bg2, p.bg3, hv * 0.5),
        Stroke::new(1.0 + s, mix(p.line, p.acc, s)),
        StrokeKind::Inside,
    );
    let c = rect.left_center() + vec2(24.0, 0.0);
    pt.circle_stroke(c, 8.0, Stroke::new(1.5, mix(p.line2, p.acc, s)));
    pt.circle_filled(c, 4.0 * s, p.acc);
    let top = rect.top() + 14.0;
    pt.text(
        egui::pos2(rect.left() + 48.0, top),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::new(13.0, theme::semi()),
        p.t1,
    );
    pt.galley(egui::pos2(rect.left() + 48.0, top + 20.0), hint_g, p.t3);
    widgets::focus_ring(ui, p, &r, rect, theme::R_CARD);
    widgets::pointer(&r);
    r.clicked()
}

pub fn section(ui: &mut Ui, p: &theme::Pal, title: &str, add: impl FnOnce(&mut Ui)) {
    widgets::card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.label(semi(title, 14.0, p.t1));
        add(ui);
    });
    ui.add_space(theme::GAP);
}

impl App {
    pub fn page_auto(&mut self, ui: &mut Ui) {
        let (p, l) = (self.p, self.l());
        self.header(
            ui,
            l.tr("Автоматизация", "Automation"),
            l.tr(
                "Что приложение делает само — и только то, что вы разрешили.",
                "What the app does on its own — and only what you allowed.",
            ),
            |_| {},
        );
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            section(ui, &p, l.tr("Запуск", "Startup"), |ui| {
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Запускать вместе с Windows", "Start with Windows"),
                    l.tr("Окно не открывается — проверка идёт в фоне", "No window opens — the check runs in the background"),
                    &mut self.cfg.run_at_startup,
                );
                widgets::separator(ui, &p);
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Стартовое сканирование", "Startup scan"),
                    l.tr("Тихая проверка при каждом входе", "A quiet check at every sign-in"),
                    &mut self.cfg.startup_scan,
                );
                widgets::separator(ui, &p);
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Уведомлять о находках", "Notify about findings"),
                    l.tr("Сообщение Windows, если проверка нашла что почистить", "A Windows notification when the check finds something"),
                    &mut self.cfg.startup_notify,
                );
                pw::form_row(ui, &p, l.tr("Порог уведомления", "Notify above"), |ui| {
                    widgets::stepper(ui, &p, &mut self.cfg.notify_threshold_mb, 1, 100_000, l.tr("МБ", "MB"));
                });
            });
            section(ui, &p, l.tr("Автоочистка по расписанию", "Scheduled cleaning"), |ui| {
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Чистить автоматически", "Clean automatically"),
                    l.tr(
                        "Трогает только безопасное (уровень «Высокий») и правила папок с пометкой «удалять автоматически». Всё остальное — только с вашего согласия.",
                        "Only touches safe items (the High level) and folder rules set to \"delete automatically\". Everything else needs your consent.",
                    ),
                    &mut self.cfg.auto_clean.enabled,
                );
                schedule_row(ui, &p, l, &mut self.cfg.auto_clean.every, &mut self.cfg.auto_clean.unit);
            });
            section(ui, &p, l.tr("Напоминания", "Reminders"), |ui| {
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Напоминать об очистке", "Remind me to clean"),
                    l.tr("Уведомление без звука", "A silent notification"),
                    &mut self.cfg.reminder.enabled,
                );
                schedule_row(ui, &p, l, &mut self.cfg.reminder.every, &mut self.cfg.reminder.unit);
            });
            section(ui, &p, l.tr("Что делать с удаляемым", "What happens to removed files"), |ui| {
                ui.label(text(
                    l.tr(
                        "Действует везде: при ручной очистке, в правилах папок и в автоочистке.",
                        "Applies everywhere: manual cleaning, folder rules and scheduled cleaning.",
                    ),
                    12.0,
                    p.t3,
                ));
                let recycle = self.cfg.quarantine.is_recycle();
                if radio_card(
                    ui,
                    &p,
                    recycle,
                    l.tr("Удалять в Корзину (рекомендуется)", "Delete to the Recycle Bin (recommended)"),
                    l.tr(
                        "Файлы можно вернуть из Корзины в Проводнике. Временные кэши Windows и браузеров стираются сразу — они пересоздаются сами.",
                        "You can restore files from the Recycle Bin in Explorer. Temporary Windows and browser caches are erased at once — they rebuild themselves.",
                    ),
                ) {
                    self.cfg.quarantine = QuarantinePolicy::MediumAndRules;
                }
                if radio_card(
                    ui,
                    &p,
                    !recycle,
                    l.tr("Удалять навсегда", "Delete permanently"),
                    l.tr(
                        "Место освобождается сразу. Вернуть файлы нельзя.",
                        "Space is freed immediately. Files cannot be brought back.",
                    ),
                ) {
                    self.cfg.quarantine = QuarantinePolicy::Off;
                }
            });
            ui.add_space(theme::PAD);
        });
    }
}

fn schedule_row(
    ui: &mut Ui,
    p: &theme::Pal,
    l: crate::config::Lang,
    every: &mut u32,
    unit: &mut Unit,
) {
    pw::form_row(ui, p, l.tr("Каждые", "Every"), |ui| {
        widgets::stepper(ui, p, every, 1, 999, "");
        ui.add_space(8.0);
        let cur = match unit {
            Unit::Minutes | Unit::Hours => 0,
            Unit::Days => 1,
        };
        if let Some(i) =
            widgets::segmented(ui, p, &[l.tr("Часы", "Hours"), l.tr("Дни", "Days")], cur)
        {
            *unit = if i == 0 { Unit::Hours } else { Unit::Days };
        }
    });
}
