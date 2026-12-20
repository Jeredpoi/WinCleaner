//! The "Cleaner" tab: start → scanning → results → cleaning → done (+ the file card).

use super::icons::{self, Icon};
use super::select;
use super::theme::{self, Pal, alpha, anim, mix};
use super::widgets::{self, Btn, Check, Kind, button, mono, semi, text};
use super::{App, Msg, Page, Phase, Row, Sort};
use crate::config::{Config, Lang};
use crate::db::{Advice, Db};
use crate::i18n;
use crate::intel;
use crate::quarantine::Quarantine;
use crate::rules::{self, Category, Group, Source, Special, Trust};
use crate::scanner::{self, CleanStats, Disposer, Event, FileInfo, Options, Stats};
use crate::util::fmt_size;
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Layout, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;
use std::time::Instant;

const GROUPS: [Group; 6] = [
    Group::System,
    Group::Browsers,
    Group::Apps,
    Group::Dev,
    Group::Drive,
    Group::Rules,
];

fn group_key(g: Group) -> &'static str {
    match g {
        Group::System => "System",
        Group::Browsers => "Browsers",
        Group::Apps => "Apps",
        Group::Dev => "Dev",
        Group::Drive => "Drive",
        Group::Rules => "Rules",
    }
}

pub fn group_name(l: Lang, g: Group) -> &'static str {
    match g {
        Group::System => l.tr("Windows", "Windows"),
        Group::Browsers => l.tr("Браузеры", "Browsers"),
        Group::Apps => l.tr("Приложения", "Apps"),
        Group::Dev => l.tr("Разработка", "Development"),
        Group::Drive => l.tr("Весь диск", "Whole drive"),
        Group::Rules => l.tr("Правила папок", "Folder rules"),
    }
}

pub fn group_icon(g: Group) -> Icon {
    match g {
        Group::System => Icon::System,
        Group::Browsers => Icon::Globe,
        Group::Apps => Icon::Games,
        Group::Dev => Icon::Dev,
        Group::Drive => Icon::Disk,
        Group::Rules => Icon::Timer,
    }
}

pub fn cat_icon(c: &Category) -> Icon {
    match c.id.as_str() {
        "recycle_bin" => Icon::Trash,
        "app_steam" => Icon::Games,
        "large_files" | "junk_files" => Icon::Folder,
        _ => group_icon(c.group),
    }
}

impl App {
    pub fn cat_title(&self, c: &Category) -> String {
        let l = self.l();
        if let Some(id) = c.id.strip_prefix("rule:")
            && let Some(r) = self.cfg.rules.iter().find(|r| r.id == id)
        {
            return if r.name.is_empty() {
                r.folder.display().to_string()
            } else {
                r.name.clone()
            };
        }
        i18n::cat_name(l, &c.id)
            .map(str::to_owned)
            .unwrap_or_else(|| c.id.clone())
    }

    pub fn page_clean(&mut self, ui: &mut Ui, now: f64) {
        match self.phase {
            Phase::Idle => self.start_ui(ui, now),
            Phase::Scanning => self.scanning_ui(ui, now),
            Phase::Results => self.results_ui(ui, now),
            Phase::Cleaning => self.cleaning_ui(ui, now),
            Phase::Done => self.done_ui(ui, now),
        }
    }

    // --- 1 · start ------------------------------------------------------------------------

