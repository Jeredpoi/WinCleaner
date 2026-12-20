//! The main "Cleaner" page: drive picker → scan → results → clean → done.

use super::{App, Phase, theme, widgets};
use crate::i18n::{self, cat_desc, cat_name};
use crate::rules::{self, Group, Safety};
use crate::scanner::{self, CleanStats, Event, Shared};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::sync::Arc;

const GROUPS: [Group; 5] = [
    Group::System,
    Group::Browsers,
    Group::Apps,
    Group::Dev,
    Group::Drive,
];

impl App {
    /// Drains worker events and advances the phase machine.
    pub(super) fn poll(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(rx) = &self.rx {
            for ev in rx.try_iter() {
                match ev {
                    Event::Scanned { id, stats } => {
                        self.found.insert(id, stats);
                    }
                    Event::Cleaned { stats, .. } => {
                        self.cleaned.freed += stats.freed;
                        self.cleaned.deleted += stats.deleted;
                        self.cleaned.failed += stats.failed;
                    }
                }
            }
        }
        if matches!(self.phase, Phase::Scanning | Phase::Cleaning) {
            ctx.request_repaint();
            if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
                self.worker = None;
                if let Some(rx) = self.rx.take() {
                    // pick up anything sent right before the thread ended
                    for ev in rx.try_iter() {
                        match ev {
                            Event::Scanned { id, stats } => {
                                self.found.insert(id, stats);
                            }
                            Event::Cleaned { stats, .. } => {
                                self.cleaned.freed += stats.freed;
                                self.cleaned.deleted += stats.deleted;
                                self.cleaned.failed += stats.failed;
                            }
                        }
                    }
                }
                self.phase_t0 = now;
                if self.phase == Phase::Scanning {
                    self.phase = if self.sh.cancelled() {
                        Phase::Idle
                    } else {
                        Phase::Results
                    };
                } else {
                    self.cfg.total_freed_bytes += self.cleaned.freed;
                    self.cfg.last_clean_unix = crate::config::Config::now_unix();
                    self.phase = Phase::Done;
                }
            }
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context, now: f64) {
        let drive = self.drives.get(self.sel_drive).map(|d| d.root.clone());
        let mut cats = rules::catalog(drive.as_deref());
        let before = cats.len();
        if !self.elevated {
            cats.retain(|c| !c.needs_admin);
        }
        self.hidden_admin = before - cats.len();
        self.cats = cats.clone();
        self.found.clear();
        self.sh = Arc::new(Shared::default());
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let (sh, opts, ctx) = (self.sh.clone(), self.options(), ctx.clone());
        self.worker = Some(std::thread::spawn(move || {
            scanner::scan_all(&cats, &opts, &sh, &tx);
            ctx.request_repaint();
        }));
        self.phase = Phase::Scanning;
        self.phase_t0 = now;
    }

    fn selected_cats(&self) -> Vec<rules::Category> {
        self.cats
            .iter()
            .filter(|c| self.cfg.is_enabled(c) && self.found.get(c.id).is_some_and(|s| s.bytes > 0))
            .cloned()
            .collect()
    }

    fn selected_bytes(&self) -> u64 {
        self.selected_cats()
            .iter()
            .map(|c| self.found[c.id].bytes)
            .sum()
    }

    fn start_clean(&mut self, ctx: &egui::Context, now: f64) {
        let cats = self.selected_cats();
        self.planned = self.selected_bytes();
        self.cleaned = CleanStats::default();
        self.sh = Arc::new(Shared::default());
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let (sh, opts, ctx) = (self.sh.clone(), self.options(), ctx.clone());
        self.worker = Some(std::thread::spawn(move || {
            scanner::clean_all(&cats, &opts, &sh, &tx);
            ctx.request_repaint();
        }));
        self.phase = Phase::Cleaning;
        self.phase_t0 = now;
    }

