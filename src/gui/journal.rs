//! "Journal and quarantine": every cleaning is recorded; quarantined files can be restored.

use super::icons::Icon;
use super::theme;
use super::widgets::{self, Btn, Kind, button, mono, semi, text};
use super::{App, Msg};
use crate::config::{Config, HistoryItem};
use crate::quarantine::Quarantine;
use crate::util::{fmt_day, fmt_hm, fmt_size};
use eframe::egui::{self, Align, Align2, FontId, Layout, Sense, Ui, vec2};
use std::time::Instant;

impl App {
    pub fn page_journal(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let ru = l == crate::config::Lang::Ru;
        let batches = self.quarantine_list();
        let total: u64 = batches.iter().map(|b| b.bytes).sum();
        let files: usize = batches.iter().map(|b| b.files).sum();
        let off = crate::sys::local_offset_secs();
        let ttl = u64::from(self.cfg.quarantine_days) * 86_400;
        let next = batches.iter().map(|b| b.created_unix + ttl).min();
        let next_bytes: u64 = batches
            .iter()
            .filter(|b| Some(b.created_unix + ttl) == next)
            .map(|b| b.bytes)
            .sum();
        self.header(
            ui,
            l.tr("Журнал и карантин", "Journal and quarantine"),
            l.tr(
                "Каждая очистка записывается. Пока файлы в карантине — их можно вернуть.",
                "Every cleaning is recorded. While files are in quarantine they can be restored.",
            ),
            |_| {},
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            let avail = ui.available_width() - 2.0 * theme::GAP;
            let widths = [avail * 0.29, avail * 0.29, avail * 0.42];
            let cards = [
                (
                    l.tr("В карантине", "In quarantine"),
                    fmt_size(ru, total),
                    format!("{files} {}", l.tr("файлов", "files")),
                ),
                (
                    l.tr("Ближайшее удаление", "Next purge"),
                    next.map_or("—".to_owned(), |t| fmt_day(t, off)),
                    if next.is_some() {
                        format!(
                            "{} {}",
                            fmt_size(ru, next_bytes),
                            l.tr("освободится", "will be freed")
                        )
                    } else {
                        String::new()
                    },
                ),
            ];
            for (i, (label, big, small)) in cards.into_iter().enumerate() {
                let w = widths[i];
                ui.allocate_ui_with_layout(vec2(w, 84.0), Layout::top_down(Align::Min), |ui| {
                    widgets::card(ui, &p, |ui| {
                        ui.set_width(w - 34.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(text(label, 12.0, p.t3));
                        ui.label(mono(big, 20.0, p.t1).family(theme::semi()));
                        ui.label(text(small, 12.0, p.t3));
                    });
                });
            }
            let w = widths[2];
            ui.allocate_ui_with_layout(vec2(w, 84.0), Layout::top_down(Align::Min), |ui| {
                widgets::card(ui, &p, |ui| {
                    ui.set_width(w - 34.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(text(l.tr("Срок хранения", "Retention"), 12.0, p.t3));
                    widgets::stepper(
                        ui,
                        &p,
                        &mut self.cfg.quarantine_days,
                        1,
                        365,
                        l.tr("дней", "days"),
                    );
                });
            });
        });
        ui.add_space(theme::GAP);
        // Purge quarantine (two-step).
        let armed = self
            .set_ui
            .purge_armed
            .is_some_and(|t| t.elapsed().as_secs() < 5);
        ui.horizontal(|ui| {
            let label = if armed {
                l.tr("Точно удалить навсегда?", "Really delete for good?")
            } else {
                l.tr("Очистить карантин", "Empty quarantine")
            };
            if button(
                ui,
                &p,
                label,
                Kind::Danger,
                Btn {
                    compact: true,
                    icon: Some(Icon::Trash),
                    disabled: total == 0,
                    ..Btn::default()
                },
            )
            .clicked()
            {
                if armed {
                    let tx = self.msg_tx.clone();
                    std::thread::spawn(move || {
                        Quarantine::default_location().purge_older_than(0);
                        let _ = tx.send(Msg::Purged);
                    });
                    self.set_ui.purge_armed = None;
                } else {
                    self.set_ui.purge_armed = Some(Instant::now());
                }
            }
            ui.label(text(
                l.tr(
                    "Удалит навсегда, вернуть нельзя",
                    "Deletes for good, cannot be undone",
                ),
                12.0,
                p.t3,
            ));
        });
        ui.add_space(theme::GAP);
        // Table.
        let history: Vec<HistoryItem> = self.cfg.history.iter().rev().cloned().collect();
        if history.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(50.0);
                ui.label(semi(
                    l.tr("Журнал пуст", "The journal is empty"),
                    16.0,
                    p.t1,
                ));
                ui.label(text(
                    l.tr(
                        "Здесь появятся ваши очистки.",
                        "Your cleanings will show up here.",
                    ),
                    13.0,
                    p.t3,
                ));
            });
            return;
        }
        let day_now = (Config::now_unix() as i64 + off).div_euclid(86_400);
        let mut restore: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (hr, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                for (x, s) in [
                    (8.0, l.tr("Когда", "When")),
                    (170.0, l.tr("Источник", "Source")),
                    (340.0, l.tr("Размер", "Size")),
                    (440.0, l.tr("Статус", "Status")),
                ] {
                    ui.painter().text(
                        hr.left_center() + vec2(x, 0.0),
                        Align2::LEFT_CENTER,
                        s,
                        FontId::new(11.5, theme::semi()),
                        p.t3,
                    );
                }
                for h in history {
                    let (rect, r) = ui.allocate_exact_size(
                        vec2(ui.available_width(), theme::ROW_H),
                        Sense::hover(),
                    );
                    let hv = theme::anim(ui.ctx(), r.id, r.hovered(), 0.10);
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(theme::R_BTN),
                        theme::alpha(p.bg2, hv),
                    );
                    let when = if (h.unix as i64 + off).div_euclid(86_400) == day_now {
                        format!("{} {}", l.tr("Сегодня", "Today"), fmt_hm(h.unix, off))
                    } else {
                        format!("{} {}", fmt_day(h.unix, off), fmt_hm(h.unix, off))
                    };
                    let src = match h.source.as_str() {
                        "auto" => l.tr("Автоочистка", "Auto-clean"),
                        "rule" => l.tr("Правило", "Rule"),
                        _ => l.tr("Вручную", "Manual"),
                    };
                    let batch = batches.iter().find(|b| {
                        b.created_unix.abs_diff(h.unix) <= 1800
                            || (b.created_unix >= h.unix && b.created_unix - h.unix <= 1800)
                    });
                    let status = if h.quarantined == 0 {
                        l.tr("навсегда", "permanent").to_owned()
                    } else if batch.is_some() {
                        format!("{} {}", l.tr("до", "until"), fmt_day(h.unix + ttl, off))
                    } else {
                        l.tr("срок истёк", "expired").to_owned()
                    };
                    let c = rect.left_center();
                    let pt = ui.painter();
                    pt.text(
                        c + vec2(8.0, 0.0),
                        Align2::LEFT_CENTER,
                        when,
                        FontId::monospace(12.5),
                        p.t1,
                    );
                    pt.text(
                        c + vec2(170.0, 0.0),
                        Align2::LEFT_CENTER,
                        src,
                        FontId::new(13.0, egui::FontFamily::Proportional),
                        p.t2,
                    );
                    pt.text(
                        c + vec2(340.0, 0.0),
                        Align2::LEFT_CENTER,
                        fmt_size(l == crate::config::Lang::Ru, h.freed),
                        FontId::monospace(12.5),
                        p.t1,
                    );
                    pt.text(
                        c + vec2(440.0, 0.0),
                        Align2::LEFT_CENTER,
                        status,
                        FontId::new(12.5, egui::FontFamily::Proportional),
                        p.t3,
                    );
                    if let Some(b) = batch {
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                                rect.right_center() - vec2(130.0, 14.0),
                                vec2(124.0, 28.0),
                            )),
                            |ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button(
                                        ui,
                                        &p,
                                        l.tr("Восстановить", "Restore"),
                                        Kind::Secondary,
                                        Btn {
                                            compact: true,
                                            ..Btn::default()
                                        },
                                    )
                                    .clicked()
                                    {
                                        restore = Some(b.id.clone());
                                    }
                                });
                            },
                        );
                    }
                    widgets::separator(ui, &p);
                }
            });
        if let Some(id) = restore {
            let tx = self.msg_tx.clone();
            std::thread::spawn(move || {
                let rep = Quarantine::default_location().restore(&id);
                let _ = tx.send(Msg::Restored(id, rep.restored, rep.skipped));
            });
            self.toast(l.tr("Восстанавливаю…", "Restoring…"), now);
        }
    }
}
