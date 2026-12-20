//! "Automation" page: startup scan, notifications, scheduled cleaning, reminders.

use super::{App, theme, widgets};
use crate::config::{Schedule, Unit};
use eframe::egui::{self, Color32, RichText, Ui};

fn schedule_row(
    ui: &mut Ui,
    s: &mut Schedule,
    every: &str,
    units: [&str; 3],
    acc: (Color32, Color32),
) {
    let id = ui.scope_id().with("sched");
    ui.add_enabled_ui(s.enabled, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(every).color(theme::MUTED));
            let max = match s.unit {
                Unit::Minutes => 59,
                Unit::Hours => 23,
                Unit::Days => 365,
            };
            ui.add(
                egui::DragValue::new(&mut s.every)
                    .range(if s.unit == Unit::Minutes { 15 } else { 1 }..=max)
                    .speed(0.2),
            );
            egui::ComboBox::from_id_salt(id)
                .selected_text(units[s.unit as usize])
                .width(110.0)
                .show_ui(ui, |ui| {
                    for (i, u) in [Unit::Minutes, Unit::Hours, Unit::Days]
                        .into_iter()
                        .enumerate()
                    {
                        if ui.selectable_value(&mut s.unit, u, units[i]).clicked() {
                            s.every = s.every.clamp(
                                if u == Unit::Minutes { 15 } else { 1 },
                                match u {
                                    Unit::Minutes => 59,
                                    Unit::Hours => 23,
                                    Unit::Days => 365,
                                },
                            );
                        }
                    }
                });
        });
    });
    let _ = acc;
}

fn setting(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    acc: (Color32, Color32),
    on: &mut bool,
    extra: impl FnOnce(&mut Ui),
) {
    widgets::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(16.5).strong());
                ui.label(RichText::new(desc).size(13.0).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::toggle(ui, on, acc);
            });
        });
        extra(ui);
    });
}

impl App {
    pub(super) fn page_automation(&mut self, ui: &mut Ui) {
        let acc = self.accent();
        let lang = self.lang();
        let tr = |k: &'static str| crate::i18n::t(lang, k).to_owned();
        ui.label(RichText::new(tr("auto.title")).size(30.0).strong());
        ui.label(RichText::new(tr("auto.sub")).size(14.5).color(theme::MUTED));
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let cfg = &mut self.cfg;
                let mut startup = cfg.run_at_startup;
                setting(
                    ui,
                    &tr("auto.startup"),
                    &tr("auto.startup_d"),
                    acc,
                    &mut startup,
                    |ui| {
                        if cfg.run_at_startup {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                widgets::toggle(ui, &mut cfg.startup_scan, acc);
                                ui.label(crate::i18n::t(lang, "auto.startup_d"));
                            });
                            ui.horizontal(|ui| {
                                widgets::toggle(ui, &mut cfg.startup_notify, acc);
                                ui.label(crate::i18n::t(lang, "auto.notify"));
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(crate::i18n::t(lang, "auto.threshold"))
                                        .color(theme::MUTED),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut cfg.notify_threshold_mb)
                                        .range(0..=100_000)
                                        .suffix(" MB")
                                        .speed(5.0),
                                );
                            });
                        }
                    },
                );
                cfg.run_at_startup = startup;
                let units = [
                    crate::i18n::t(lang, "unit.Minutes"),
                    crate::i18n::t(lang, "unit.Hours"),
                    crate::i18n::t(lang, "unit.Days"),
                ];
                let every = tr("auto.every");
                let mut on = cfg.auto_clean.enabled;
                setting(
                    ui,
                    &tr("auto.autoclean"),
                    &tr("auto.autoclean_d"),
                    acc,
                    &mut on,
                    |ui| {
                        ui.add_space(4.0);
                        schedule_row(ui, &mut cfg.auto_clean, &every, units, acc);
                    },
                );
                cfg.auto_clean.enabled = on;
                let mut on = cfg.reminder.enabled;
                setting(
                    ui,
                    &tr("auto.remind"),
                    &tr("auto.remind_d"),
                    acc,
                    &mut on,
                    |ui| {
                        ui.add_space(4.0);
                        schedule_row(ui, &mut cfg.reminder, &every, units, acc);
                    },
                );
                cfg.reminder.enabled = on;
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr("auto.note"))
                        .size(12.5)
                        .color(theme::MUTED),
                );
            });
    }
}