    fn reset(&mut self, now: f64) {
        self.phase = Phase::Idle;
        self.phase_t0 = now;
        self.found.clear();
        self.cats.clear();
        self.drives = crate::sys::fixed_drives();
        self.sel_drive = self.sel_drive.min(self.drives.len().saturating_sub(1));
    }

    pub(super) fn page_clean(&mut self, ui: &mut Ui, now: f64) {
        let acc = self.accent();
        ui.label(RichText::new(self.tr("clean.title")).size(30.0).strong());
        ui.label(
            RichText::new(self.tr("clean.sub"))
                .size(14.5)
                .color(theme::MUTED),
        );
        ui.add_space(14.0);
        let ctx = ui.ctx().clone();
        match self.phase {
            Phase::Idle => {
                self.drive_row(ui);
                ui.add_space(8.0);
                let h = ui.available_height();
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(vec2(w, h.max(300.0)), Sense::hover());
                let c = pos2(rect.center().x, rect.top() + 140.0);
                widgets::ring(ui.painter(), c, 100.0, 12.0, 0.0, 1.0, acc);
                super::icons::draw(ui.painter(), super::icons::Icon::Sparkle, c, 80.0, acc.0);
                ui.painter().text(
                    pos2(c.x, c.y + 130.0),
                    Align2::CENTER_CENTER,
                    self.tr("clean.ready"),
                    FontId::proportional(20.0),
                    theme::MUTED,
                );
                let btn = egui::Rect::from_center_size(pos2(c.x, c.y + 185.0), vec2(240.0, 48.0));
                let mut go = false;
                ui.scope_builder(egui::UiBuilder::new().max_rect(btn), |ui| {
                    go = widgets::big_button(ui, self.tr("clean.scan"), 240.0, acc, true)
                });
                if go {
                    self.start_scan(&ctx, now);
                }
            }
            Phase::Scanning | Phase::Cleaning => self.progress_view(ui, now),
            Phase::Results => self.results_view(ui, now),
            Phase::Done => self.done_view(ui, now),
        }
    }

