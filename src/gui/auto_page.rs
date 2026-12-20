//! "Automation": what the app does by itself, and the deletion mode.

use super::App;
use super::theme::{self, alpha, mix};
use super::widgets::{self, Btn, Kind, semi, text};
use crate::config::{QuarantinePolicy, Unit};
use eframe::egui::{self, Align, CornerRadius, Layout, Sense, Stroke, StrokeKind, Ui, vec2};

/// A selectable card with a radio dot. Returns `true` when clicked.
pub fn radio_card(ui: &mut Ui, p: &theme::Pal, selected: bool, title: &str, hint: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
    let s = theme::anim(ui.ctx(), r.id, selected, 0.12);
    let h = theme::anim(ui.ctx(), r.id.with("h"), r.hovered(), 0.10);
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(theme::R_CARD),
        mix(p.bg2, p.bg3, h * 0.5),
        Stroke::new(1.0 + s, mix(p.line, p.acc, s)),
        StrokeKind::Inside,
    );
    let c = rect.left_center() + vec2(24.0, 0.0);
    pt.circle_stroke(c, 8.0, Stroke::new(1.5, mix(p.line2, p.acc, s)));
    pt.circle_filled(c, 4.0 * s, p.acc);
    pt.text(
        rect.left_center() + vec2(48.0, -9.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::new(13.0, theme::semi()),
        p.t1,
    );
    pt.text(
        rect.left_center() + vec2(48.0, 10.0),
        egui::Align2::LEFT_CENTER,
        hint,
        egui::FontId::new(12.0, egui::FontFamily::Proportional),
        p.t3,
    );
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
                    "",
                    &mut self.cfg.startup_notify,
                );
                ui.horizontal(|ui| {
                    ui.label(text(l.tr("Уведомлять, если найдено больше", "Notify if more than"), 13.0, p.t2));
                    widgets::stepper(ui, &p, &mut self.cfg.notify_threshold_mb, 1, 100_000, l.tr("МБ", "MB"));
                });
            });
            section(ui, &p, l.tr("Автоочистка по расписанию", "Scheduled cleaning"), |ui| {
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Чистить автоматически", "Clean automatically"),
                    l.tr(
                        "Только уровень «Высокий» и правила «удалять тихо». Остальное — только с вашего согласия.",
                        "Only the High level and \"delete silently\" rules. Everything else needs your consent.",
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
            section(ui, &p, l.tr("Режим удаления", "Deletion mode"), |ui| {
                let q = self.cfg.quarantine;
                if radio_card(
                    ui,
                    &p,
                    q == QuarantinePolicy::All,
                    l.tr("В карантин", "To quarantine"),
                    l.tr("Можно вернуть. Место освобождается после срока.", "Can be restored. Space is freed after the period."),
                ) {
                    self.cfg.quarantine = QuarantinePolicy::All;
                }
                if radio_card(
                    ui,
                    &p,
                    q == QuarantinePolicy::MediumAndRules,
                    l.tr("Умный режим", "Smart mode"),
                    l.tr(
                        "Кэши удаляются сразу, сомнительное и правила — в карантин.",
                        "Caches go at once; doubtful files and rules go to quarantine.",
                    ),
                ) {
                    self.cfg.quarantine = QuarantinePolicy::MediumAndRules;
                }
                if radio_card(
                    ui,
                    &p,
                    q == QuarantinePolicy::Off,
                    l.tr("Сразу навсегда", "Permanently"),
                    l.tr("Место освобождается мгновенно. Вернуть нельзя.", "Space is freed at once. Cannot be undone."),
                ) {
                    self.cfg.quarantine = QuarantinePolicy::Off;
                }
                if q != QuarantinePolicy::Off {
                    ui.horizontal(|ui| {
                        ui.label(text(l.tr("Хранить", "Keep for"), 13.0, p.t2));
                        widgets::stepper(ui, &p, &mut self.cfg.quarantine_days, 1, 365, l.tr("дней", "days"));
                    });
                }
            });
        });
        let _ = (
            alpha(p.acc, 0.1),
            Btn::default(),
            Kind::Ghost,
            Layout::top_down(Align::Min),
        );
    }
}

fn schedule_row(
    ui: &mut Ui,
    p: &theme::Pal,
    l: crate::config::Lang,
    every: &mut u32,
    unit: &mut Unit,
) {
    ui.horizontal(|ui| {
        ui.label(text(l.tr("Каждые", "Every"), 13.0, p.t2));
        widgets::stepper(ui, p, every, 1, 999, "");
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
