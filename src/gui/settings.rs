//! "Settings" and "About" pages.

use super::{App, theme, widgets};
use crate::config::Lang;
use crate::i18n::{cat_desc, cat_name};
use crate::rules;
use eframe::egui::{
    self, Align2, CornerRadius, FontId, RichText, Sense, Stroke, StrokeKind, Ui, vec2,
};

impl App {
    pub(super) fn page_settings(&mut self, ui: &mut Ui) {
        let acc = self.accent();
        let lang = self.lang();
        ui.label(RichText::new(self.tr("set.title")).size(30.0).strong());
        ui.label(
            RichText::new(self.tr("set.sub"))
                .size(14.5)
                .color(theme::MUTED),
        );
        ui.add_space(10.0);
        let title_lang = self.tr("set.lang").to_owned();
        let title_accent = self.tr("set.accent").to_owned();
        let title_age = self.tr("set.age").to_owned();
        let desc_age = self.tr("set.age_d").to_owned();
        let hours = self.tr("set.hours").to_owned();
        let title_cats = self.tr("set.cats").to_owned();
        let desc_cats = self.tr("set.cats_d").to_owned();
        let reset = self.tr("set.reset").to_owned();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                widgets::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title_lang).size(16.5).strong());
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.cfg.lang, Lang::En, "English");
                        ui.selectable_value(&mut self.cfg.lang, Lang::Ru, "Русский");
                    });
                });
                widgets::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title_accent).size(16.5).strong());
                    ui.horizontal(|ui| {
                        for (i, (_, a, b)) in theme::ACCENTS.iter().enumerate() {
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                            let sel =
                                ui.ctx()
                                    .animate_bool_with_time(resp.id, self.cfg.accent == i, 0.2);
                            widgets::gradient_rect(
                                ui.painter(),
                                rect.shrink(4.0 - sel * 2.0),
                                22.0,
                                *a,
                                *b,
                            );
                            if sel > 0.0 {
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(22),
                                    Stroke::new(2.0, theme::with_alpha(theme::TEXT, sel)),
                                    StrokeKind::Inside,
                                );
                            }
                            widgets::pointer_on_hover(&resp);
                            if resp.clicked() {
                                self.cfg.accent = i;
                            }
                        }
                    });
                });
                widgets::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title_age).size(16.5).strong());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(desc_age).color(theme::MUTED));
                        ui.add(
                            egui::DragValue::new(&mut self.cfg.min_age_hours)
                                .range(0..=720)
                                .suffix(format!(" {hours}")),
                        );
                    });
                });
                widgets::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title_cats).size(16.5).strong());
                    ui.label(RichText::new(desc_cats).size(13.0).color(theme::MUTED));
                    ui.add_space(6.0);
                    for c in rules::catalog(None) {
                        let mut on = self.cfg.is_enabled(&c);
                        ui.horizontal(|ui| {
                            if widgets::toggle(ui, &mut on, acc).changed() {
                                self.cfg.categories.insert(c.id.to_string(), on);
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(cat_name(lang, c.id)).size(14.5));
                                ui.label(
                                    RichText::new(cat_desc(lang, c.id))
                                        .size(12.0)
                                        .color(theme::MUTED),
                                );
                            });
                        });
                    }
                });
                if widgets::ghost_button(ui, &reset, 200.0) {
                    self.cfg.total_freed_bytes = 0;
                }
            });
    }

    pub(super) fn page_about(&mut self, ui: &mut Ui) {
        let acc = self.accent();
        let w = ui.available_width();
        let (rect, _) =
            ui.allocate_exact_size(vec2(w, ui.available_height().max(300.0)), Sense::hover());
        let c = egui::pos2(rect.center().x, rect.top() + 120.0);
        let icon = egui::Rect::from_center_size(c, vec2(110.0, 110.0));
        widgets::glow(ui.painter(), icon, 30.0, acc.0, 1.2);
        widgets::gradient_rect(ui.painter(), icon, 30.0, acc.0, acc.1);
        super::icons::draw(
            ui.painter(),
            super::icons::Icon::Sparkle,
            icon.center(),
            70.0,
            egui::Color32::WHITE,
        );
        let p = ui.painter();
        p.text(
            egui::pos2(c.x, c.y + 90.0),
            Align2::CENTER_CENTER,
            "WinCleaner",
            FontId::proportional(34.0),
            theme::TEXT,
        );
        p.text(
            egui::pos2(c.x, c.y + 126.0),
            Align2::CENTER_CENTER,
            self.tr("about.tagline"),
            FontId::proportional(16.0),
            acc.0,
        );
        p.text(
            egui::pos2(c.x, c.y + 166.0),
            Align2::CENTER_CENTER,
            format!("{} {}", self.tr("about.version"), env!("CARGO_PKG_VERSION")),
            FontId::proportional(13.0),
            theme::MUTED,
        );
        let text_rect =
            egui::Rect::from_center_size(egui::pos2(c.x, c.y + 215.0), vec2(520.0, 50.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(self.tr("about.text"))
                        .size(14.0)
                        .color(theme::MUTED),
                )
            });
        });
        let link = egui::Rect::from_center_size(egui::pos2(c.x, c.y + 275.0), vec2(520.0, 24.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(link), |ui| {
            ui.vertical_centered(|ui| {
                ui.hyperlink_to(
                    "github.com/Jeredpoi/WinCleaner",
                    "https://github.com/Jeredpoi/WinCleaner",
                );
                ui.label(
                    RichText::new(self.tr("about.license"))
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
        });
    }
}