    fn drive_row(&mut self, ui: &mut Ui) {
        let acc = self.accent();
        if self.drives.is_empty() {
            ui.label(RichText::new(self.tr("clean.no_drives")).color(theme::MUTED));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, d) in self.drives.clone().iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(236.0, 92.0), Sense::click());
                let sel = i == self.sel_drive;
                let h = ui
                    .ctx()
                    .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
                let s = ui.ctx().animate_bool_with_time(resp.id.with("s"), sel, 0.2);
                let p = ui.painter();
                p.rect_filled(
                    rect,
                    CornerRadius::same(16),
                    theme::lerp(theme::CARD, theme::CARD_HOVER, h),
                );
                p.rect_stroke(
                    rect,
                    CornerRadius::same(16),
                    Stroke::new(1.0 + s, theme::lerp(theme::LINE, acc.0, s)),
                    StrokeKind::Inside,
                );
                p.text(
                    rect.left_top() + vec2(16.0, 12.0),
                    Align2::LEFT_TOP,
                    d.letter(),
                    FontId::proportional(24.0),
                    theme::TEXT,
                );
                if s > 0.0 {
                    p.circle_filled(rect.right_top() + vec2(-20.0, 22.0), 6.0 * s, acc.0);
                }
                let txt = format!(
                    "{} {} {}",
                    i18n::fmt_bytes(d.free),
                    self.tr("clean.free"),
                    i18n::fmt_bytes(d.total)
                );
                p.text(
                    rect.left_top() + vec2(16.0, 46.0),
                    Align2::LEFT_TOP,
                    txt,
                    FontId::proportional(12.5),
                    theme::MUTED,
                );
                let frac = if d.total > 0 {
                    d.used() as f32 / d.total as f32
                } else {
                    0.0
                };
                widgets::bar(
                    p,
                    egui::Rect::from_min_size(
                        rect.left_bottom() + vec2(16.0, -22.0),
                        vec2(rect.width() - 32.0, 7.0),
                    ),
                    frac,
                    acc.0,
                    acc.1,
                );
                widgets::pointer_on_hover(&resp);
                if resp.clicked() {
                    self.sel_drive = i;
                }
            }
        });
    }

    fn progress_view(&mut self, ui: &mut Ui, now: f64) {
        let acc = self.accent();
        let cleaning = self.phase == Phase::Cleaning;
        let w = ui.available_width();
        let (rect, _) =
            ui.allocate_exact_size(vec2(w, ui.available_height().max(320.0)), Sense::hover());
        let c = pos2(rect.center().x, rect.top() + 190.0);
        let t = (now - self.phase_t0) as f32;
        let totals = self.sh.totals();
        let (start, sweep) = if cleaning && self.planned > 0 {
            (
                0.0,
                (totals.bytes as f32 / self.planned as f32).clamp(0.02, 1.0),
            )
        } else {
            ((t * 0.8) % 1.0, 0.25 + 0.15 * (t * 2.0).sin())
        };
        widgets::ring(ui.painter(), c, 120.0, 14.0, start, sweep, acc);
        let v = ui.ctx().animate_value_with_time(
            egui::Id::unique("live_bytes"),
            totals.bytes as f32,
            0.25,
        );
        ui.painter().text(
            c,
            Align2::CENTER_CENTER,
            i18n::fmt_bytes(v as u64),
            FontId::proportional(40.0),
            theme::TEXT,
        );
        let label = if cleaning {
            "clean.cleaning"
        } else {
            "clean.scanning"
        };
        ui.painter().text(
            pos2(c.x, c.y + 160.0),
            Align2::CENTER_CENTER,
            self.tr(label),
            FontId::proportional(20.0),
            theme::TEXT,
        );
        if !cleaning {
            let sub = format!("{} {}", totals.files, self.tr("clean.found_files"));
            ui.painter().text(
                pos2(c.x, c.y + 190.0),
                Align2::CENTER_CENTER,
                sub,
                FontId::proportional(14.0),
                theme::MUTED,
            );
            let btn = egui::Rect::from_center_size(pos2(c.x, c.y + 245.0), vec2(160.0, 40.0));
            let mut cancel = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(btn), |ui| {
                cancel = widgets::ghost_button(ui, self.tr("clean.cancel"), 160.0)
            });
            if cancel {
                self.sh
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    fn results_view(&mut self, ui: &mut Ui, now: f64) {
        let acc = self.accent();
        let ctx = ui.ctx().clone();
        let total_found: u64 = self
            .cats
            .iter()
            .filter_map(|c| self.found.get(c.id))
            .map(|s| s.bytes)
            .sum();
        let selected = self.selected_bytes();

        // ── summary strip ──
        widgets::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                let a = ((now - self.phase_t0) / 0.9).clamp(0.0, 1.0) as f32;
                if a < 1.0 {
                    ctx.request_repaint();
                }
                let share = if total_found > 0 {
                    selected as f32 / total_found as f32
                } else {
                    0.0
                };
                let share = ctx.animate_value_with_time(egui::Id::unique("share"), share, 0.4);
                widgets::ring(
                    ui.painter(),
                    rect.center(),
                    36.0,
                    9.0,
                    0.0,
                    (share * a).max(0.001),
                    acc,
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(10.0);
                    let v = ctx.animate_value_with_time(
                        egui::Id::unique("found_total"),
                        total_found as f32,
                        0.9,
                    );
                    ui.label(
                        RichText::new(i18n::fmt_bytes(v as u64))
                            .size(32.0)
                            .strong()
                            .color(acc.0),
                    );
                    ui.label(
                        RichText::new(self.tr("clean.can_free"))
                            .size(14.0)
                            .color(theme::MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let sel_txt =
                        format!("{} {}", self.tr("clean.clean"), i18n::fmt_bytes(selected));
                    if widgets::big_button(ui, &sel_txt, 230.0, acc, selected > 0) {
                        self.start_clean(&ctx, now);
                    }
                    if widgets::ghost_button(ui, self.tr("clean.rescan"), 130.0) {
                        self.start_scan(&ctx, now);
                    }
                });
            });
        });
        if self.hidden_admin > 0 {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("⚠ {}", self.tr("clean.need_admin")))
                        .size(13.0)
                        .color(theme::WARN),
                );
                if ui.link(self.tr("clean.restart_admin")).clicked()
                    && crate::sys::relaunch_as_admin()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        }
        ui.add_space(4.0);

        // ── category list ──
        let max = self
            .cats
            .iter()
            .filter_map(|c| self.found.get(c.id))
            .map(|s| s.bytes)
            .max()
            .unwrap_or(1)
            .max(1);
        let lang = self.lang();
        let mut shown = 0usize;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for g in GROUPS {
                    let mut items: Vec<_> = self
                        .cats
                        .iter()
                        .filter(|c| {
                            c.group == g && self.found.get(c.id).is_some_and(|s| s.bytes > 0)
                        })
                        .cloned()
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    items.sort_by_key(|c| std::cmp::Reverse(self.found[c.id].bytes));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(self.tr(&format!("g.{g:?}")).to_uppercase())
                            .size(12.0)
                            .strong()
                            .color(theme::MUTED),
                    );
                    for c in items {
                        let stats = self.found[c.id];
                        let delay = shown as f64 * 0.04;
                        shown += 1;
                        let a = ((now - self.phase_t0 - delay) / 0.3).clamp(0.0, 1.0) as f32;
                        if a < 1.0 {
                            ctx.request_repaint();
                        }
                        let (rect, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::click());
                        let on = self.cfg.is_enabled(&c);
                        if resp.clicked() {
                            self.cfg.categories.insert(c.id.to_string(), !on);
                        }
                        let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
                        let p = ui.painter();
                        let fade = |col: Color32| theme::with_alpha(col, a);
                        p.rect_filled(
                            rect,
                            CornerRadius::same(14),
                            fade(theme::lerp(theme::CARD, theme::CARD_HOVER, h)),
                        );
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(14),
                            Stroke::new(1.0, fade(theme::LINE)),
                            StrokeKind::Inside,
                        );
                        let cb = egui::Rect::from_center_size(
                            rect.left_center() + vec2(26.0, 0.0),
                            vec2(22.0, 22.0),
                        );
                        widgets::check(ui, cb, on, resp.id.with("c"), acc);
                        let p = ui.painter();
                        let name = cat_name(lang, c.id);
                        let nr = p.text(
                            rect.left_top() + vec2(52.0, 13.0),
                            Align2::LEFT_TOP,
                            name,
                            FontId::proportional(15.5),
                            fade(theme::TEXT),
                        );
                        let mut bx = nr.right() + 10.0;
                        let mut badge = |text: &str, color: Color32| {
                            let g = p.layout_no_wrap(
                                text.to_owned(),
                                FontId::proportional(11.0),
                                color,
                            );
                            let r = egui::Rect::from_min_size(
                                pos2(bx, nr.top() + 1.0),
                                g.size() + vec2(12.0, 4.0),
                            );
                            p.rect_filled(
                                r,
                                CornerRadius::same(8),
                                theme::with_alpha(color, 0.14 * a),
                            );
                            p.galley(r.min + vec2(6.0, 2.0), g, color);
                            bx = r.right() + 6.0;
                        };
                        if c.safety == Safety::Careful {
                            badge(self.tr("badge.careful"), theme::WARN);
                        }
                        if c.needs_admin {
                            badge(self.tr("badge.admin"), theme::MUTED);
                        }
                        let p = ui.painter();
                        p.text(
                            rect.left_top() + vec2(52.0, 36.0),
                            Align2::LEFT_TOP,
                            cat_desc(lang, c.id),
                            FontId::proportional(12.5),
                            fade(theme::MUTED),
                        );
                        let size_txt = i18n::fmt_bytes(ctx.animate_value_with_time(
                            resp.id.with("v"),
                            stats.bytes as f32,
                            0.7,
                        ) as u64);
                        p.text(
                            rect.right_top() + vec2(-18.0, 12.0),
                            Align2::RIGHT_TOP,
                            size_txt,
                            FontId::proportional(17.0),
                            fade(if on { acc.0 } else { theme::MUTED }),
                        );
                        p.text(
                            rect.right_top() + vec2(-18.0, 36.0),
                            Align2::RIGHT_TOP,
                            format!("{} {}", stats.files, self.tr("clean.found_files")),
                            FontId::proportional(11.5),
                            fade(theme::MUTED),
                        );
                        let frac = ctx.animate_value_with_time(
                            resp.id.with("b"),
                            stats.bytes as f32 / max as f32,
                            0.8,
                        );
                        widgets::bar(
                            p,
                            egui::Rect::from_min_size(
                                rect.left_bottom() + vec2(52.0, -9.0),
                                vec2(rect.width() - 280.0, 3.0),
                            ),
                            frac * a,
                            acc.0,
                            acc.1,
                        );
                        widgets::pointer_on_hover(&resp);
                    }
                }
                if shown == 0 {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                        super::icons::draw(
                            ui.painter(),
                            super::icons::Icon::Check,
                            r.center(),
                            60.0,
                            theme::GOOD,
                        );
                        ui.label(RichText::new(self.tr("clean.nothing")).size(18.0));
                    });
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(self.tr("clean.confirm"))
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
    }

    fn done_view(&mut self, ui: &mut Ui, now: f64) {
        let acc = self.accent();
        let w = ui.available_width();
        let (rect, _) =
            ui.allocate_exact_size(vec2(w, ui.available_height().max(320.0)), Sense::hover());
        let c = pos2(rect.center().x, rect.top() + 170.0);
        let t = ((now - self.phase_t0) / 1.0).clamp(0.0, 1.0) as f32;
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        let ease = 1.0 - (1.0 - t).powi(3);
        widgets::ring(
            ui.painter(),
            c,
            100.0,
            12.0,
            0.0,
            ease.max(0.001),
            (theme::GOOD, acc.0),
        );
        // animated check mark
        let pts = [
            c + vec2(-36.0, 2.0),
            c + vec2(-10.0, 28.0),
            c + vec2(38.0, -26.0),
        ];
        let prog = ((ease - 0.3) / 0.7).clamp(0.0, 1.0) * 2.0;
        let mut line = vec![pts[0]];
        if prog > 0.0 {
            line.push(pts[0] + (pts[1] - pts[0]) * prog.min(1.0));
        }
        if prog > 1.0 {
            line.push(pts[1] + (pts[2] - pts[1]) * (prog - 1.0));
        }
        if line.len() > 1 {
            ui.painter()
                .add(egui::Shape::line(line, Stroke::new(10.0, theme::GOOD)));
        }
        let v = ui.ctx().animate_value_with_time(
            egui::Id::unique("done_freed"),
            self.cleaned.freed as f32,
            1.2,
        );
        ui.painter().text(
            pos2(c.x, c.y + 150.0),
            Align2::CENTER_CENTER,
            format!("{} {}", self.tr("clean.freed"), i18n::fmt_bytes(v as u64)),
            FontId::proportional(32.0),
            theme::TEXT,
        );
        let mut sub = format!("{} {}", self.cleaned.deleted, self.tr("clean.done_stats"));
        if self.cleaned.failed > 0 {
            sub += &format!(" · {} {}", self.cleaned.failed, self.tr("clean.skipped"));
        }
        ui.painter().text(
            pos2(c.x, c.y + 188.0),
            Align2::CENTER_CENTER,
            sub,
            FontId::proportional(14.5),
            theme::MUTED,
        );
        let btn = egui::Rect::from_center_size(pos2(c.x, c.y + 250.0), vec2(220.0, 48.0));
        let mut back = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(btn), |ui| {
            back = widgets::big_button(ui, self.tr("clean.again"), 220.0, acc, true)
        });
        if back {
            self.reset(now);
        }
    }
}