    fn start_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        self.header(
            ui,
            l.tr("Очистка", "Cleaner"),
            l.tr(
                "Выберите диск и запустите сканирование. Ничего не удаляется, пока вы не подтвердите.",
                "Pick a drive and start a scan. Nothing is deleted until you confirm.",
            ),
            |_| {},
        );
        if self.drives.is_empty() {
            self.empty_state(ui, l.tr("Диски не найдены", "No drives found"), "");
            return;
        }
        // Drive cards: as many per row as fit (never fewer drives than exist).
        let top = ui.cursor().min;
        let n = self.drives.len();
        let gap = theme::GAP;
        let cols = (((ui.available_width() + gap) / (250.0 + gap)).floor() as usize).clamp(1, n);
        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        for chunk in (0..n).collect::<Vec<_>>().chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &i in chunk {
                    let d = self.drives[i].clone();
                    let sel = i == self.sel_drive;
                    let (rect, r) = ui.allocate_exact_size(vec2(w, 84.0), Sense::click());
                    let h = anim(ui.ctx(), r.id.with("h"), r.hovered(), theme::T_HOVER);
                    let s = anim(ui.ctx(), r.id.with("s"), sel, theme::T_TOGGLE);
                    let pt = ui.painter();
                    pt.rect(
                        rect,
                        CornerRadius::same(theme::R_CARD),
                        mix(mix(p.bg2, p.bg3, h * 0.6), mix(p.bg2, p.acc, 0.07), s),
                        Stroke::new(1.0, mix(p.line, p.acc, s)),
                        StrokeKind::Inside,
                    );
                    icons::draw(
                        pt,
                        Icon::Disk,
                        pos2(rect.left() + 30.0, rect.top() + 30.0),
                        24.0,
                        mix(p.t3, p.acc, s),
                    );
                    // Name and free space share one baseline.
                    pt.text(
                        pos2(rect.left() + 54.0, rect.top() + 22.0),
                        Align2::LEFT_CENTER,
                        self.drive_name(&d),
                        FontId::new(14.0, theme::semi()),
                        p.t1,
                    );
                    pt.text(
                        pos2(rect.right() - 14.0, rect.top() + 22.0),
                        Align2::RIGHT_CENTER,
                        format!("{} {}", l.tr("Свободно", "Free"), fmt_size(ru, d.free)),
                        FontId::monospace(11.5),
                        p.t1,
                    );
                    pt.text(
                        pos2(rect.left() + 54.0, rect.top() + 42.0),
                        Align2::LEFT_CENTER,
                        format!(
                            "{} {} {} {}",
                            l.tr("Занято", "Used"),
                            fmt_size(ru, d.used()),
                            l.tr("из", "of"),
                            fmt_size(ru, d.total)
                        ),
                        FontId::monospace(11.5),
                        p.t3,
                    );
                    let frac = d.used() as f32 / d.total.max(1) as f32;
                    let bar = Rect::from_min_size(
                        pos2(rect.left() + 14.0, rect.bottom() - 16.0),
                        vec2(rect.width() - 28.0, 4.0),
                    );
                    pt.rect_filled(bar, CornerRadius::same(2), p.bg3);
                    pt.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * frac, 4.0)),
                        CornerRadius::same(2),
                        mix(p.acc, p.me, ((frac - 0.85) / 0.15).clamp(0.0, 1.0)),
                    );
                    widgets::focus_ring(ui, &p, &r, rect, theme::R_CARD);
                    widgets::pointer(&r);
                    if r.clicked() {
                        self.sel_drive = i;
                    }
                }
            });
            ui.add_space(gap - 4.0);
        }
        self.anchors.insert(
            "drives",
            Rect::from_min_max(top, pos2(ui.min_rect().right(), ui.cursor().min.y - 8.0)),
        );
        ui.add_space(4.0);

        // What to look for.
        let top = ui.cursor().min;
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semi(l.tr("Что искать", "What to look for"), 14.0, p.t1));
            ui.label(text(
                l.tr(
                    "Всё только читается: удаление — отдельным шагом, после вашего подтверждения.",
                    "Everything is only read: deleting is a separate step, after you confirm.",
                ),
                12.0,
                p.t3,
            ));
            ui.add_space(6.0);
            let items = [
                (
                    Group::System,
                    l.tr("Windows и обновления", "Windows and updates"),
                ),
                (Group::Browsers, l.tr("Браузеры", "Browsers")),
                (Group::Apps, l.tr("Приложения и игры", "Apps and games")),
                (Group::Dev, l.tr("Разработка", "Development")),
                (
                    Group::Drive,
                    l.tr("Весь диск (глубокий поиск)", "Whole drive (deep search)"),
                ),
            ];
            for (i, (g, name)) in items.into_iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    let st = if self.scope[i] { Check::On } else { Check::Off };
                    if widgets::checkbox(ui, &p, st, false) {
                        self.scope[i] = !self.scope[i];
                    }
                    icons::draw(
                        ui.painter(),
                        group_icon(g),
                        ui.cursor().min + vec2(12.0, 17.0),
                        20.0,
                        p.t2,
                    );
                    ui.add_space(32.0);
                    ui.label(text(name, 13.0, p.t1));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if g == Group::Drive {
                            ui.label(text(l.tr("+ 3–5 мин", "+ 3–5 min"), 12.0, p.t3));
                        } else if let Some(b) = self.cfg.group_sizes.get(group_key(g)) {
                            ui.label(mono(fmt_size(ru, *b), 12.0, p.t2));
                            ui.label(text(l.tr("в прошлый раз", "last time"), 11.5, p.t3));
                        }
                    });
                });
            }
        });
        self.anchors.insert(
            "scope",
            Rect::from_min_max(top, pos2(ui.min_rect().right(), ui.cursor().min.y - 8.0)),
        );

        // Bottom: hint + start.
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                icons::draw(
                    ui.painter(),
                    Icon::Shield,
                    ui.cursor().min + vec2(10.0, 20.0),
                    16.0,
                    p.t3,
                );
                ui.add_space(24.0);
                ui.label(text(
                    l.tr(
                        "Файлы, в которых вы не уверены, не выбираются сами — решаете вы",
                        "Anything uncertain is never ticked for you — you decide",
                    ),
                    12.0,
                    p.t3,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = format!("{} {}", l.tr("Сканировать", "Scan"), self.drive_label());
                    let any = self.scope.iter().any(|b| *b);
                    let r = button(
                        ui,
                        &p,
                        &label,
                        Kind::Primary,
                        Btn {
                            big: true,
                            icon: Some(Icon::Search),
                            disabled: !any,
                            ..Btn::default()
                        },
                    );
                    self.anchors.insert("scan", r.rect);
                    if r.clicked() {
                        self.start_scan(now);
                    }
                    if !self.rows.is_empty()
                        && button(
                            ui,
                            &p,
                            l.tr("Открыть результаты", "Open results"),
                            Kind::Secondary,
                            Btn {
                                big: true,
                                ..Btn::default()
                            },
                        )
                        .clicked()
                    {
                        self.phase = Phase::Results;
                        self.phase_t0 = now;
                    }
                });
            });
            if self.cfg.last_scan_unix > 0 {
                let off = crate::sys::local_offset_secs();
                ui.label(text(
                    format!(
                        "{} {} {}: {} {} · {} {}",
                        l.tr("Прошлое сканирование", "Last scan"),
                        crate::util::fmt_day(self.cfg.last_scan_unix, off),
                        crate::util::fmt_hm(self.cfg.last_scan_unix, off),
                        l.tr("найдено", "found"),
                        fmt_size(ru, self.cfg.last_found_bytes),
                        l.tr("очищено", "cleaned"),
                        fmt_size(ru, self.cfg.last_freed_bytes),
                    ),
                    12.0,
                    p.t3,
                ));
            }
        });
    }

    pub fn empty_state(&self, ui: &mut Ui, title: &str, sub: &str) {
        let p = self.p;
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            icons::draw(
                ui.painter(),
                Icon::Check,
                ui.cursor().center_top() + vec2(0.0, 24.0),
                32.0,
                p.hi,
            );
            ui.add_space(56.0);
            ui.label(semi(title, 16.0, p.t1));
            if !sub.is_empty() {
                ui.label(text(sub, 13.0, p.t3));
            }
        });
    }

    // --- scanning logic -------------------------------------------------------------------

    pub fn start_scan(&mut self, now: f64) {
        let Some(drive) = self.drives.get(self.sel_drive).cloned() else {
            return;
        };
        self.rows.clear();
        self.suspect = None;
        self.filter = None;
        self.search.clear();
        self.search_open = false;
        self.cache.remove(&drive.root.display().to_string());
        self.scan_serial += 1;
        let serial = self.scan_serial;
        self.scan = super::scanning::ScanVis::begin(now, &self.scope);
        self.sh = Arc::new(scanner::Shared::default());
        self.phase = Phase::Scanning;
        self.phase_t0 = now;
        self.scan_started = Some(Instant::now());
        self.skipped_note = false;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let sh = self.sh.clone();
        let msg_tx = self.msg_tx.clone();
        let cfg = self.cfg.clone();
        let elevated = self.elevated;
        let scope = self.scope;
        std::thread::spawn(move || {
            let mut cats = rules::catalog(Some(&drive.root));
            cats.retain(|c| match c.group {
                Group::System => scope[0],
                Group::Browsers => scope[1],
                Group::Apps => scope[2],
                Group::Dev => scope[3],
                Group::Drive => scope[4],
                Group::Rules => true,
            });
            let db = if cfg.intel_enabled {
                Db::load()
            } else {
                Db::default()
            };
            if cfg.intel_enabled && (scope[0] || scope[2]) {
                let extra = crate::db::categories(&db, &cats);
                cats.extend(extra);
            }
            cats.extend(rules::rule_categories(&cfg.rules));
            let before = cats.len();
            cats.retain(|c| elevated || !c.needs_admin);
            let skipped = before - cats.len();
            rules::apply_exclusions(&mut cats, &cfg.exclusions);
            let _ = msg_tx.send(Msg::Started(cats.clone(), Arc::new(db), skipped, serial));
            scanner::scan_all(&cats, &Options::from_hours(cfg.min_age_hours), &sh, &tx);
        });
    }

    pub fn on_started(
        &mut self,
        cats: Vec<Category>,
        db: Arc<Db>,
        skipped: usize,
        serial: u64,
        now: f64,
    ) {
        if serial != self.scan_serial || self.phase != Phase::Scanning {
            return; // a scan the user already cancelled
        }
        self.scan.started = true;
        self.db = db;
        self.skipped_note = skipped > 0;
        self.rows = cats
            .into_iter()
            .map(|cat| Row {
                on: self.cfg.is_enabled(&cat),
                cat,
                stats: Stats::default(),
                open: false,
                scanned: false,
                places: None,
                files: None,
                loading: false,
                cleaned: None,
                appeared: now,
                file_limit: 60,
                want_all: false,
            })
            .collect();
    }

    pub fn poll_scan(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let mut finished = false;
        if let Some(rx) = self.rx.take() {
            loop {
                match rx.try_recv() {
                    Ok(Event::Scanned { id, stats }) => {
                        if let Some(r) = self.rows.iter_mut().find(|r| r.cat.id == id) {
                            r.stats = stats;
                            r.scanned = true;
                            r.appeared = now;
                        }
                    }
                    Ok(Event::Cleaned { id, stats }) => {
                        self.cleaned = self.cleaned.merge(stats);
                        if let Some(r) = self.rows.iter_mut().find(|r| r.cat.id == id) {
                            r.cleaned = Some(stats);
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
            if !finished {
                self.rx = Some(rx);
            }
        }
        match self.phase {
            Phase::Scanning => {
                if finished {
                    self.scan.real_done = true;
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
                if self.advance_scan(now) {
                    self.finish_scan(now);
                }
            }
            Phase::Cleaning => {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
                if finished {
                    self.finish_clean(now);
                }
                if self.clean_done_at.is_some_and(|t| now >= t) {
                    self.clean_done_at = None;
                    self.phase = Phase::Done;
                    self.phase_t0 = now;
                }
            }
            _ => {}
        }
    }

    fn finish_scan(&mut self, now: f64) {
        self.scan_secs = self.scan_started.map_or(0.0, |t| t.elapsed().as_secs_f32());
        // Nothing but Safe categories (the ones the user did not switch off) starts ticked.
        for r in &mut self.rows {
            r.on = r.cat.trust == Trust::High
                && r.cat.special == Special::None
                && self.cfg.is_enabled(&r.cat);
        }
        let mut groups = std::collections::BTreeMap::new();
        for r in &self.rows {
            *groups
                .entry(group_key(r.cat.group).to_owned())
                .or_insert(0u64) += r.stats.bytes;
        }
        self.cfg.group_sizes = groups;
        self.cfg.last_scan_unix = Config::now_unix();
        self.results_unix = self.cfg.last_scan_unix;
        self.cfg.last_found_bytes = self.rows.iter().map(|r| r.stats.bytes).sum();
        self.sort_rows();
        self.phase = Phase::Results;
        self.phase_t0 = now;
    }

    pub fn sort_rows(&mut self) {
        let order = |g: Group| GROUPS.iter().position(|x| *x == g).unwrap_or(9);
        let sort = self.sort;
        let names: Vec<(String, String)> = self
            .rows
            .iter()
            .map(|r| (r.cat.id.clone(), self.cat_title(&r.cat).to_lowercase()))
            .collect();
        let name_of = |id: &str| {
            names
                .iter()
                .find(|n| n.0 == id)
                .map(|n| n.1.clone())
                .unwrap_or_default()
        };
        self.rows.sort_by(|a, b| {
            order(a.cat.group)
                .cmp(&order(b.cat.group))
                .then_with(|| match sort {
                    Sort::SizeDesc => b.stats.bytes.cmp(&a.stats.bytes),
                    Sort::SizeAsc => a.stats.bytes.cmp(&b.stats.bytes),
                    Sort::Name => name_of(&a.cat.id).cmp(&name_of(&b.cat.id)),
                    Sort::Trust => a
                        .cat
                        .trust
                        .cmp(&b.cat.trust)
                        .then(b.stats.bytes.cmp(&a.stats.bytes)),
                })
        });
    }

    pub fn admin_banner(&mut self, ui: &mut Ui) {
        let (p, l) = (self.p, self.l());
        let mut dismiss = false;
        egui::Frame::new()
            .fill(alpha(p.me, 0.10))
            .stroke(Stroke::new(1.0, alpha(p.me, 0.4)))
            .corner_radius(CornerRadius::same(theme::R_CARD))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let wide = ui.available_width() > 700.0;
                let mut restart = false;
                let body = |ui: &mut Ui| {
                    ui.horizontal(|ui| {
                        icons::draw(ui.painter(), Icon::Warning, ui.cursor().min + vec2(10.0, 12.0), 20.0, p.me);
                        ui.add_space(28.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(semi(l.tr("Часть системных областей недоступна", "Some system areas are unavailable"), 13.0, p.t1));
                            ui.add(
                                egui::Label::new(text(
                                    l.tr(
                                        "Нужны права администратора. Остальные области проверены, результат неполный.",
                                        "Administrator rights are needed. Other areas were scanned; the result is incomplete.",
                                    ),
                                    12.5,
                                    p.t2,
                                ))
                                .wrap(),
                            );
                        });
                    });
                };
                let mut buttons = |ui: &mut Ui| {
                    if button(ui, &p, l.tr("Перезапустить от администратора", "Restart as administrator"), Kind::Secondary, Btn { compact: true, ..Btn::default() }).clicked() {
                        restart = true;
                    }
                    if button(ui, &p, l.tr("Пропустить", "Skip"), Kind::Ghost, Btn { compact: true, ..Btn::default() }).clicked() {
                        dismiss = true;
                    }
                };
                if wide {
                    ui.horizontal(|ui| {
                        let btn_w = 330.0;
                        let w = (ui.available_width() - btn_w - 12.0).max(200.0);
                        ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| body(ui));
                        ui.allocate_ui_with_layout(vec2(btn_w, 0.0), Layout::left_to_right(Align::Center), |ui| buttons(ui));
                    });
                } else {
                    body(ui);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| buttons(ui));
                }
                if restart && crate::sys::relaunch_as_admin() {
                    std::process::exit(0);
                }
            });
        if dismiss {
            self.skipped_note = false;
        }
    }

    // --- 5 · cleaning ---------------------------------------------------------------------

    pub fn start_clean(&mut self, now: f64) {
        let cats: Vec<Category> = self
            .rows
            .iter()
            .filter(|r| {
                r.on && r.cat.special != Special::ReviewOnly
                    && r.stats.bytes > 0
                    && r.cat.trust != Trust::Low
            })
            .map(|r| r.cat.clone())
            .collect();
        let files: Vec<FileInfo> = self
            .rows
            .iter()
            .filter_map(|r| r.files.as_ref())
            .flat_map(|f| f.iter())
            .filter(|f| f.on && f.trust != Trust::Low)
            .map(|f| f.info.clone())
            .collect();
        self.planned = select::totals(&self.rows).sel_bytes;
        self.drives = crate::sys::fixed_drives();
        self.free_before = self.drives.get(self.sel_drive).map_or(0, |d| d.free);
        self.clean_done_at = None;
        self.run_before = Quarantine::default_location()
            .list()
            .into_iter()
            .map(|b| b.id)
            .collect();
        self.cleaned = CleanStats::default();
        self.sh = Arc::new(scanner::Shared::default());
        self.phase = Phase::Cleaning;
        self.phase_t0 = now;
        self.clean_started = Some(Instant::now());
        for r in &mut self.rows {
            r.cleaned = None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let sh = self.sh.clone();
        let opts = Options::from_hours(self.cfg.min_age_hours);
        let policy = self.cfg.quarantine;
        let learned = self.learned.clone();
        let db = self.cfg.intel_enabled.then(|| self.db.clone());
        std::thread::spawn(move || {
            let q = Quarantine::default_location();
            let disp = Disposer::with_quarantine(policy, &q);
            scanner::clean_all(&cats, &opts, &sh, &disp, &tx);
            if !files.is_empty() && !sh.cancelled() {
                let to_q = disp.wants_quarantine(Trust::Medium, Source::Builtin);
                let s = scanner::delete_files(&files, &disp, to_q, Some(&learned), db.as_deref());
                sh.bytes
                    .fetch_add(s.freed, std::sync::atomic::Ordering::Relaxed);
                sh.files
                    .fetch_add(s.deleted, std::sync::atomic::Ordering::Relaxed);
                let _ = tx.send(Event::Cleaned {
                    id: "@files".into(),
                    stats: s,
                });
            }
            disp.finish();
        });
    }

    fn finish_clean(&mut self, now: f64) {
        self.clean_secs = self
            .clean_started
            .map_or(0.0, |t| t.elapsed().as_secs_f32());
        self.cfg.total_freed_bytes += self.cleaned.freed;
        self.cfg.last_clean_unix = Config::now_unix();
        self.cfg.last_freed_bytes = self.cleaned.freed;
        let started = Config::now_unix().saturating_sub(self.clean_secs as u64);
        let c = self.cleaned;
        self.cfg.record("manual", started, &c);
        self.drives = crate::sys::fixed_drives();
        self.quarantine_cache = None;
        if let Some(d) = self.drives.get(self.sel_drive) {
            self.cache.remove(&d.root.display().to_string());
        }
        // Even a quick cleaning stays on screen for a moment so the user sees it work.
        let hold = if theme::reduce_motion() { 1.0 } else { 3.0 };
        self.clean_done_at = Some(now.max(self.phase_t0 + hold));
    }

    fn cleaning_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let freed = self.sh.totals();
        let frac = widgets::chase(
            ui.ctx(),
            egui::Id::unique("clean_prog"),
            freed.bytes as f32 / self.planned.max(1) as f32,
        );
        let mut stop = false;
        self.header(
            ui,
            l.tr("Очистка…", "Cleaning…"),
            l.tr(
                "Можно остановить в любой момент — уже удалённое останется в карантине.",
                "You can stop at any time — what is already removed stays in quarantine.",
            ),
            |ui| {
                if button(
                    ui,
                    &p,
                    l.tr("Остановить", "Stop"),
                    Kind::Danger,
                    Btn::default(),
                )
                .clicked()
                {
                    stop = true;
                }
            },
        );
        if stop {
            self.sh
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(mono(
                    format!(
                        "{} / {}",
                        fmt_size(l == crate::config::Lang::Ru, freed.bytes),
                        fmt_size(l == crate::config::Lang::Ru, self.planned)
                    ),
                    13.0,
                    p.t1,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono(format!("{:.0} %", frac.min(1.0) * 100.0), 13.0, p.t1));
                });
            });
            widgets::progress(ui, &p, frac, p.acc, 6.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                stat(
                    ui,
                    &p,
                    l.tr("Освобождено", "Freed"),
                    &fmt_size(l == crate::config::Lang::Ru, freed.bytes),
                );
                ui.add_space(24.0);
                stat(ui, &p, l.tr("Файлов", "Files"), &group_digits(freed.files));
            });
        });
        ui.add_space(theme::GAP);
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semi(l.tr("По категориям", "By category"), 13.0, p.t1));
            ui.add_space(4.0);
            for r in self
                .rows
                .iter()
                .filter(|r| r.on && r.stats.bytes > 0 && r.cat.special != Special::ReviewOnly)
            {
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    let done = r.cleaned.is_some();
                    let (rc, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    if done {
                        icons::draw(ui.painter(), Icon::Check, rc.center(), 16.0, p.hi);
                    } else {
                        let a = (now * 4.0).sin() as f32 * 0.5 + 0.5;
                        ui.painter()
                            .circle_filled(rc.center(), 3.0, alpha(p.acc, 0.4 + 0.6 * a));
                    }
                    ui.label(text(self.cat_title(&r.cat), 13.0, p.t1));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        match r.cleaned {
                            Some(c) => ui.label(mono(
                                fmt_size(l == crate::config::Lang::Ru, c.freed),
                                12.0,
                                p.t2,
                            )),
                            None => ui.label(text(l.tr("в работе", "working"), 12.0, p.t3)),
                        };
                    });
                });
            }
        });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let (txt, mode) = match self.cfg.quarantine {
                crate::config::QuarantinePolicy::Off => (
                    l.tr("Режим: сразу навсегда", "Mode: delete permanently"),
                    p.lo,
                ),
                _ => (
                    l.tr(
                        "Режим: в карантин — всё можно вернуть",
                        "Mode: quarantine — everything can be restored",
                    ),
                    p.t3,
                ),
            };
            ui.label(text(
                l.tr(
                    "Файлы, которые используются, будут пропущены",
                    "Files in use will be skipped",
                ),
                12.0,
                p.t3,
            ));
            ui.label(text(txt, 12.0, mode));
        });
    }

    fn done_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        self.header(
            ui,
            l.tr("Готово", "Done"),
            &format!(
                "{} {} {}",
                l.tr("Диск", "Drive"),
                self.drive_label(),
                l.tr(
                    "очищен. Результат записан в журнал.",
                    "cleaned. The result is in the journal."
                )
            ),
            |_| {},
        );
        let c = self.cleaned;
        let ru = l == Lang::Ru;
        let k = theme::since(ui.ctx(), self.phase_t0, theme::T_COUNT);
        let tick = theme::since(ui.ctx(), self.phase_t0 + 0.2, 0.4);
        let partial = c.failed > 0;
        let (free_after, total) = self
            .drives
            .get(self.sel_drive)
            .map_or((0, 0), |d| (d.free, d.total));
        let free_before = self.free_before.min(free_after);
        let gained = free_after.saturating_sub(self.free_before);
        // Files that went to quarantine still occupy the drive: say so instead of "freed".
        let really_freed = c.quarantined == 0 || gained >= c.freed / 10 * 9;
        let drive = self.drive_label();
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                let col = if partial { p.me } else { p.hi };
                ui.painter()
                    .circle_stroke(r.center(), 20.0, Stroke::new(2.0, alpha(col, tick)));
                let (a, m, e) = (
                    r.center() + vec2(-8.0, 1.0),
                    r.center() + vec2(-2.5, 7.0),
                    r.center() + vec2(9.0, -6.0),
                );
                let first = (tick * 2.0).min(1.0);
                let second = (tick * 2.0 - 1.0).max(0.0);
                let mut pts = vec![a, a + (m - a) * first];
                if second > 0.0 {
                    pts.push(m + (e - m) * second);
                }
                ui.painter()
                    .add(egui::Shape::line(pts, Stroke::new(2.5, col)));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(text(
                        if really_freed {
                            l.tr("Освобождено", "Freed")
                        } else {
                            l.tr("Перемещено в Корзину", "Moved to the Recycle Bin")
                        },
                        12.0,
                        p.t3,
                    ));
                    ui.label(
                        mono(fmt_size(ru, (c.freed as f32 * k) as u64), 34.0, p.t1)
                            .family(theme::semi()),
                    );
                    ui.label(text(
                        format!(
                            "{} {} · {:.0} {}",
                            group_digits(c.deleted),
                            l.tr("файлов", "files"),
                            self.clean_secs.max(1.0),
                            l.tr("с", "s")
                        ),
                        12.0,
                        p.t3,
                    ));
                });
            });
            if total > 0 {
                ui.add_space(12.0);
                widgets::separator(ui, &p);
                ui.add_space(10.0);
                ui.label(semi(
                    format!(
                        "{} {drive}: {} → {}  ({}{})",
                        l.tr("Свободно на", "Free on"),
                        fmt_size(ru, free_before),
                        fmt_size(ru, free_after),
                        if gained > 0 { "+" } else { "" },
                        fmt_size(ru, gained)
                    ),
                    14.0,
                    p.t1,
                ));
                ui.add_space(6.0);
                // Before / after: the green (free) part grows, the grey (used) part shrinks.
                for (label, free, after) in [
                    (l.tr("До", "Before"), free_before, false),
                    (l.tr("После", "After"), free_after, true),
                ] {
                    ui.horizontal(|ui| {
                        let (lr, _) = ui.allocate_exact_size(vec2(52.0, 16.0), Sense::hover());
                        ui.painter().text(
                            lr.left_center(),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(12.0),
                            p.t3,
                        );
                        let w = (ui.available_width() - 150.0).max(80.0);
                        let (bar, _) = ui.allocate_exact_size(vec2(w, 10.0), Sense::hover());
                        let mut used = 1.0 - free as f32 / total as f32;
                        if after {
                            // Slides from the old split to the new one with the counter.
                            let from = 1.0 - free_before as f32 / total as f32;
                            used = from + (used - from) * k;
                        }
                        let pt = ui.painter();
                        pt.rect_filled(bar, CornerRadius::same(5), alpha(p.hi, 0.85));
                        pt.rect_filled(
                            Rect::from_min_size(bar.min, vec2(bar.width() * used, 10.0)),
                            CornerRadius::same(5),
                            p.line2,
                        );
                        ui.label(mono(
                            format!("{} {}", l.tr("своб.", "free"), fmt_size(ru, free)),
                            11.5,
                            p.t2,
                        ));
                    });
                }
                ui.horizontal(|ui| {
                    ui.add_space(52.0);
                    let (d1, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(d1, CornerRadius::same(3), p.line2);
                    ui.label(text(l.tr("занято", "used"), 11.5, p.t3));
                    ui.add_space(10.0);
                    let (d2, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter()
                        .rect_filled(d2, CornerRadius::same(3), alpha(p.hi, 0.85));
                    ui.label(text(l.tr("свободно", "free"), 11.5, p.t3));
                });
                if !really_freed {
                    ui.add_space(4.0);
                    ui.label(text(
                        l.tr(
                            "Файлы лежат в Корзине и занимают место, пока вы её не очистите. Чтобы освободить место сразу — очистите Корзину.",
                            "The files sit in the Recycle Bin and still use space until you empty it. To free space now, empty the Recycle Bin.",
                        ),
                        12.0,
                        p.t2,
                    ));
                }
            }
        });
        ui.add_space(theme::GAP);
        if c.failed > 0 {
            widgets::card(ui, &p, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    icons::draw(ui.painter(), Icon::Warning, ui.cursor().min + vec2(10.0, 12.0), 20.0, p.me);
                    ui.add_space(28.0);
                    ui.vertical(|ui| {
                        ui.label(semi(
                            format!("{} — {} {}", l.tr("Пропущено: файлы используются", "Skipped: files in use"), group_digits(c.failed), l.tr("файлов", "files")),
                            13.0,
                            p.t1,
                        ));
                        ui.label(text(
                            l.tr(
                                "Закройте программы и запустите сканирование снова — они появятся в списке.",
                                "Close the programs and scan again — they will show up in the list.",
                            ),
                            12.0,
                            p.t3,
                        ));
                    });
                });
            });
            ui.add_space(theme::GAP);
        }
        if c.quarantined > 0 {
            let days = self.cfg.quarantine_days;
            widgets::card(ui, &p, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    icons::draw(ui.painter(), Icon::Restore, ui.cursor().min + vec2(10.0, 14.0), 20.0, p.acc);
                    ui.add_space(28.0);
                    ui.vertical(|ui| {
                        ui.label(semi(format!("{} {days} {}", l.tr("Отмена доступна", "Undo available for"), l.tr("дн.", "days")), 13.0, p.t1));
                        ui.label(text(
                            l.tr(
                                "Файлы лежат в карантине. Вернуть всё можно одним нажатием; позже — выборочно в журнале.",
                                "The files are in quarantine. Restore all with one click; later, pick files in the journal.",
                            ),
                            12.0,
                            p.t3,
                        ));
                    });
                });
            });
            ui.add_space(theme::GAP);
        }
        ui.horizontal(|ui| {
            if c.quarantined > 0
                && button(
                    ui,
                    &p,
                    l.tr(
                        "Восстановить всё из карантина",
                        "Restore everything from quarantine",
                    ),
                    Kind::Secondary,
                    Btn {
                        icon: Some(Icon::Restore),
                        ..Btn::default()
                    },
                )
                .clicked()
            {
                self.restore_latest();
            }
            if button(
                ui,
                &p,
                l.tr("Открыть журнал", "Open journal"),
                Kind::Ghost,
                Btn::default(),
            )
            .clicked()
            {
                self.go(Page::Journal, now);
            }
            if button(
                ui,
                &p,
                l.tr("Готово", "Done"),
                Kind::Primary,
                Btn::default(),
            )
            .clicked()
            {
                self.rows.clear();
                self.phase = Phase::Idle;
            }
        });
    }

    /// Restores only the batches this cleaning created (not older ones).
    fn restore_latest(&mut self) {
        let before = self.run_before.clone();
        let tx = self.msg_tx.clone();
        std::thread::spawn(move || {
            let q = Quarantine::default_location();
            let (mut ok, mut skipped) = (0, 0);
            for b in q.list().into_iter().filter(|b| !before.contains(&b.id)) {
                let r = q.restore(&b.id);
                ok += r.restored;
                skipped += r.skipped;
            }
            let _ = tx.send(Msg::Restored(String::new(), ok, skipped));
        });
    }

    // --- 4 · file card --------------------------------------------------------------------

    pub fn suspect_ui(&mut self, ctx: &egui::Context) {
        let Some(s) = self.suspect.take() else {
            return;
        };
        let (p, l) = (self.p, self.l());
        let learned = self.learned.clone();
        let db = self.cfg.intel_enabled.then(|| self.db.clone());
        let verdict = intel::classify(&s.file.path, s.file.size, Some(&learned), db.as_deref());
        let votes = db
            .as_ref()
            .map(|d| d.votes(&s.file.path))
            .unwrap_or_default();
        let local = intel::local_verdict(&s.file.path);
        let meta = std::fs::metadata(&s.file.path).ok();
        let off = crate::sys::local_offset_secs();
        let unix = |t: Option<std::time::SystemTime>| {
            t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
        };
        let modified = unix(meta.as_ref().and_then(|m| m.modified().ok()));
        let created = unix(meta.as_ref().and_then(|m| m.created().ok()));
        let accessed = unix(meta.as_ref().and_then(|m| m.accessed().ok()));
        let now_u = Config::now_unix();
        let mut keep_open = true;
        let mut action: Option<u8> = None;
        let frame = egui::Frame::new()
            .fill(p.bg2)
            .stroke(Stroke::new(1.0, p.line2))
            .corner_radius(CornerRadius::same(theme::R_MODAL))
            .inner_margin(egui::Margin::same(20));
        egui::Modal::new(egui::Id::unique("suspect"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.spacing_mut().interact_size.y = 20.0;
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    widgets::trust_glyph(ui.painter(), &p, r.center(), 14.0, verdict.trust);
                    ui.label(semi(
                        s.file
                            .path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        15.0,
                        p.t1,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::badge(ui, &p, l, verdict.trust);
                    });
                });
                ui.label(text(
                    l.tr(
                        "Подозрительный файл · найден при сканировании",
                        "Suspicious file · found during the scan",
                    ),
                    12.0,
                    p.t3,
                ));
                ui.label(mono(s.file.path.display().to_string(), 11.5, p.t2));
                widgets::separator(ui, &p);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    stat(
                        ui,
                        &p,
                        l.tr("Размер", "Size"),
                        &fmt_size(l == crate::config::Lang::Ru, s.file.size),
                    );
                    if let Some(t) = modified {
                        stat(
                            ui,
                            &p,
                            l.tr("Изменён", "Modified"),
                            &crate::util::fmt_date(t, off),
                        );
                    }
                    if let Some(t) = created {
                        stat(
                            ui,
                            &p,
                            l.tr("Создан", "Created"),
                            &crate::util::fmt_date(t, off),
                        );
                    }
                    if let Some(t) = accessed {
                        stat(
                            ui,
                            &p,
                            l.tr("Не открывался", "Not opened"),
                            &format!("{} {}", now_u.saturating_sub(t) / 86_400, l.tr("дн.", "d")),
                        );
                    }
                });
                widgets::separator(ui, &p);
                ui.label(semi(
                    l.tr("Базы знаний подсказывают", "Knowledge bases say"),
                    13.0,
                    p.t1,
                ));
                if votes.is_empty() {
                    ui.label(text(
                        l.tr(
                            "Этого файла нет ни в одной базе — решает локальная проверка.",
                            "No knowledge base lists this file — the local check decides.",
                        ),
                        12.0,
                        p.t2,
                    ));
                }
                for v in &votes {
                    ui.horizontal(|ui| {
                        let safe = v.advice == Advice::Safe;
                        icons::draw(
                            ui.painter(),
                            if safe { Icon::Check } else { Icon::Warning },
                            ui.cursor().min + vec2(8.0, 10.0),
                            16.0,
                            if safe { p.hi } else { p.lo },
                        );
                        ui.add_space(22.0);
                        ui.label(text(
                            format!(
                                "{} — {}",
                                v.source,
                                if safe {
                                    l.tr("безопасно удалять", "safe to delete")
                                } else {
                                    l.tr("не удалять", "do not delete")
                                }
                            ),
                            12.0,
                            p.t2,
                        ));
                    });
                }
                ui.label(semi(l.tr("Локальная проверка", "Local check"), 13.0, p.t1));
                let protected_loc = intel::in_system_tree(&s.file.path);
                let old_ok = modified.is_none_or(|t| {
                    now_u.saturating_sub(t) >= u64::from(self.cfg.min_age_hours) * 3600
                });
                for (ok, msg) in [
                    (
                        !protected_loc,
                        l.tr("Не в системной папке", "Not in a system folder"),
                    ),
                    (
                        local.trust != Trust::Low,
                        l.tr("Не входит в список защищённых", "Not on the protected list"),
                    ),
                    (
                        old_ok,
                        l.tr(
                            "Старше защиты свежих файлов",
                            "Older than the recent-file protection",
                        ),
                    ),
                ] {
                    ui.horizontal(|ui| {
                        icons::draw(
                            ui.painter(),
                            if ok { Icon::Check } else { Icon::Lock },
                            ui.cursor().min + vec2(8.0, 10.0),
                            16.0,
                            if ok { p.hi } else { p.lo },
                        );
                        ui.add_space(22.0);
                        ui.label(text(msg, 12.0, p.t2));
                    });
                }
                ui.add_space(4.0);
                ui.label(semi(
                    format!(
                        "{}: {}",
                        l.tr("Итог", "Verdict"),
                        widgets::trust_name(l, verdict.trust)
                    ),
                    13.0,
                    p.trust_color(verdict.trust),
                ));
                ui.label(text(
                    l.tr(
                        "Базы — только подсказка. Финальное решение принимает локальная проверка.",
                        "The databases only advise. The final decision is made by the local check.",
                    ),
                    12.0,
                    p.t3,
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let low = verdict.trust == Trust::Low;
                    if button(
                        ui,
                        &p,
                        l.tr("Удалить в карантин", "Delete to quarantine"),
                        Kind::Danger,
                        Btn {
                            disabled: low,
                            ..Btn::default()
                        },
                    )
                    .clicked()
                    {
                        action = Some(0);
                    }
                    if button(
                        ui,
                        &p,
                        l.tr("Оставить", "Keep"),
                        Kind::Secondary,
                        Btn::default(),
                    )
                    .clicked()
                    {
                        action = Some(1);
                    }
                    if button(
                        ui,
                        &p,
                        l.tr("Всегда игнорировать", "Always ignore"),
                        Kind::Ghost,
                        Btn::default(),
                    )
                    .clicked()
                    {
                        action = Some(2);
                    }
                });
            });
        match action {
            Some(0) => {
                let policy = self.cfg.quarantine;
                let tx = self.msg_tx.clone();
                let f = s.file.clone();
                std::thread::spawn(move || {
                    let q = Quarantine::default_location();
                    let disp = Disposer::with_quarantine(policy, &q);
                    let to_q = disp.wants_quarantine(Trust::Medium, Source::Builtin);
                    let st = scanner::delete_files(&[f], &disp, to_q, None, None);
                    disp.finish();
                    let _ = tx.send(Msg::CleanedFiles(st));
                });
                if let Some(r) = self.rows.iter_mut().find(|r| r.cat.id == s.row)
                    && let Some(fs) = r.files.as_mut()
                {
                    fs.retain(|x| x.info.path != s.file.path);
                    r.stats.bytes = r.stats.bytes.saturating_sub(s.file.size);
                    r.stats.files = r.stats.files.saturating_sub(1);
                }
                keep_open = false;
            }
            Some(1) => keep_open = false,
            Some(2) => {
                self.cfg.exclusions.push(s.file.path.display().to_string());
                if let Some(r) = self.rows.iter_mut().find(|r| r.cat.id == s.row)
                    && let Some(fs) = r.files.as_mut()
                {
                    fs.retain(|x| x.info.path != s.file.path);
                }
                keep_open = false;
            }
            _ => {}
        }
        if keep_open && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.suspect = Some(s);
        }
    }
}

