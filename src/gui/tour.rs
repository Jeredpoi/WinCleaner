//! First-run guided tour: coach marks over the real UI (drives → scan → how to read and
//! select the results → what Clean does → journal and rules). Next / Back / Skip; it can
//! be replayed from Settings through [`App::restart_tour`].

use super::App;
use super::results::legend_ui;
use super::theme::{self, alpha};
use super::widgets::{self, Btn, Kind, button, semi, text};
use eframe::egui::{
    self, Align, Align2, CornerRadius, Layout, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};

#[derive(Default)]
pub struct Tour {
    pub step: usize,
    pub t0: f64,
}

struct Step {
    anchor: Option<&'static str>,
    title: &'static str,
    body: &'static str,
    legend: bool,
}

const STEPS: usize = 7;

impl App {
    fn tour_step(&self, i: usize) -> Step {
        let l = self.l();
        let days = self.cfg.quarantine_days;
        let _ = days;
        match i {
            0 => Step {
                anchor: Some("drives"),
                title: l.tr("Выберите диск", "Pick a drive"),
                body: l.tr(
                    "Здесь все ваши диски. Подписано, сколько на каждом занято и сколько свободно. Диск можно сменить и позже — прямо на экране результатов.",
                    "All your drives are here, with used and free space spelled out. You can switch drives later, even on the results screen.",
                ),
                legend: false,
            },
            1 => Step {
                anchor: Some("scope"),
                title: l.tr("Что искать", "What to look for"),
                body: l.tr(
                    "Отметьте области поиска. «Весь диск» ищет дольше, но находит крупные забытые файлы.",
                    "Tick the areas to search. “Whole drive” takes longer but finds big forgotten files.",
                ),
                legend: false,
            },
            2 => Step {
                anchor: Some("scan"),
                title: l.tr("Сканирование ничего не удаляет", "Scanning deletes nothing"),
                body: l.tr(
                    "Нажмите «Сканировать» — программа только читает диск и показывает находки. Удалить что-то можно только отдельным шагом.",
                    "Press Scan — the app only reads the drive and shows what it found. Deleting is a separate step.",
                ),
                legend: false,
            },
            3 => Step {
                anchor: None,
                title: l.tr("Три уровня: что можно удалять", "Three levels: what is safe to delete"),
                body: l.tr(
                    "У каждой находки есть метка. Её значение понятно без слов:",
                    "Every finding has a label. Here is what they mean:",
                ),
                legend: true,
            },
            4 => Step {
                anchor: None,
                title: l.tr("Как выбрать", "How to choose"),
                body: l.tr(
                    "Крупное число вверху результатов — ровно то, что будет удалено сейчас. Кнопки «Безопасное», «+ Проверьте», «Всё», «Ничего» выбирают быстро, галочки — вручную. Крупные файлы вы отмечаете сами.",
                    "The big number on top of the results is exactly what will be deleted now. The Safe / + Review / All / None buttons select quickly; ticks do it by hand. Big files are ticked by you.",
                ),
                legend: false,
            },
            5 => Step {
                anchor: Some("clean_btn"),
                title: l.tr("Что делает «Очистить»", "What “Clean” does"),
                body: l.tr(
                    "Выбранное уходит в Корзину — оттуда файлы можно вернуть. Сама Корзина Windows очищается безвозвратно, поэтому по умолчанию не отмечена.",
                    "What you select goes to the Recycle Bin, where it can be restored. The Windows Recycle Bin itself is emptied for good, so it is not ticked by default.",
                ),
                legend: false,
            },
            _ => Step {
                anchor: Some("nav_journal"),
                title: l.tr("Журнал и правила папок", "Journal and folder rules"),
                body: l.tr(
                    "В «Журнале» — каждая очистка и кнопка «Восстановить». «Правила папок» сами чистят выбранные папки, например старые записи.",
                    "The Journal lists every cleaning with a Restore button. Folder rules clean chosen folders by themselves, e.g. old recordings.",
                ),
                legend: false,
            },
        }
    }

