//! First-run walkthrough: welcome → deletion mode → autostart → Cloud Intelligence → first scan.

use super::auto_page::radio_card;
use super::icons::{self, Icon};
use super::theme::{self, alpha};
use super::widgets::{self, Btn, Kind, button, semi, text};
use super::{App, Page};
use crate::config::{Lang, QuarantinePolicy};
use eframe::egui::{self, Align, CornerRadius, Layout, Sense, Ui, vec2};

#[derive(Default)]
pub struct Onb {
    pub step: usize,
    pub t0: f64,
}

impl App {
    pub fn onboarding_ui(&mut self, ui: &mut Ui, now: f64) {
        let p = self.p;
        let l = self.l();
        let step = self.onb.as_ref().map_or(0, |o| o.step);
        let t0 = self.onb.as_ref().map_or(0.0, |o| o.t0);
        let mut next: Option<isize> = None;
        let mut finish: Option<bool> = None;
        egui::Panel::left("onb_side")
            .exact_size(240.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg0)
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(8), p.acc);
                    icons::draw(ui.painter(), Icon::Clean, r.center(), 18.0, p.acc_t);
                    ui.label(semi("WinCleaner", 15.0, p.t1));
                });
                ui.add_space(24.0);
                let steps = [
                    (
                        l.tr("Режим удаления", "Deletion mode"),
                        l.tr("Карантин или навсегда", "Quarantine or permanent"),
                    ),
                    (
                        l.tr("Автозапуск", "Autostart"),
                        l.tr("Тихая проверка при входе", "A quiet check at sign-in"),
                    ),
                    (
                        l.tr("Базы знаний", "Knowledge bases"),
                        l.tr("Подсказки по файлам", "Hints about files"),
                    ),
                    (
                        l.tr("Первая очистка", "First cleaning"),
                        l.tr("И короткий тур", "And a short tour"),
                    ),
                ];
                for (i, (t, s)) in steps.into_iter().enumerate() {
                    let cur = step == i + 1;
                    let done = step > i + 1;
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                        let k =
                            theme::anim(ui.ctx(), egui::Id::unique(("onb_done", i)), done, 0.24);
                        ui.painter().circle(
                            r.center(),
                            11.0,
                            alpha(p.acc, k),
                            egui::Stroke::new(1.5, if cur || done { p.acc } else { p.line2 }),
                        );
                        if done {
                            icons::draw(ui.painter(), Icon::Check, r.center(), 14.0, p.acc_t);
                        } else {
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                (i + 1).to_string(),
                                egui::FontId::new(11.5, theme::semi()),
                                if cur { p.acc } else { p.t3 },
                            );
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(semi(t, 13.0, if cur { p.t1 } else { p.t2 }));
                            ui.label(text(s, 12.0, p.t3));
                        });
                    });
                    ui.add_space(10.0);
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(text(
                        l.tr(
                            "Всё можно изменить позже в «Автоматизации» и «Настройках».",
                            "You can change everything later in Automation and Settings.",
                        ),
                        12.0,
                        p.t3,
                    ));
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg1).inner_margin(egui::Margin::same(40)))
            .show(ui, |ui| {
                let k = theme::since(ui.ctx(), t0, theme::T_STEP);
                ui.set_opacity(k);
                ui.add_space(24.0 * (1.0 - k));
                ui.spacing_mut().item_spacing.y = 12.0;
                match step {
                    0 => {
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                // Drawn right-to-left, so the options are listed in reverse: "RU | EN".
                                let cur = usize::from(self.cfg.lang == Lang::Ru);
                                if let Some(i) = widgets::segmented(ui, &p, &["EN", "RU"], cur) {
                                    self.cfg.lang = if i == 1 { Lang::Ru } else { Lang::En };
                                }
                            });
                        });
                        ui.label(text(l.tr("Добро пожаловать", "Welcome"), 13.0, p.acc));
                        ui.label(semi(l.tr("Очистка Windows, которой можно доверять", "A Windows cleaner you can trust"), 26.0, p.t1));
                        ui.add_space(8.0);
                        for (ic, t, s) in [
                            (Icon::Search, l.tr("Находит лишнее", "Finds the junk"), l.tr("Кэши браузеров и приложений, временные файлы, остатки обновлений, дампы, корзину.", "Browser and app caches, temp files, update leftovers, dumps, the Recycle Bin.")),
                            (Icon::Shield, l.tr("Говорит, насколько это безопасно", "Tells you how safe it is"), l.tr("Каждая находка помечена: «Безопасно», «Проверьте» или «Защищено». Опасное скрыто.", "Every finding is labelled Safe, Review or Protected. Risky files are hidden.")),
                            (Icon::Restore, l.tr("Всё можно вернуть", "Everything can be undone"), l.tr("Удалённое хранится в карантине. Журнал помнит каждую очистку.", "Deleted files wait in quarantine. The journal remembers every cleaning.")),
                        ] {
                            ui.horizontal(|ui| {
                                icons::draw(ui.painter(), ic, ui.cursor().min + vec2(14.0, 16.0), 24.0, p.acc);
                                ui.add_space(40.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(semi(t, 14.0, p.t1));
                                    ui.label(text(s, 13.0, p.t3));
                                });
                            });
                        }
                        super::results::levels_illustration(ui, &p, l, t0);
                        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                            ui.horizontal(|ui| {
                                if button(ui, &p, l.tr("Начать настройку", "Start setup"), Kind::Primary, Btn { big: true, ..Btn::default() }).clicked() {
                                    next = Some(1);
                                }
                                if button(ui, &p, l.tr("Пропустить", "Skip"), Kind::Ghost, Btn { big: true, ..Btn::default() }).clicked() {
                                    finish = Some(false);
                                }
                            });
                            ui.label(text(l.tr("Займёт около минуты", "Takes about a minute"), 12.0, p.t3));
                        });
                    }
                    1 => {
                        ui.label(text(l.tr("Шаг 1 из 4", "Step 1 of 4"), 12.0, p.t3));
                        ui.label(semi(l.tr("Что делать с найденным?", "What to do with what is found?"), 22.0, p.t1));
                        ui.label(text(l.tr("Рекомендуем карантин: любую очистку можно отменить.", "We recommend quarantine: any cleaning can be undone."), 13.0, p.t2));
                        let q = self.cfg.quarantine;
                        if radio_card(ui, &p, q != QuarantinePolicy::Off, l.tr("В карантин (рекомендуется)", "To quarantine (recommended)"), l.tr("Файлы переносятся в защищённую папку. Место освобождается после срока.", "Files move to a protected folder. Space is freed after the period.")) {
                            self.cfg.quarantine = QuarantinePolicy::MediumAndRules;
                        }
                        if radio_card(ui, &p, q == QuarantinePolicy::Off, l.tr("Сразу навсегда", "Permanently"), l.tr("Место освобождается сразу. Вернуть нельзя.", "Space is freed at once. Cannot be undone.")) {
                            self.cfg.quarantine = QuarantinePolicy::Off;
                        }
                        if q != QuarantinePolicy::Off {
                            ui.horizontal(|ui| {
                                ui.label(text(l.tr("Срок хранения", "Keep for"), 13.0, p.t2));
                                widgets::stepper(ui, &p, &mut self.cfg.quarantine_days, 1, 365, l.tr("дней", "days"));
                            });
                        }
                        nav(ui, &p, l, &mut next, l.tr("Далее", "Next"));
                    }
                    2 => {
                        ui.label(text(l.tr("Шаг 2 из 4", "Step 2 of 4"), 12.0, p.t3));
                        ui.label(semi(l.tr("Автозапуск и стартовая проверка", "Autostart and startup check"), 22.0, p.t1));
                        ui.label(text(l.tr("Окно не открывается: приложение проверяет систему в фоне и сообщает, сколько можно освободить.", "No window opens: the app checks in the background and tells you how much can be freed."), 13.0, p.t2));
                        widgets::card(ui, &p, |ui| {
                            ui.set_width(ui.available_width());
                            widgets::switch_row(ui, &p, l.tr("Запускать вместе с Windows", "Start with Windows"), "", &mut self.cfg.run_at_startup);
                            widgets::separator(ui, &p);
                            widgets::switch_row(ui, &p, l.tr("Тихая проверка при входе", "A quiet check at sign-in"), "", &mut self.cfg.startup_scan);
                        });
                        nav(ui, &p, l, &mut next, l.tr("Далее", "Next"));
                    }
                    3 => {
                        ui.label(text(l.tr("Шаг 3 из 4", "Step 3 of 4"), 12.0, p.t3));
                        ui.label(semi(l.tr("Подсказки из списков известных файлов?", "Hints from known-file lists?"), 22.0, p.t1));
                        ui.label(text(
                            l.tr(
                                "Для больших файлов приложение сверяется со списками известных файлов: своими правилами, списком очистки Microsoft и списками сообщества. Сверка идёт на вашем компьютере; раз в сутки скачивается обновление списков. Это только подсказка — решает локальная проверка. Данные о ваших файлах никуда не отправляются.",
                                "For big files the app consults known-file lists: its own rules, Microsoft's cleanup list and community lists. Matching happens on your PC; the lists are downloaded once a day. It is only a hint — the local check always decides. Nothing about your files is sent anywhere.",
                            ),
                            13.0,
                            p.t2,
                        ));
                        let on = theme::anim(ui.ctx(), egui::Id::unique("cloud_on"), self.cfg.intel_enabled, 0.3);
                        widgets::cloud_anim(ui, &p, l, on);
                        widgets::card(ui, &p, |ui| {
                            ui.set_width(ui.available_width());
                            widgets::switch_row(ui, &p, l.tr("Использовать списки известных файлов", "Use known-file lists"), "", &mut self.cfg.intel_enabled);
                        });
                        nav(ui, &p, l, &mut next, l.tr("Далее", "Next"));
                    }
                    _ => {
                        ui.label(text(l.tr("Шаг 4 из 4 · всё готово", "Step 4 of 4 · all set"), 12.0, p.hi));
                        ui.label(semi(l.tr("Сделаем первую очистку?", "Shall we do a first cleaning?"), 22.0, p.t1));
                        ui.label(text(
                            l.tr(
                                "Быстрое сканирование диска займёт около минуты. Результаты откроются списком, где вы сами решаете, что удалить. Только чтение — удаление после вашего подтверждения.",
                                "A quick scan takes about a minute. Results open as a list where you decide what to delete. Read-only — deletion only after you confirm.",
                            ),
                            13.0,
                            p.t2,
                        ));
                        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                            ui.horizontal(|ui| {
                                if button(ui, &p, l.tr("Сканировать сейчас", "Scan now"), Kind::Primary, Btn { big: true, icon: Some(Icon::Search), ..Btn::default() }).clicked() {
                                    finish = Some(true);
                                }
                                if button(ui, &p, l.tr("Позже", "Later"), Kind::Ghost, Btn { big: true, ..Btn::default() }).clicked() {
                                    finish = Some(false);
                                }
                                if button(ui, &p, l.tr("Назад", "Back"), Kind::Ghost, Btn { big: true, ..Btn::default() }).clicked() {
                                    next = Some(-1);
                                }
                            });
                        });
                    }
                }
            });
        if let Some(d) = next
            && let Some(o) = self.onb.as_mut()
        {
            o.step = (o.step as isize + d).max(0) as usize;
            o.t0 = now;
        }
        if let Some(scan) = finish {
            self.cfg.onboarded = true;
            self.onb = None;
            self.go(Page::Clean, now);
            if scan {
                self.start_scan(now);
            } else if !self.cfg.tour_done {
                self.tour = Some(super::tour::Tour { step: 0, t0: now });
            }
        }
    }
}

fn nav(ui: &mut Ui, p: &theme::Pal, l: Lang, next: &mut Option<isize>, label: &str) {
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.horizontal(|ui| {
            if button(
                ui,
                p,
                label,
                Kind::Primary,
                Btn {
                    big: true,
                    ..Btn::default()
                },
            )
            .clicked()
            {
                *next = Some(1);
            }
            if button(
                ui,
                p,
                l.tr("Назад", "Back"),
                Kind::Ghost,
                Btn {
                    big: true,
                    ..Btn::default()
                },
            )
            .clicked()
            {
                *next = Some(-1);
            }
        });
    });
}
