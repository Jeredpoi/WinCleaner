//! The graphical interface (egui / eframe, OpenGL backend).

mod automation;
mod cleaner;
mod icons;
mod settings;
pub mod theme;
mod widgets;

use crate::config::Config;
use crate::i18n::{self, t};
use crate::rules::Category;
use crate::scanner::{CleanStats, Event, Options, Shared, Stats};
use crate::sys::{self, Drive};
use eframe::egui::{self, Align2, CornerRadius, FontId, RichText, Sense, Ui, vec2};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Clean,
    Automation,
    Settings,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Idle,
    Scanning,
    Results,
    Cleaning,
    Done,
}

pub struct App {
    cfg: Config,
    saved: Config,
    changed_at: Option<Instant>,
    page: Page,
    page_t0: f64,
    elevated: bool,
    drives: Vec<Drive>,
    sel_drive: usize,
    phase: Phase,
    phase_t0: f64,
    cats: Vec<Category>,
    hidden_admin: usize,
    found: HashMap<&'static str, Stats>,
    cleaned: CleanStats,
    planned: u64,
    sh: Arc<Shared>,
    rx: Option<Receiver<Event>>,
    worker: Option<JoinHandle<()>>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: Config) -> Self {
        theme::apply(&cc.egui_ctx, cfg.accent);
        Self {
            saved: cfg.clone(),
            cfg,
            changed_at: None,
            page: Page::Clean,
            page_t0: 0.0,
            elevated: sys::is_elevated(),
            drives: sys::fixed_drives(),
            sel_drive: 0,
            phase: Phase::Idle,
            phase_t0: 0.0,
            cats: Vec::new(),
            hidden_admin: 0,
            found: HashMap::new(),
            cleaned: CleanStats::default(),
            planned: 0,
            sh: Arc::new(Shared::default()),
            rx: None,
            worker: None,
        }
    }

    fn lang(&self) -> crate::config::Lang {
        self.cfg.lang
    }

    fn tr(&self, key: &str) -> &'static str {
        t(self.lang(), key)
    }

    fn accent(&self) -> (egui::Color32, egui::Color32) {
        theme::accent(self.cfg.accent)
    }

    fn options(&self) -> Options {
        Options::from_hours(self.cfg.min_age_hours)
    }

    fn go(&mut self, page: Page, now: f64) {
        if self.page != page {
            self.page = page;
            self.page_t0 = now;
        }
    }

    /// Settings are saved shortly after the last change; system integration (autostart,
    /// scheduled tasks) is re-applied in the background only when it actually changed.
    fn persist(&mut self, ctx: &egui::Context) {
        if self.cfg != self.saved {
            if self.cfg.accent != self.saved.accent {
                theme::apply(ctx, self.cfg.accent);
            }
            self.changed_at.get_or_insert_with(Instant::now);
            ctx.request_repaint_after(Duration::from_millis(700));
        }
        if let Some(t0) = self.changed_at {
            if t0.elapsed() >= Duration::from_millis(600) {
                let automation_changed = self.cfg.run_at_startup != self.saved.run_at_startup
                    || self.cfg.startup_scan != self.saved.startup_scan
                    || self.cfg.startup_notify != self.saved.startup_notify
                    || self.cfg.auto_clean != self.saved.auto_clean
                    || self.cfg.reminder != self.saved.reminder;
                self.cfg.save();
                if automation_changed {
                    let cfg = self.cfg.clone();
                    std::thread::spawn(move || sys::apply_system_settings(&cfg));
                }
                self.saved = self.cfg.clone();
                self.changed_at = None;
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, now: f64) {
        let acc = self.accent();
        ui.add_space(10.0);
        // logo
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        let icon = egui::Rect::from_min_size(rect.min + vec2(4.0, 3.0), vec2(40.0, 40.0));
        widgets::gradient_rect(ui.painter(), icon, 12.0, acc.0, acc.1);
        icons::draw(
            ui.painter(),
            icons::Icon::Sparkle,
            icon.center(),
            24.0,
            egui::Color32::WHITE,
        );
        ui.painter().text(
            egui::pos2(icon.right() + 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            "WinCleaner",
            FontId::proportional(20.0),
            theme::TEXT,
        );
        ui.add_space(22.0);
        for (page, glyph, key) in [
            (Page::Clean, icons::Icon::Sparkle, "nav.clean"),
            (Page::Automation, icons::Icon::Clock, "nav.auto"),
            (Page::Settings, icons::Icon::Gear, "nav.settings"),
            (Page::About, icons::Icon::Info, "nav.about"),
        ] {
            let active = self.page == page;
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
            let h =
                ui.ctx()
                    .animate_bool_with_time(resp.id.with("h"), resp.hovered() || active, 0.15);
            let a = ui
                .ctx()
                .animate_bool_with_time(resp.id.with("a"), active, 0.2);
            let p = ui.painter();
            p.rect_filled(
                rect,
                CornerRadius::same(12),
                theme::lerp(theme::SIDEBAR, theme::CARD, h),
            );
            if a > 0.0 {
                let bar = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 3.0, rect.center().y),
                    vec2(4.0, 22.0 * a),
                );
                widgets::gradient_rect(p, bar, 2.0, acc.0, acc.1);
            }
            let col = theme::lerp(theme::MUTED, theme::TEXT, h);
            icons::draw(
                p,
                glyph,
                egui::pos2(rect.left() + 22.0, rect.center().y),
                17.0,
                theme::lerp(col, acc.0, a),
            );
            p.text(
                egui::pos2(rect.left() + 44.0, rect.center().y),
                Align2::LEFT_CENTER,
                self.tr(key),
                FontId::proportional(15.5),
                col,
            );
            widgets::pointer_on_hover(&resp);
            if resp.clicked() {
                self.go(page, now);
            }
        }
        ui.scope(|ui| {
            ui.add_space((ui.available_height() - 116.0).max(0.0));
            widgets::card(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(self.tr("side.freed"))
                            .size(12.0)
                            .color(theme::MUTED),
                    );
                    let v = ui.ctx().animate_value_with_time(
                        egui::Id::unique("total_freed"),
                        self.cfg.total_freed_bytes as f32,
                        0.8,
                    );
                    ui.label(
                        RichText::new(i18n::fmt_bytes(v as u64))
                            .size(22.0)
                            .strong()
                            .color(acc.0),
                    );
                    ui.add_space(2.0);
                    let (dot, label) = if self.elevated {
                        (theme::GOOD, "side.admin")
                    } else {
                        (theme::MUTED, "side.user")
                    };
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, dot);
                        ui.label(RichText::new(self.tr(label)).size(12.0).color(theme::MUTED));
                    });
                });
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.poll(&ctx, now);
        self.persist(&ctx);

        egui::Panel::left("sidebar")
            .exact_size(224.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ui, |ui| self.sidebar(ui, now));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(32, 26)),
            )
            .show(ui, |ui| {
                let fade = ((now - self.page_t0) / 0.22).clamp(0.0, 1.0) as f32;
                if fade < 1.0 {
                    ctx.request_repaint();
                }
                ui.set_opacity(fade);
                match self.page {
                    Page::Clean => self.page_clean(ui, now),
                    Page::Automation => self.page_automation(ui),
                    Page::Settings => self.page_settings(ui),
                    Page::About => self.page_about(ui),
                }
            });
    }
}

pub fn run(cfg: Config) -> eframe::Result {
    let icon = egui::IconData {
        rgba: include_bytes!("../../assets/icon_64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WinCleaner")
            .with_inner_size([1040.0, 700.0])
            .with_min_inner_size([880.0, 600.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "WinCleaner",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc, cfg)))),
    )
}