fn stat(ui: &mut Ui, p: &Pal, label: &str, value: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(text(label, 11.5, p.t3));
        ui.label(mono(value, 13.0, p.t1));
    });
}

/// `1 234 567` with thin grouping.
pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    out
}

/// Shortens a long path to `…\last\three\parts`.
pub fn short_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    let parts: Vec<&str> = s.split(['\\', '/']).filter(|x| !x.is_empty()).collect();
    if parts.len() <= 4 {
        return s;
    }
    format!("…\\{}", parts[parts.len() - 4..].join("\\"))
}

/// What the drive switcher needs to know about a drive.
pub struct DriveItem {
    pub name: String,
    pub free: u64,
    pub total: u64,
}

impl App {
    pub fn drive_items(&self) -> Vec<DriveItem> {
        self.drives
            .iter()
            .map(|d| DriveItem {
                name: self.drive_name(d),
                free: d.free,
                total: d.total,
            })
            .collect()
    }
}

/// Drive chip with a menu (scrolls when there are many drives). Sets `picked` on choice.
pub fn drive_switcher(
    ui: &mut Ui,
    p: &Pal,
    l: Lang,
    items: &[DriveItem],
    sel: usize,
    picked: &mut Option<usize>,
) {
    let ru = l == Lang::Ru;
    let Some(cur) = items.get(sel) else { return };
    let label = format!(
        "{}  {} {}",
        cur.name,
        l.tr("своб.", "free"),
        fmt_size(ru, cur.free)
    );
    let f = FontId::new(12.5, theme::semi());
    let g = ui.painter().layout_no_wrap(label.clone(), f.clone(), p.t1);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 54.0, 32.0), Sense::click());
    let h = anim(ui.ctx(), resp.id.with("h"), resp.hovered(), theme::T_HOVER);
    let pt = ui.painter();
    pt.rect(
        rect,
        CornerRadius::same(theme::R_BTN),
        mix(p.bg2, p.bg3, h),
        Stroke::new(1.0, p.line2),
        StrokeKind::Inside,
    );
    icons::draw(
        pt,
        Icon::Disk,
        pos2(rect.left() + 18.0, rect.center().y),
        16.0,
        p.t2,
    );
    pt.text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        f,
        p.t1,
    );
    icons::draw(
        pt,
        Icon::ChevronDown,
        pos2(rect.right() - 16.0, rect.center().y),
        14.0,
        p.t3,
    );
    widgets::focus_ring(ui, p, &resp, rect, theme::R_BTN);
    widgets::pointer(&resp);
    egui::Popup::menu(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(280.0);
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (i, d) in items.iter().enumerate() {
                        let (r, rr) = ui.allocate_exact_size(
                            vec2(ui.available_width().max(280.0), 44.0),
                            Sense::click(),
                        );
                        let hh = anim(ui.ctx(), rr.id.with("h"), rr.hovered(), theme::T_HOVER);
                        let pt = ui.painter();
                        pt.rect_filled(r, CornerRadius::same(6), alpha(p.bg3, hh));
                        icons::draw(
                            pt,
                            Icon::Disk,
                            pos2(r.left() + 18.0, r.center().y),
                            18.0,
                            if i == sel { p.acc } else { p.t2 },
                        );
                        pt.text(
                            pos2(r.left() + 38.0, r.top() + 15.0),
                            Align2::LEFT_CENTER,
                            &d.name,
                            FontId::new(13.0, theme::semi()),
                            p.t1,
                        );
                        pt.text(
                            pos2(r.left() + 38.0, r.top() + 31.0),
                            Align2::LEFT_CENTER,
                            format!(
                                "{} {} {} {}",
                                l.tr("Свободно", "Free"),
                                fmt_size(ru, d.free),
                                l.tr("из", "of"),
                                fmt_size(ru, d.total)
                            ),
                            FontId::monospace(11.5),
                            p.t3,
                        );
                        if i == sel {
                            icons::draw(
                                pt,
                                Icon::Check,
                                pos2(r.right() - 16.0, r.center().y),
                                16.0,
                                p.acc,
                            );
                        }
                        widgets::pointer(&rr);
                        if rr.clicked() {
                            *picked = Some(i);
                        }
                    }
                });
        });
}