    pub fn tour_ui(&mut self, ctx: &egui::Context, now: f64) {
        let Some(t) = self.tour.as_ref() else { return };
        let (step, t0) = (t.step, t.t0);
        let (p, l) = (self.p, self.l());
        let st = self.tour_step(step);
        let screen = ctx.content_rect();
        let target = st
            .anchor
            .and_then(|k| self.anchors.get(k).copied())
            .filter(|r| r.is_positive() && screen.contains_rect(r.shrink(1.0)));
        let k = theme::since(ctx, t0, theme::T_STEP);
        let mut action: Option<i32> = None; // -1 back, 1 next, 0 skip
        egui::Area::new(egui::Id::NULL.with("tour"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                let _ = resp;
                let pt = ui.painter();
                let dim = alpha(egui::Color32::BLACK, 0.58 * k);
                let hole = target.map(|r| r.expand(6.0));
                match hole {
                    Some(h) => {
                        pt.rect_filled(
                            Rect::from_min_max(screen.min, pos2(screen.max.x, h.top())),
                            0.0,
                            dim,
                        );
                        pt.rect_filled(
                            Rect::from_min_max(pos2(screen.min.x, h.bottom()), screen.max),
                            0.0,
                            dim,
                        );
                        pt.rect_filled(
                            Rect::from_min_max(
                                pos2(screen.min.x, h.top()),
                                pos2(h.left(), h.bottom()),
                            ),
                            0.0,
                            dim,
                        );
                        pt.rect_filled(
                            Rect::from_min_max(
                                pos2(h.right(), h.top()),
                                pos2(screen.max.x, h.bottom()),
                            ),
                            0.0,
                            dim,
                        );
                        let pulse = if theme::reduce_motion() {
                            0.0
                        } else {
                            ((now * 2.4).sin() as f32 * 0.5 + 0.5) * 3.0
                        };
                        pt.rect_stroke(
                            h.expand(pulse * 0.4),
                            CornerRadius::same(10),
                            Stroke::new(2.0, alpha(p.acc, k)),
                            StrokeKind::Outside,
                        );
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(33));
                    }
                    None => {
                        pt.rect_filled(screen, 0.0, dim);
                    }
                }
                // Card position: beside the target, otherwise centred.
                let w = 380.0f32.min(screen.width() - 32.0);
                let est_h = if st.legend { 330.0 } else { 220.0 };
                let slide = 12.0 * (1.0 - k);
                let pos = match hole {
                    Some(h) if h.left() < 230.0 && h.width() < 240.0 => pos2(
                        h.right() + 16.0,
                        (h.center().y - 60.0).max(screen.top() + 16.0),
                    ),
                    Some(h) if h.bottom() + est_h + 24.0 < screen.bottom() => {
                        pos2(h.left().max(screen.left() + 16.0), h.bottom() + 16.0)
                    }
                    Some(h) => pos2(
                        h.right().min(screen.right() - 16.0) - w,
                        (h.top() - est_h - 16.0).max(screen.top() + 16.0),
                    ),
                    None => pos2(screen.center().x - w / 2.0, screen.center().y - est_h / 2.0),
                };
                let pos = pos2(
                    pos.x.clamp(
                        screen.left() + 16.0,
                        (screen.right() - w - 16.0).max(screen.left() + 16.0),
                    ),
                    pos.y + slide,
                );
                let area = egui::Area::new(egui::Id::NULL.with("tour_card"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(pos);
                area.show(ctx, |ui| {
                    ui.set_opacity(k);
                    egui::Frame::new()
                        .fill(p.bg2)
                        .stroke(Stroke::new(1.0, p.line2))
                        .corner_radius(CornerRadius::same(theme::R_MODAL))
                        .inner_margin(egui::Margin::same(18))
                        .show(ui, |ui| {
                            ui.set_width(w - 36.0);
                            ui.spacing_mut().item_spacing.y = 6.0;
                            ui.label(text(
                                format!(
                                    "{} {} {}",
                                    l.tr("Шаг", "Step"),
                                    step + 1,
                                    format_args!("{} {STEPS}", l.tr("из", "of"))
                                ),
                                11.5,
                                p.acc,
                            ));
                            ui.label(semi(st.title, 16.0, p.t1));
                            ui.label(text(st.body, 13.0, p.t2));
                            if st.legend {
                                ui.add_space(4.0);
                                legend_ui(ui, &p, l);
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                // Progress dots.
                                for i in 0..STEPS {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(10.0, 12.0), Sense::hover());
                                    ui.painter().circle_filled(
                                        r.center(),
                                        if i == step { 3.5 } else { 2.5 },
                                        if i == step { p.acc } else { p.line2 },
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let last = step + 1 == STEPS;
                                    if button(
                                        ui,
                                        &p,
                                        if last {
                                            l.tr("Готово", "Done")
                                        } else {
                                            l.tr("Далее", "Next")
                                        },
                                        Kind::Primary,
                                        Btn::default(),
                                    )
                                    .clicked()
                                    {
                                        action = Some(1);
                                    }
                                    if step > 0
                                        && button(
                                            ui,
                                            &p,
                                            l.tr("Назад", "Back"),
                                            Kind::Ghost,
                                            Btn::default(),
                                        )
                                        .clicked()
                                    {
                                        action = Some(-1);
                                    }
                                    if !last
                                        && button(
                                            ui,
                                            &p,
                                            l.tr("Пропустить", "Skip"),
                                            Kind::Ghost,
                                            Btn::default(),
                                        )
                                        .clicked()
                                    {
                                        action = Some(0);
                                    }
                                });
                            });
                        });
                });
                let _ = Align2::CENTER_CENTER;
                let _ = widgets::separator;
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Some(0);
        }
        match action {
            Some(0) => self.end_tour(),
            Some(d) => {
                let next = step as i32 + d;
                if next >= STEPS as i32 {
                    self.end_tour();
                } else if let Some(t) = self.tour.as_mut() {
                    t.step = next.max(0) as usize;
                    t.t0 = now;
                }
            }
            None => {}
        }
    }

    fn end_tour(&mut self) {
        self.tour = None;
        self.cfg.tour_done = true;
    }
}
