//! The graphical interface (egui / eframe, OpenGL backend), built from the design
//! board: tokens in [`theme`], components in [`widgets`], line icons in [`icons`].

mod auto_page;
mod clean;
mod icons;
mod journal;
mod onboarding;
mod results;
mod rules_page;
mod scanning;
mod select;
mod settings;
pub mod theme;
mod tour;
mod widgets;

use crate::config::{Config, Lang, ThemeMode};
use crate::db::Db;
use crate::intel::Learned;
use crate::quarantine::Quarantine;
use crate::rules::{Category, Trust};
use crate::scanner::{CleanStats, Event, FileInfo, Shared, Stats};
use crate::sys::{self, Drive};
use eframe::egui::{self, Align, Layout, Sense, Ui, pos2, vec2};
use icons::Icon;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use theme::Pal;
use widgets::{semi, text};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Clean,
    Rules,
    Auto,
    Journal,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Idle,
    Scanning,
    Results,
    Cleaning,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    SizeDesc,
    SizeAsc,
    Name,
    Trust,
}

/// A reviewable file inside a category (large files / stray junk), with its verdict.
#[derive(Clone)]
pub struct FileRow {
    pub info: FileInfo,
    pub trust: Trust,
    pub on: bool,
    /// Why the file got this verdict (shown as a tooltip).
    pub reason: Option<crate::intel::Reason>,
}

/// One category in the results list.
pub struct Row {
    pub cat: Category,
    pub stats: Stats,
    pub on: bool,
    pub open: bool,
    pub scanned: bool,
    /// Per-folder sizes, loaded when the row is expanded.
    pub places: Option<Vec<(PathBuf, Stats)>>,
    /// Individual files (review-only categories), loaded when expanded.
    pub files: Option<Vec<FileRow>>,
    pub loading: bool,
    pub cleaned: Option<CleanStats>,
    pub appeared: f64,
    /// How many of the biggest files a review-only row lists (grows with "show more").
    pub file_limit: usize,
    /// "Select everything" was asked while the files were still loading.
    pub want_all: bool,
}

/// Results of a finished scan of one drive, kept so switching drives back is instant.
pub struct CachedScan {
    pub rows: Vec<Row>,
    pub unix: u64,
    pub secs: f32,
}

/// Messages from helper threads to the UI.
/// State of the self-update flow.
#[derive(Clone, Debug, PartialEq)]
pub enum Upd {
    Idle,
    Checking,
    UpToDate,
    Available(crate::update::Release),
    Downloading(crate::update::Release),
    Failed(String),
}

pub enum Msg {
    Checked(Result<Option<crate::update::Release>, String>),
    Downloaded(Result<std::path::PathBuf, String>),
    Places(String, Vec<(PathBuf, Stats)>),
    Files(String, Vec<FileRow>),
    CleanedFiles(CleanStats),
    Preview(String, RulePreview),
    Restored(String, usize, usize),
    Purged,
    /// Categories and databases chosen for a scan (sent before the first result).
    Started(Vec<Category>, Arc<Db>, usize, u64),
}

#[derive(Clone, Default)]
pub struct RulePreview {
    pub stats: Stats,
    pub samples: Vec<(PathBuf, u64)>,
    pub oldest_days: Option<u64>,
}

/// State of the file card ("Suspicious file").
pub struct Suspect {
    pub row: String,
    pub file: FileInfo,
}

pub struct App {
    pub cfg: Config,
    saved: Config,
    changed_at: Option<Instant>,
    pub p: Pal,
    pub page: Page,
    page_t0: f64,
    pub elevated: bool,
    pub drives: Vec<Drive>,
    pub sel_drive: usize,
    /// Which areas to scan: System, Browsers, Apps, Dev, whole drive.
    pub scope: [bool; 5],
    pub phase: Phase,
    pub phase_t0: f64,
    pub rows: Vec<Row>,
    pub db: Arc<Db>,
    pub learned: Arc<Learned>,
    pub sh: Arc<Shared>,
    pub rx: Option<Receiver<Event>>,
    pub msg_tx: Sender<Msg>,
    msg_rx: Receiver<Msg>,
    pub scan_started: Option<Instant>,
    pub scan_secs: f32,
    pub clean_started: Option<Instant>,
    pub clean_secs: f32,
    pub filter: Option<Trust>,
    pub search: String,
    pub sort: Sort,
    pub cleaned: CleanStats,
    pub planned: u64,
    pub skipped_note: bool,
    pub suspect: Option<Suspect>,
    pub rules_ui: rules_page::RulesUi,
    pub set_ui: settings::SettingsUi,
    pub onb: Option<onboarding::Onb>,
    pub toast: Option<(String, f64)>,
    pub upd: Upd,
    pub quarantine_cache: Option<(Instant, Vec<crate::quarantine::BatchInfo>)>,
    /// Live state of the animated scan screen.
    pub scan: scanning::ScanVis,
    /// Finished scans of other drives (key = drive root).
    pub cache: std::collections::HashMap<String, CachedScan>,
    /// Unix time of the results on screen.
    pub results_unix: u64,
    pub search_open: bool,
    /// Free space of the drive right before cleaning (for the before/after on the Done screen).
    pub free_before: u64,
    /// The cleaning is over; the screen switches to "Done" at this time (minimum pace).
    pub clean_done_at: Option<f64>,
    /// First-run guided tour (coach marks over the real UI).
    pub tour: Option<tour::Tour>,
    /// Screen rectangles of tour targets, refreshed every frame.
    pub anchors: std::collections::HashMap<&'static str, egui::Rect>,
    pub scan_serial: u64,
    pub run_before: std::collections::HashSet<String>,
    os_theme: Option<egui::SystemTheme>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: Config) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::set_reduce_motion(sys::reduce_motion());
        let (msg_tx, msg_rx) = std::sync::mpsc::channel();
        let dark = Self::is_dark(&cc.egui_ctx, &cfg);
        let p = Pal::new(dark, cfg.accent);
        theme::apply(&cc.egui_ctx, &p);
        let onb = (!cfg.onboarded).then(onboarding::Onb::default);
        let tour = (cfg.onboarded && !cfg.tour_done).then(tour::Tour::default);
        let mut drives = sys::fixed_drives();
        if cfg!(debug_assertions)
            && let Some(n) = std::env::var("WINCLEANER_FAKE_DRIVES")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
        {
            // Development aid: pretend there are more drives (they all scan the first one).
            let first = drives.first().cloned();
            if let Some(d) = first {
                for i in 1..n {
                    let mut x = d.clone();
                    x.total = d.total / (i as u64 + 1);
                    x.free = x.total / (i as u64 + 2);
                    x.root = std::path::PathBuf::from(format!("/tmp/wc-fake-drive-{i}"));
                    drives.push(x);
                }
            }
        }
        let sys_drive = std::env::var("SystemDrive")
            .unwrap_or_default()
            .to_uppercase();
        let sel_drive = drives
            .iter()
            .position(|d| d.letter().to_uppercase() == sys_drive)
            .unwrap_or(0);
        // Housekeeping off the UI thread: expire old quarantine batches.
        let days = cfg.quarantine_days;
        let tx = msg_tx.clone();
        std::thread::spawn(move || {
            if Quarantine::default_location().purge_older_than(days) > 0 {
                let _ = tx.send(Msg::Purged);
            }
        });
        let auto_check = cfg.update_check
            && Config::now_unix().saturating_sub(cfg.last_update_check_unix) > 6 * 3600;
        let mut app = Self {
            saved: cfg.clone(),
            cfg,
            changed_at: None,
            p,
            page: Page::Clean,
            page_t0: -1.0,
            elevated: sys::is_elevated(),
            drives,
            sel_drive,
            scope: [true; 5],
            phase: Phase::Idle,
            phase_t0: 0.0,
            rows: Vec::new(),
            db: Arc::new(Db::default()),
            learned: Arc::new(Learned::open()),
            sh: Arc::new(Shared::default()),
            rx: None,
            msg_tx,
            msg_rx,
            scan_started: None,
            scan_secs: 0.0,
            clean_started: None,
            clean_secs: 0.0,
            filter: None,
            search: String::new(),
            sort: Sort::SizeDesc,
            cleaned: CleanStats::default(),
            planned: 0,
            skipped_note: false,
            suspect: None,
            rules_ui: rules_page::RulesUi::default(),
            set_ui: settings::SettingsUi::default(),
            upd: Upd::Idle,
            onb,
            toast: None,
            quarantine_cache: None,
            scan: scanning::ScanVis::default(),
            cache: std::collections::HashMap::new(),
            results_unix: 0,
            search_open: false,
            free_before: 0,
            clean_done_at: None,
            tour,
            anchors: std::collections::HashMap::new(),
            scan_serial: 0,
            run_before: std::collections::HashSet::new(),
            os_theme: None,
        };
        if auto_check {
            app.check_updates();
        }
        // Re-register autostart / scheduled tasks so they point at the current exe
        // (after an update or when the program was moved).
        if app.cfg.run_at_startup || app.cfg.auto_clean.enabled || app.cfg.reminder.enabled {
            let c = app.cfg.clone();
            std::thread::spawn(move || sys::apply_system_settings(&c));
        }
        app
    }

    fn is_dark(ctx: &egui::Context, cfg: &Config) -> bool {
        match cfg.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => ctx.system_theme().is_none_or(|t| t == egui::Theme::Dark),
        }
    }

    pub fn l(&self) -> Lang {
        self.cfg.lang
    }

    /// Looks for a newer release in the background.
    pub fn check_updates(&mut self) {
        if matches!(self.upd, Upd::Checking | Upd::Downloading(_)) {
            return;
        }
        self.upd = Upd::Checking;
        self.cfg.last_update_check_unix = Config::now_unix();
        let tx = self.msg_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Checked(crate::update::check()));
        });
    }

    /// Downloads the installer; when verified it is started and the app exits.
    pub fn install_update(&mut self, rel: crate::update::Release) {
        self.upd = Upd::Downloading(rel.clone());
        let tx = self.msg_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Downloaded(crate::update::download(&rel)));
        });
    }

    /// Starts the guided tour again (a "Show the tour" button in Settings calls this).
    pub fn restart_tour(&mut self) {
        self.tour = Some(tour::Tour::default());
        self.page = Page::Clean;
    }

    pub fn go(&mut self, page: Page, now: f64) {
        if self.page != page {
            self.page = page;
            self.page_t0 = now;
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, now: f64) {
        self.toast = Some((text.into(), now));
    }

    pub fn drive_name(&self, d: &Drive) -> String {
        let s = d.letter();
        if s.is_empty() || !s.ends_with(':') && s.len() > 2 {
            d.root.display().to_string()
        } else {
            format!("{}:", s.trim_end_matches(':'))
        }
    }

    pub fn drive_label(&self) -> String {
        match self.drives.get(self.sel_drive) {
            Some(d) => self.drive_name(d),
            None => "C:".into(),
        }
    }

    /// Settings are saved shortly after the last change; Windows integration
    /// (autostart, scheduled tasks) is re-applied in the background only when it changed.
    fn persist(&mut self, ctx: &egui::Context) {
        let dark = Self::is_dark(ctx, &self.cfg);
        if dark != self.p.dark || theme::accent_color(self.cfg.accent, dark) != self.p.acc {
            self.p = Pal::new(dark, self.cfg.accent);
            theme::apply(ctx, &self.p);
        }
        let want = match self.cfg.theme {
            ThemeMode::Dark => egui::SystemTheme::Dark,
            ThemeMode::Light => egui::SystemTheme::Light,
            ThemeMode::System => egui::SystemTheme::SystemDefault,
        };
        if self.os_theme != Some(want) {
            // Keeps the native title bar in step with the app's own theme.
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(want));
            self.os_theme = Some(want);
        }
        if self.cfg != self.saved {
            self.changed_at.get_or_insert_with(Instant::now);
            ctx.request_repaint_after(Duration::from_millis(700));
        }
        if let Some(t0) = self.changed_at
            && t0.elapsed() >= Duration::from_millis(600)
        {
            let sys_changed = self.cfg.run_at_startup != self.saved.run_at_startup
                || self.cfg.startup_scan != self.saved.startup_scan
                || self.cfg.auto_clean != self.saved.auto_clean
                || self.cfg.reminder != self.saved.reminder;
            self.cfg.save();
            if sys_changed {
                let cfg = self.cfg.clone();
                std::thread::spawn(move || sys::apply_system_settings(&cfg));
            }
            self.saved = self.cfg.clone();
            self.changed_at = None;
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        // Messages first: `Started` must create the rows before scan events refer to them.
        while let Ok(m) = self.msg_rx.try_recv() {
            self.on_msg(m, ctx);
        }
        self.poll_scan(ctx);
    }

    fn on_msg(&mut self, m: Msg, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        match m {
            Msg::Places(id, v) => {
                if let Some(r) = self.rows.iter_mut().find(|r| r.cat.id == id) {
                    r.places = Some(v);
                    r.loading = false;
                }
            }
            Msg::Files(id, v) => {
                if let Some(r) = self.rows.iter_mut().find(|r| r.cat.id == id) {
                    // Keep the ticks the user already made when the list is extended.
                    let old = r.files.take().unwrap_or_default();
                    let mut v = v;
                    for f in &mut v {
                        if old.iter().any(|o| o.on && o.info.path == f.info.path) {
                            f.on = true;
                        }
                    }
                    r.files = Some(v);
                    r.loading = false;
                    select::files_arrived(r);
                }
            }
            Msg::CleanedFiles(s) => {
                self.cleaned = self.cleaned.merge(s);
            }
            Msg::Preview(id, pv) => self.rules_ui.set_preview(&id, pv),
            Msg::Restored(id, ok, skipped) => {
                self.quarantine_cache = None;
                let l = self.l();
                let t = if skipped == 0 {
                    format!("{} {ok}", l.tr("Восстановлено файлов:", "Files restored:"))
                } else {
                    format!(
                        "{} {ok} · {} {skipped}",
                        l.tr("Восстановлено:", "Restored:"),
                        l.tr("пропущено (путь занят):", "skipped (path taken):")
                    )
                };
                let _ = id;
                self.toast(t, now);
            }
            Msg::Purged => self.quarantine_cache = None,
            Msg::Checked(r) => {
                self.upd = match r {
                    Ok(Some(rel)) => Upd::Available(rel),
                    Ok(None) => Upd::UpToDate,
                    Err(e) => Upd::Failed(e),
                }
            }
            Msg::Downloaded(r) => match r {
                Ok(path) => match crate::update::launch_installer(&path) {
                    Ok(()) => std::process::exit(0),
                    Err(e) => self.upd = Upd::Failed(e),
                },
                Err(e) => self.upd = Upd::Failed(e),
            },
            Msg::Started(cats, db, skipped, serial) => {
                self.on_started(cats, db, skipped, serial, now)
            }
        }
        ctx.request_repaint();
    }

    pub fn quarantine_list(&mut self) -> Vec<crate::quarantine::BatchInfo> {
        let stale = self
            .quarantine_cache
            .as_ref()
            .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(3));
        if stale {
            let v = Quarantine::default_location().list();
            self.quarantine_cache = Some((Instant::now(), v));
        }
        self.quarantine_cache
            .as_ref()
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }

    // --- chrome -------------------------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui, now: f64) {
        let p = self.p;
        let l = self.l();
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            ui.painter()
                .rect_filled(r, egui::CornerRadius::same(8), p.acc);
            icons::draw(ui.painter(), Icon::Clean, r.center(), 18.0, p.acc_t);
            ui.add_space(4.0);
            ui.label(semi("WinCleaner", 15.0, p.t1));
        });
        ui.add_space(16.0);
        let rules_n = self.cfg.rules.iter().filter(|r| r.enabled).count();
        let items = [
            (Page::Clean, Icon::Clean, l.tr("Очистка", "Cleaner"), 0),
            (
                Page::Rules,
                Icon::Timer,
                l.tr("Правила папок", "Folder rules"),
                rules_n,
            ),
            (
                Page::Auto,
                Icon::Sync,
                l.tr("Автоматизация", "Automation"),
                0,
            ),
            (Page::Journal, Icon::Journal, l.tr("Журнал", "Journal"), 0),
            (
                Page::Settings,
                Icon::Sliders,
                l.tr("Настройки", "Settings"),
                0,
            ),
        ];
        for (page, icon, label, badge) in items {
            let active = self.page == page;
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), theme::NAV_H), Sense::click());
            let h = theme::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.10);
            let a = theme::anim(ui.ctx(), resp.id.with("a"), active, 0.16);
            let pt = ui.painter();
            pt.rect_filled(
                rect,
                egui::CornerRadius::same(theme::R_BTN),
                theme::alpha(p.bg3, (h * 0.6).max(a)),
            );
            let col = theme::mix(theme::mix(p.t2, p.t1, h), p.t1, a);
            icons::draw(
                pt,
                icon,
                pos2(rect.left() + 20.0, rect.center().y),
                20.0,
                theme::mix(col, p.acc, a),
            );
            pt.text(
                pos2(rect.left() + 38.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::new(
                    13.0,
                    if active {
                        theme::semi()
                    } else {
                        egui::FontFamily::Proportional
                    },
                ),
                col,
            );
            if badge > 0 {
                let c = pos2(rect.right() - 16.0, rect.center().y);
                pt.rect_filled(
                    egui::Rect::from_center_size(c, vec2(20.0, 16.0)),
                    egui::CornerRadius::same(8),
                    theme::alpha(p.acc, 0.18),
                );
                pt.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    badge.to_string(),
                    egui::FontId::new(11.0, theme::semi()),
                    p.acc,
                );
            }
            widgets::focus_ring(ui, &p, &resp, rect, theme::R_BTN);
            widgets::pointer(&resp);
            let key = match page {
                Page::Rules => Some("nav_rules"),
                Page::Journal => Some("nav_journal"),
                Page::Clean => Some("nav_clean"),
                _ => None,
            };
            if let Some(k) = key {
                self.anchors.insert(k, rect);
            }
            if resp.clicked() {
                self.go(page, now);
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let on = self.cfg.intel_enabled;
            if let Upd::Available(rel) = &self.upd {
                let label = format!(
                    "{} {}",
                    l.tr("Доступна версия", "Update available:"),
                    rel.version
                );
                if widgets::button(
                    ui,
                    &p,
                    &label,
                    widgets::Kind::Secondary,
                    widgets::Btn::default(),
                )
                .clicked()
                {
                    self.go(Page::Settings, now);
                }
            }
            {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                icons::draw(
                    ui.painter(),
                    Icon::Cloud,
                    pos2(rect.left() + 10.0, rect.center().y),
                    16.0,
                    if on { p.hi } else { p.t3 },
                );
                let s = if on {
                    l.tr("Базы знаний · вкл", "Knowledge bases · on")
                } else {
                    l.tr("Базы знаний · выкл", "Knowledge bases · off")
                };
                ui.painter().text(
                    pos2(rect.left() + 26.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    s,
                    egui::FontId::proportional(11.5),
                    p.t3,
                );
            }
            if self.page != Page::Clean
                && let Some(d) = self.drives.get(self.sel_drive)
            {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
                let pt = ui.painter();
                pt.rect(
                    rect,
                    egui::CornerRadius::same(theme::R_CARD),
                    p.bg2,
                    egui::Stroke::new(1.0, p.line),
                    egui::StrokeKind::Inside,
                );
                icons::draw(
                    pt,
                    Icon::Disk,
                    pos2(rect.left() + 22.0, rect.top() + 19.0),
                    16.0,
                    p.t2,
                );
                pt.text(
                    pos2(rect.left() + 38.0, rect.top() + 19.0),
                    egui::Align2::LEFT_CENTER,
                    self.drive_name(d),
                    egui::FontId::new(13.0, theme::semi()),
                    p.t1,
                );
                pt.text(
                    pos2(rect.left() + 14.0, rect.top() + 37.0),
                    egui::Align2::LEFT_CENTER,
                    format!(
                        "{} {}",
                        l.tr("Свободно", "Free"),
                        crate::util::fmt_size(l == Lang::Ru, d.free),
                    ),
                    egui::FontId::monospace(11.5),
                    p.t3,
                );
            }
        });
    }

    /// Title + subtitle on the left, actions on the right.
    pub fn header(&self, ui: &mut Ui, title: &str, sub: &str, actions: impl FnOnce(&mut Ui)) {
        let p = self.p;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                // Keep the subtitle clear of the action buttons on the right.
                ui.set_max_width((ui.available_width() - 340.0).max(240.0));
                ui.label(semi(title, 20.0, p.t1));
                ui.add(egui::Label::new(text(sub, 13.0, p.t3)).truncate());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), actions);
        });
        ui.add_space(theme::GAP);
    }

    fn toast_ui(&mut self, ctx: &egui::Context, now: f64) {
        let Some((msg, t0)) = self.toast.clone() else {
            return;
        };
        let age = (now - t0) as f32;
        if age > 5.0 {
            self.toast = None;
            return;
        }
        ctx.request_repaint();
        let slide = if theme::reduce_motion() {
            0.0
        } else {
            24.0 * (1.0 - theme::ease_out(age / 0.26))
        };
        let p = self.p;
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-24.0 + slide, -24.0))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                widgets::card(ui, &p, |ui| {
                    ui.label(semi("WinCleaner", 12.0, p.t3));
                    ui.label(text(msg, 13.0, p.t1));
                });
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.poll(&ctx);
        self.persist(&ctx);
        if self.page_t0 < 0.0 {
            self.page_t0 = now;
        }

        if self.onb.is_some() {
            self.onboarding_ui(ui, now);
            self.toast_ui(&ctx, now);
            return;
        }

        let p = self.p;
        egui::Panel::left("sidebar")
            .exact_size(theme::SIDEBAR_W)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg0)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ui, |ui| self.sidebar(ui, now));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg1).inner_margin(egui::Margin {
                left: theme::PAD as i8,
                right: theme::PAD as i8,
                top: 28,
                bottom: theme::PAD as i8,
            }))
            .show(ui, |ui| {
                // Screen change: fade 0→1 and content shifts 10→0 px, 240 ms.
                let k = theme::since(&ctx, self.page_t0, theme::T_PAGE);
                ui.set_opacity(k);
                ui.add_space(10.0 * (1.0 - k));
                match self.page {
                    Page::Clean => self.page_clean(ui, now),
                    Page::Rules => self.page_rules(ui, now),
                    Page::Auto => self.page_auto(ui),
                    Page::Journal => self.page_journal(ui, now),
                    Page::Settings => self.page_settings(ui),
                }
            });
        self.suspect_ui(&ctx);
        self.tour_ui(&ctx, now);
        self.toast_ui(&ctx, now);
    }
}

pub fn run(cfg: Config) -> eframe::Result {
    let icon = egui::IconData {
        rgba: include_bytes!("../../assets/icon_64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    if cfg.intel_enabled {
        // Pick up a newer repository catalog in the background; the next scan uses it.
        std::thread::spawn(|| {
            crate::catalog::refresh(Config::now_unix());
        });
    }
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
