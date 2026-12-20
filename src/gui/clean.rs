//! The "Cleaner" tab: start → scanning → results → cleaning → done (+ the file card).

use super::icons::{self, Icon};
use super::theme::{self, Pal, alpha, anim, mix};
use super::widgets::{self, Btn, Check, Kind, button, mono, semi, text};
use super::{App, FileRow, Msg, Page, Phase, Row, Sort, Suspect};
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
use std::path::PathBuf;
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

fn group_icon(g: Group) -> Icon {
    match g {
        Group::System => Icon::System,
        Group::Browsers => Icon::Globe,
        Group::Apps => Icon::Games,
        Group::Dev => Icon::Dev,
        Group::Drive => Icon::Disk,
        Group::Rules => Icon::Timer,
    }
}

fn cat_icon(c: &Category) -> Icon {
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
        // Drive cards.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            let n = self.drives.len().min(3) as f32;
            let w = (ui.available_width() - theme::GAP * (n - 1.0)) / n;
            for i in 0..self.drives.len().min(3) {
                let d = self.drives[i].clone();
                let sel = i == self.sel_drive;
                let (rect, r) = ui.allocate_exact_size(vec2(w, 76.0), Sense::click());
                let h = anim(ui.ctx(), r.id.with("h"), r.hovered(), 0.10);
                let s = anim(ui.ctx(), r.id.with("s"), sel, 0.14);
                let pt = ui.painter();
                pt.rect(
                    rect,
                    CornerRadius::same(theme::R_CARD),
                    mix(p.bg2, p.bg3, h * 0.6),
                    Stroke::new(1.0 + s, mix(p.line, p.acc, s)),
                    StrokeKind::Inside,
                );
                icons::draw(
                    pt,
                    Icon::Disk,
                    pos2(rect.left() + 28.0, rect.top() + 26.0),
                    24.0,
                    mix(p.t3, p.acc, s),
                );
                pt.text(
                    pos2(rect.left() + 52.0, rect.top() + 18.0),
                    Align2::LEFT_CENTER,
                    self.drive_name(&d),
                    FontId::new(14.0, theme::semi()),
                    p.t1,
                );
                pt.text(
                    pos2(rect.left() + 52.0, rect.top() + 36.0),
                    Align2::LEFT_CENTER,
                    format!(
                        "{} / {}",
                        fmt_size(l == crate::config::Lang::Ru, d.used()),
                        fmt_size(l == crate::config::Lang::Ru, d.total)
                    ),
                    FontId::monospace(11.5),
                    p.t3,
                );
                pt.text(
                    pos2(rect.right() - 12.0, rect.top() + 18.0),
                    Align2::RIGHT_CENTER,
                    format!(
                        "{} {}",
                        fmt_size(l == crate::config::Lang::Ru, d.free),
                        l.tr("свободно", "free")
                    ),
                    FontId::monospace(11.5),
                    p.t2,
                );
                let frac = d.used() as f32 / d.total.max(1) as f32;
                let bar = Rect::from_min_size(
                    pos2(rect.left() + 12.0, rect.bottom() - 16.0),
                    vec2(rect.width() - 24.0, 4.0),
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
        ui.add_space(theme::GAP);

        // What to look for.
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semi(l.tr("Что искать", "What to look for"), 14.0, p.t1));
            ui.label(text(
                l.tr(
                    "Размеры — по итогам прошлого сканирования",
                    "Sizes come from the previous scan",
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
                    ui.set_height(32.0);
                    let st = if self.scope[i] { Check::On } else { Check::Off };
                    if widgets::checkbox(ui, &p, st, false) {
                        self.scope[i] = !self.scope[i];
                    }
                    icons::draw(
                        ui.painter(),
                        group_icon(g),
                        ui.cursor().min + vec2(10.0, 16.0),
                        20.0,
                        p.t2,
                    );
                    ui.add_space(26.0);
                    ui.label(text(name, 13.0, p.t1));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if g == Group::Drive {
                            ui.label(text(l.tr("+ 3–5 мин", "+ 3–5 min"), 12.0, p.t3));
                        } else if let Some(b) = self.cfg.group_sizes.get(group_key(g)) {
                            ui.label(mono(fmt_size(l == crate::config::Lang::Ru, *b), 12.0, p.t2));
                        }
                    });
                });
            }
        });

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
                        "Средний и низкий уровни не удаляются без вашего согласия",
                        "Medium and low levels are never deleted without your consent",
                    ),
                    12.0,
                    p.t3,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = format!("{} {}", l.tr("Сканировать", "Scan"), self.drive_label());
                    let any = self.scope.iter().any(|b| *b);
                    if button(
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
                    )
                    .clicked()
                    {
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
                        "{} {} {}: {} · {} {}",
                        l.tr("Прошлое сканирование", "Last scan"),
                        crate::util::fmt_day(self.cfg.last_scan_unix, off),
                        crate::util::fmt_hm(self.cfg.last_scan_unix, off),
                        fmt_size(l == crate::config::Lang::Ru, self.cfg.last_found_bytes),
                        l.tr("очищено", "cleaned"),
                        fmt_size(l == crate::config::Lang::Ru, self.cfg.last_freed_bytes),
                    ),
                    12.0,
                    p.t3,
                ));
            }
        });
    }

    fn empty_state(&self, ui: &mut Ui, title: &str, sub: &str) {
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
            let _ = msg_tx.send(Msg::Started(cats.clone(), Arc::new(db), skipped));
            scanner::scan_all(&cats, &Options::from_hours(cfg.min_age_hours), &sh, &tx);
        });
    }

    pub fn on_started(&mut self, cats: Vec<Category>, db: Arc<Db>, skipped: usize, now: f64) {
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
            })
            .collect();
    }

    pub fn poll_scan(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(rx) = self.rx.take() else {
            return;
        };
        let mut finished = false;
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
        if self.phase == Phase::Scanning || self.phase == Phase::Cleaning {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        if !finished {
            self.rx = Some(rx);
            return;
        }
        match self.phase {
            Phase::Scanning => self.finish_scan(now),
            Phase::Cleaning => self.finish_clean(now),
            _ => {}
        }
    }

    fn finish_scan(&mut self, now: f64) {
        self.scan_secs = self.scan_started.map_or(0.0, |t| t.elapsed().as_secs_f32());
        // Medium and "needs review" rows start unticked; the user opts in.
        for r in &mut self.rows {
            if r.cat.special == Special::ReviewOnly || r.cat.trust != Trust::High {
                r.on = self.cfg.categories.get(&r.cat.id).copied().unwrap_or(false)
                    && r.cat.special != Special::ReviewOnly;
            }
        }
        let mut groups = std::collections::BTreeMap::new();
        for r in &self.rows {
            *groups
                .entry(group_key(r.cat.group).to_owned())
                .or_insert(0u64) += r.stats.bytes;
        }
        self.cfg.group_sizes = groups;
        self.cfg.last_scan_unix = Config::now_unix();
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

    // --- 2 · scanning ---------------------------------------------------------------------

    fn scanning_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let title = format!(
            "{} {}",
            l.tr("Сканирование", "Scanning"),
            self.drive_label()
        );
        let total = self.rows.len().max(1) as f32;
        let done = self.rows.iter().filter(|r| r.scanned).count() as f32;
        let t = self.sh.totals();
        let secs = self.scan_started.map_or(0, |s| s.elapsed().as_secs());
        let mut cancel = false;
        self.header(
            ui,
            &title,
            l.tr(
                "Файлы только читаются. Ничего не изменяется.",
                "Files are only read. Nothing is changed.",
            ),
            |ui| {
                if button(
                    ui,
                    &p,
                    l.tr("Отменить", "Cancel"),
                    Kind::Secondary,
                    Btn::default(),
                )
                .clicked()
                {
                    cancel = true;
                }
            },
        );
        if cancel {
            self.sh
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.rows.clear();
            self.rx = None;
            self.phase = Phase::Idle;
            return;
        }
        // Overall progress.
        let frac = widgets::chase(ui.ctx(), egui::Id::unique("scan_prog"), done / total);
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(semi(l.tr("Общий прогресс", "Overall progress"), 13.0, p.t1));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono(format!("{:.0} %", frac * 100.0), 13.0, p.t1));
                });
            });
            widgets::progress(ui, &p, frac, p.acc, 6.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                stat(
                    ui,
                    &p,
                    l.tr("Найдено", "Found"),
                    &fmt_size(l == crate::config::Lang::Ru, t.bytes),
                );
                ui.add_space(24.0);
                stat(ui, &p, l.tr("Файлов", "Files"), &group_digits(t.files));
                ui.add_space(24.0);
                stat(
                    ui,
                    &p,
                    l.tr("Областей готово", "Areas done"),
                    &format!("{done:.0}/{total:.0}"),
                );
                ui.add_space(24.0);
                stat(
                    ui,
                    &p,
                    l.tr("Прошло", "Elapsed"),
                    &format!("{:02}:{:02}", secs / 60, secs % 60),
                );
            });
        });
        ui.add_space(theme::GAP);
        if self.skipped_note {
            self.admin_banner(ui);
            ui.add_space(theme::GAP);
        }
        // Areas + treemap side by side.
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            ui.allocate_ui_with_layout(
                vec2((w - theme::GAP) * 0.46, ui.available_height()),
                Layout::top_down(Align::Min),
                |ui| {
                    widgets::card(ui, &p, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semi(l.tr("Области", "Areas"), 13.0, p.t1));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("areas")
                            .max_height(ui.available_height() - 24.0)
                            .show(ui, |ui| {
                                for g in GROUPS {
                                    let rs: Vec<&Row> =
                                        self.rows.iter().filter(|r| r.cat.group == g).collect();
                                    if rs.is_empty() {
                                        continue;
                                    }
                                    let ready = rs.iter().all(|r| r.scanned);
                                    let sum: u64 = rs.iter().map(|r| r.stats.bytes).sum();
                                    ui.horizontal(|ui| {
                                        ui.set_height(30.0);
                                        icons::draw(
                                            ui.painter(),
                                            group_icon(g),
                                            ui.cursor().min + vec2(10.0, 15.0),
                                            18.0,
                                            p.t2,
                                        );
                                        ui.add_space(26.0);
                                        ui.label(text(group_name(l, g), 13.0, p.t1));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ready {
                                                    ui.label(mono(
                                                        fmt_size(l == crate::config::Lang::Ru, sum),
                                                        12.0,
                                                        p.t2,
                                                    ));
                                                    ui.label(text(
                                                        l.tr("Готово", "Done"),
                                                        12.0,
                                                        p.hi,
                                                    ));
                                                } else {
                                                    let a = (now * 3.0).sin() as f32 * 0.5 + 0.5;
                                                    ui.label(text(
                                                        l.tr("идёт…", "scanning…"),
                                                        12.0,
                                                        alpha(p.acc, 0.5 + 0.5 * a),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                    });
                },
            );
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), ui.available_height()),
                Layout::top_down(Align::Min),
                |ui| {
                    widgets::card(ui, &p, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semi(l.tr("Карта находок", "Findings map"), 13.0, p.t1));
                        ui.add_space(4.0);
                        let rect = ui
                            .allocate_space(vec2(
                                ui.available_width(),
                                (ui.available_height() - 24.0).max(120.0),
                            ))
                            .1;
                        self.treemap(ui, rect, now);
                    });
                },
            );
        });
    }

    fn treemap(&self, ui: &Ui, rect: Rect, now: f64) {
        let (p, l) = (self.p, self.l());
        let mut items: Vec<(&Row, u64)> = self
            .rows
            .iter()
            .filter(|r| r.stats.bytes > 0)
            .map(|r| (r, r.stats.bytes))
            .collect();
        items.sort_by_key(|x| std::cmp::Reverse(x.1));
        let mut area = rect;
        let mut left: u64 = items.iter().map(|x| x.1).sum();
        for (n, (r, b)) in items.iter().enumerate() {
            if left == 0 {
                break;
            }
            let last = n + 1 == items.len();
            let share = if last { 1.0 } else { *b as f32 / left as f32 };
            let horizontal = area.width() >= area.height();
            let cell = if horizontal {
                Rect::from_min_size(area.min, vec2(area.width() * share, area.height()))
            } else {
                Rect::from_min_size(area.min, vec2(area.width(), area.height() * share))
            };
            area = if horizontal {
                Rect::from_min_max(pos2(cell.right(), area.top()), area.max)
            } else {
                Rect::from_min_max(pos2(area.left(), cell.bottom()), area.max)
            };
            left -= b;
            let col = p.trust_color(r.cat.trust);
            let k = theme::ease_out(((now - r.appeared) as f32 / 0.24).clamp(0.0, 1.0));
            let c = cell.shrink(1.5);
            ui.painter().rect(
                c,
                CornerRadius::same(6),
                alpha(col, 0.14 * k),
                Stroke::new(1.0, alpha(col, 0.5 * k)),
                StrokeKind::Inside,
            );
            if c.width() > 70.0 && c.height() > 34.0 {
                let name = self.cat_title(&r.cat);
                let clip = ui.painter().with_clip_rect(c.shrink(4.0));
                clip.text(
                    c.min + vec2(8.0, 8.0),
                    Align2::LEFT_TOP,
                    name,
                    FontId::new(12.0, theme::semi()),
                    p.t1,
                );
                clip.text(
                    c.min + vec2(8.0, 24.0),
                    Align2::LEFT_TOP,
                    fmt_size(l == crate::config::Lang::Ru, *b),
                    FontId::monospace(11.5),
                    p.t2,
                );
            }
        }
    }

    fn admin_banner(&mut self, ui: &mut Ui) {
        let (p, l) = (self.p, self.l());
        let mut dismiss = false;
        egui::Frame::new()
            .fill(alpha(p.me, 0.10))
            .stroke(Stroke::new(1.0, alpha(p.me, 0.4)))
            .corner_radius(CornerRadius::same(theme::R_CARD))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    icons::draw(ui.painter(), Icon::Warning, ui.cursor().min + vec2(10.0, 14.0), 20.0, p.me);
                    ui.add_space(28.0);
                    ui.vertical(|ui| {
                        ui.label(semi(l.tr("Часть системных областей недоступна", "Some system areas are unavailable"), 13.0, p.t1));
                        ui.label(text(
                            l.tr(
                                "Нужны права администратора. Остальные области проверены, результат неполный.",
                                "Administrator rights are needed. Other areas were scanned; the result is incomplete.",
                            ),
                            12.0,
                            p.t2,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, &p, l.tr("Пропустить", "Skip"), Kind::Ghost, Btn { compact: true, ..Btn::default() }).clicked() {
                            dismiss = true;
                        }
                        if button(ui, &p, l.tr("Перезапустить от администратора", "Restart as administrator"), Kind::Secondary, Btn { compact: true, ..Btn::default() }).clicked()
                            && crate::sys::relaunch_as_admin()
                        {
                            std::process::exit(0);
                        }
                    });
                });
            });
        if dismiss {
            self.skipped_note = false;
        }
    }

    // --- 3 · results ----------------------------------------------------------------------

    fn selected_bytes(&self) -> (u64, u64, usize) {
        let (mut bytes, mut files, mut cats) = (0u64, 0u64, 0usize);
        for r in &self.rows {
            if r.cat.special == Special::ReviewOnly {
                if let Some(fs) = &r.files {
                    let sel: Vec<_> = fs.iter().filter(|f| f.on).collect();
                    if !sel.is_empty() {
                        cats += 1;
                    }
                    bytes += sel.iter().map(|f| f.info.size).sum::<u64>();
                    files += sel.len() as u64;
                }
            } else if r.on && r.stats.bytes > 0 {
                bytes += r.stats.bytes;
                files += r.stats.files;
                cats += 1;
            }
        }
        (bytes, files, cats)
    }

    fn results_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let title = format!("{} · {}", l.tr("Результаты", "Results"), self.drive_label());
        let mut rescan = false;
        self.header(
            ui,
            &title,
            l.tr(
                "Проверьте список. Снимите галочки с того, что хотите оставить.",
                "Review the list. Untick whatever you want to keep.",
            ),
            |ui| {
                if button(
                    ui,
                    &p,
                    l.tr("Сканировать снова", "Scan again"),
                    Kind::Secondary,
                    Btn {
                        icon: Some(Icon::Restore),
                        ..Btn::default()
                    },
                )
                .clicked()
                {
                    rescan = true;
                }
            },
        );
        if rescan {
            self.start_scan(now);
            return;
        }
        let total: u64 = self.rows.iter().map(|r| r.stats.bytes).sum();
        let sums: Vec<(Trust, u64)> = [Trust::High, Trust::Medium, Trust::Low]
            .into_iter()
            .map(|t| {
                (
                    t,
                    self.rows
                        .iter()
                        .filter(|r| r.cat.trust == t)
                        .map(|r| r.stats.bytes)
                        .sum(),
                )
            })
            .collect();
        let by = |t: Trust| -> u64 { sums.iter().find(|s| s.0 == t).map_or(0, |s| s.1) };
        let low_hidden: u64 = self
            .rows
            .iter()
            .filter_map(|r| r.files.as_ref())
            .flat_map(|f| f.iter())
            .filter(|f| f.trust == Trust::Low)
            .map(|f| f.info.size)
            .sum();
        let files_total: u64 = self.rows.iter().map(|r| r.stats.files).sum();
        let cats_total = self.rows.iter().filter(|r| r.stats.bytes > 0).count();
        if self.skipped_note {
            self.admin_banner(ui);
            ui.add_space(theme::GAP);
        }

        // Hero.
        let anim_total = {
            let k = theme::since(ui.ctx(), self.phase_t0, 0.3);
            (total as f32 * k) as u64
        };
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(text(l.tr("Можно освободить", "Can be freed"), 12.0, p.t3));
                    ui.label(
                        mono(
                            fmt_size(l == crate::config::Lang::Ru, anim_total),
                            34.0,
                            p.t1,
                        )
                        .family(theme::semi()),
                    );
                    ui.label(text(
                        format!(
                            "{} {} · {} {}",
                            cats_total,
                            l.tr("категорий", "categories"),
                            group_digits(files_total),
                            l.tr("файлов", "files"),
                        ),
                        12.0,
                        p.t3,
                    ));
                });
                let tile_w = 124.0;
                ui.add_space((ui.available_width() - 3.0 * (tile_w + 12.0)).max(8.0));
                for (t, v, sub) in [
                    (Trust::High, by(Trust::High), false),
                    (Trust::Medium, by(Trust::Medium), false),
                    (Trust::Low, low_hidden, true),
                ] {
                    ui.allocate_ui_with_layout(
                        vec2(tile_w, 48.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                widgets::trust_glyph(ui.painter(), &p, r.center(), 12.0, t);
                                let name = if sub {
                                    l.tr("Низкий, скрыт", "Low, hidden")
                                } else {
                                    widgets::trust_name(l, t)
                                };
                                ui.label(text(name, 12.0, p.t2));
                            });
                            ui.label(
                                mono(fmt_size(l == crate::config::Lang::Ru, v), 15.0, p.t1)
                                    .family(theme::semi()),
                            );
                        },
                    );
                }
            });
        });
        ui.add_space(theme::GAP);

        // Filter chips + search + sort.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let chips = [
                (None, l.tr("Все", "All"), total),
                (
                    Some(Trust::High),
                    widgets::trust_name(l, Trust::High),
                    by(Trust::High),
                ),
                (
                    Some(Trust::Medium),
                    widgets::trust_name(l, Trust::Medium),
                    by(Trust::Medium),
                ),
                (
                    Some(Trust::Low),
                    widgets::trust_name(l, Trust::Low),
                    low_hidden,
                ),
            ];
            for (f, name, v) in chips {
                let on = self.filter == f;
                let label = format!("{name}  {}", fmt_size(l == crate::config::Lang::Ru, v));
                let g = ui.painter().layout_no_wrap(
                    label.clone(),
                    FontId::new(12.0, theme::semi()),
                    p.t1,
                );
                let (rect, r) =
                    ui.allocate_exact_size(vec2(g.size().x + 24.0, 28.0), Sense::click());
                let a = anim(ui.ctx(), r.id, on, 0.12);
                ui.painter().rect(
                    rect,
                    CornerRadius::same(14),
                    alpha(p.acc, 0.16 * a),
                    Stroke::new(1.0, mix(p.line2, p.acc, a)),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::new(12.0, theme::semi()),
                    mix(p.t2, p.t1, a),
                );
                widgets::focus_ring(ui, &p, &r, rect, 14);
                widgets::pointer(&r);
                if r.clicked() {
                    self.filter = f;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cur = self.sort;
                egui::ComboBox::from_id_salt("sort")
                    .width(130.0)
                    .selected_text(match cur {
                        Sort::SizeDesc => l.tr("Размер ↓", "Size ↓"),
                        Sort::SizeAsc => l.tr("Размер ↑", "Size ↑"),
                        Sort::Name => l.tr("Название", "Name"),
                        Sort::Trust => l.tr("Доверие", "Trust"),
                    })
                    .show_ui(ui, |ui| {
                        for (s, n) in [
                            (Sort::SizeDesc, l.tr("Размер ↓", "Size ↓")),
                            (Sort::SizeAsc, l.tr("Размер ↑", "Size ↑")),
                            (Sort::Name, l.tr("Название", "Name")),
                            (Sort::Trust, l.tr("Доверие", "Trust")),
                        ] {
                            if ui.selectable_label(cur == s, n).clicked() {
                                self.sort = s;
                            }
                        }
                    });
                let mut q = std::mem::take(&mut self.search);
                widgets::field(
                    ui,
                    &p,
                    &mut q,
                    l.tr("Поиск по списку", "Search the list"),
                    200.0,
                );
                self.search = q;
            });
        });
        if self.sort != Sort::SizeDesc
            || ui
                .ctx()
                .data(|d| d.get_temp::<Sort>(egui::Id::unique("sorted")))
                != Some(self.sort)
        {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique("sorted"), self.sort));
            self.sort_rows();
        }
        ui.add_space(theme::GAP);

        // Bottom bar needs 56 px; the list takes the rest.
        let list_h = (ui.available_height() - 64.0).max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("results")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.list_ui(ui, now, total);
            });
        ui.add_space(8.0);
        self.bottom_bar(ui, now);
    }

    fn list_ui(&mut self, ui: &mut Ui, now: f64, total: u64) {
        let (p, l) = (self.p, self.l());
        let needle = self.search.trim().to_lowercase();
        let mut shown = 0usize;
        let mut shown_idx = 0usize;
        for g in GROUPS {
            let idxs: Vec<usize> = (0..self.rows.len())
                .filter(|&i| {
                    let r = &self.rows[i];
                    r.cat.group == g
                        && r.stats.bytes > 0
                        && self.filter.is_none_or(|f| r.cat.trust == f)
                        && (needle.is_empty()
                            || self.cat_title(&r.cat).to_lowercase().contains(&needle))
                })
                .collect();
            if idxs.is_empty() {
                continue;
            }
            let sum: u64 = idxs.iter().map(|&i| self.rows[i].stats.bytes).sum();
            // Group header, 34 px.
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), theme::GROUP_H), Sense::hover());
            let pt = ui.painter();
            pt.text(
                rect.left_center() + vec2(4.0, 0.0),
                Align2::LEFT_CENTER,
                group_name(l, g),
                FontId::new(12.5, theme::semi()),
                p.t2,
            );
            pt.text(
                rect.left_center() + vec2(110.0, 0.0),
                Align2::LEFT_CENTER,
                format!("{} {}", idxs.len(), l.tr("катег.", "cat.")),
                FontId::new(11.5, egui::FontFamily::Proportional),
                p.t3,
            );
            pt.text(
                rect.right_center() - vec2(8.0, 0.0),
                Align2::RIGHT_CENTER,
                fmt_size(l == crate::config::Lang::Ru, sum),
                FontId::monospace(12.0),
                p.t2,
            );
            for i in idxs {
                // Rows appear top to bottom: fade 0→1 and slide 6→0 px, 20 ms apart (first 10).
                let delay = shown_idx.min(10) as f64 * 0.02;
                let k =
                    theme::ease_out(((now - self.phase_t0 - delay) / 0.22).clamp(0.0, 1.0) as f32);
                if k < 1.0 {
                    ui.ctx().request_repaint();
                }
                shown_idx += 1;
                shown += 1;
                ui.set_opacity(k);
                ui.add_space(6.0 * (1.0 - k));
                self.row_ui(ui, i, total, now);
            }
            ui.set_opacity(1.0);
        }
        if shown == 0 {
            let (t, s) = if self.rows.iter().all(|r| r.stats.bytes == 0) {
                (
                    l.tr("Чисто — удалять нечего", "All clean — nothing to delete"),
                    l.tr(
                        "Ничего лишнего не найдено.",
                        "Nothing unnecessary was found.",
                    ),
                )
            } else {
                (
                    l.tr("Ничего не найдено", "Nothing matches"),
                    l.tr("Измените фильтр или поиск.", "Change the filter or search."),
                )
            };
            self.empty_state(ui, t, s);
        }
    }

    fn row_ui(&mut self, ui: &mut Ui, i: usize, total: u64, now: f64) {
        let (p, l) = (self.p, self.l());
        let (title, desc, icon, trust, bytes, review, open, loading) = {
            let r = &self.rows[i];
            (
                self.cat_title(&r.cat),
                self.row_desc(&r.cat),
                cat_icon(&r.cat),
                r.cat.trust,
                r.stats.bytes,
                r.cat.special == Special::ReviewOnly,
                r.open,
                r.loading,
            )
        };
        let state = {
            let r = &self.rows[i];
            if trust == Trust::Low {
                Check::Locked
            } else if review {
                match &r.files {
                    Some(f) if !f.is_empty() && f.iter().all(|x| x.on || x.trust == Trust::Low) => {
                        Check::On
                    }
                    Some(f) if f.iter().any(|x| x.on) => Check::Mixed,
                    _ => Check::Off,
                }
            } else if r.on {
                Check::On
            } else {
                Check::Off
            }
        };
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), theme::ROW_H), Sense::click());
        let h = anim(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.10);
        let pt = ui.painter();
        pt.rect(
            rect,
            CornerRadius::same(theme::R_BTN),
            mix(p.bg1, p.bg2, 0.5 + 0.5 * h),
            Stroke::new(1.0, if open { p.line2 } else { p.line }),
            StrokeKind::Inside,
        );
        icons::draw(
            pt,
            icon,
            pos2(rect.left() + 56.0, rect.center().y),
            20.0,
            p.t2,
        );
        let share = bytes as f32 / total.max(1) as f32;
        let right = rect.right() - 12.0;
        // chevron
        let rot = anim(ui.ctx(), resp.id.with("o"), open, 0.20);
        let cc = pos2(right - 6.0, rect.center().y);
        {
            let a = rot * std::f32::consts::FRAC_PI_2;
            let (s, c) = a.sin_cos();
            let pts: Vec<_> = [vec2(-3.0, -5.0), vec2(3.0, 0.0), vec2(-3.0, 5.0)]
                .iter()
                .map(|v| cc + vec2(v.x * c - v.y * s, v.x * s + v.y * c))
                .collect();
            pt.add(egui::Shape::line(pts, Stroke::new(1.5, p.t3)));
        }
        // badge (right-aligned, measured)
        let badge_w = 78.0;
        let size_x = right - 24.0 - badge_w - 8.0;
        pt.text(
            pos2(size_x, rect.center().y),
            Align2::RIGHT_CENTER,
            fmt_size(l == crate::config::Lang::Ru, bytes),
            FontId::monospace(12.5),
            p.t1,
        );
        // share bar
        let bar = Rect::from_min_size(pos2(size_x - 150.0, rect.center().y - 2.0), vec2(56.0, 4.0));
        pt.rect_filled(bar, CornerRadius::same(2), p.bg3);
        pt.rect_filled(
            Rect::from_min_size(bar.min, vec2((bar.width() * share).max(2.0), 4.0)),
            CornerRadius::same(2),
            alpha(p.trust_color(trust), 0.8),
        );
        // name + description
        let text_w = (bar.left() - rect.left() - 56.0 - 16.0 - 20.0).max(60.0);
        let clip = pt.with_clip_rect(Rect::from_min_size(
            pos2(rect.left() + 76.0, rect.top()),
            vec2(text_w, rect.height()),
        ));
        clip.text(
            pos2(rect.left() + 76.0, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            &title,
            FontId::new(13.0, theme::semi()),
            p.t1,
        );
        clip.text(
            pos2(rect.left() + 76.0, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            &desc,
            FontId::new(12.0, egui::FontFamily::Proportional),
            p.t3,
        );
        // badge widget
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(right - 24.0 - badge_w, rect.center().y - 10.0),
                vec2(badge_w, 20.0),
            )),
            |ui| {
                widgets::badge(ui, &p, l, trust);
            },
        );
        // checkbox on top
        let mut toggled = false;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(rect.left() + 8.0, rect.center().y - 16.0),
                vec2(32.0, 32.0),
            )),
            |ui| {
                toggled = widgets::checkbox(ui, &p, state, false);
            },
        );
        widgets::focus_ring(ui, &p, &resp, rect, theme::R_BTN);
        widgets::pointer(&resp);
        let clicked = resp.clicked() && !toggled;
        if toggled {
            if review {
                self.load_files(i);
                let want = state != Check::On;
                if let Some(fs) = self.rows[i].files.as_mut() {
                    for f in fs.iter_mut().filter(|f| f.trust != Trust::Low) {
                        f.on = want;
                    }
                }
                self.rows[i].open = true;
            } else {
                self.rows[i].on = !self.rows[i].on;
                self.cfg
                    .categories
                    .insert(self.rows[i].cat.id.clone(), self.rows[i].on);
            }
        }
        if clicked {
            let r = &mut self.rows[i];
            r.open = !r.open;
            if r.open {
                self.load_details(i);
            }
        }
        // Expanded content.
        let k = anim(ui.ctx(), resp.id.with("exp"), open, 0.20);
        if k > 0.01 {
            ui.set_opacity(k);
            self.details_ui(ui, i, now);
            ui.set_opacity(1.0);
        }
        if loading {
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }

    fn row_desc(&self, c: &Category) -> String {
        let l = self.l();
        if c.id.starts_with("rule:") {
            return c
                .targets
                .first()
                .map(|t| t.root.display().to_string())
                .unwrap_or_default();
        }
        let d = i18n::cat_desc(l, &c.id);
        if d.is_empty() {
            c.targets
                .first()
                .map(|t| t.root.display().to_string())
                .unwrap_or_default()
        } else {
            d.to_owned()
        }
    }

    fn load_details(&mut self, i: usize) {
        if self.rows[i].cat.special == Special::ReviewOnly {
            self.load_files(i);
            return;
        }
        if self.rows[i].places.is_some() || self.rows[i].loading {
            return;
        }
        self.rows[i].loading = true;
        let cat = self.rows[i].cat.clone();
        let tx = self.msg_tx.clone();
        let opts = Options::from_hours(self.cfg.min_age_hours);
        let sh = Arc::new(scanner::Shared::default());
        std::thread::spawn(move || {
            let v: Vec<(PathBuf, Stats)> = cat
                .targets
                .iter()
                .map(|t| (t.root.clone(), scanner::scan_target(t, &opts, &sh)))
                .filter(|(_, s)| s.bytes > 0)
                .collect();
            let _ = tx.send(Msg::Places(cat.id, v));
        });
    }

    fn load_files(&mut self, i: usize) {
        if self.rows[i].files.is_some() || self.rows[i].loading {
            return;
        }
        self.rows[i].loading = true;
        let cat = self.rows[i].cat.clone();
        let tx = self.msg_tx.clone();
        let opts = Options::from_hours(self.cfg.min_age_hours);
        let learned = self.learned.clone();
        let db = self.cfg.intel_enabled.then(|| self.db.clone());
        std::thread::spawn(move || {
            let sh = scanner::Shared::default();
            let list = scanner::list_files(&cat, &opts, &sh, 60);
            let v = list
                .into_iter()
                .map(|f| {
                    let verdict = intel::classify(&f.path, f.size, Some(&learned), db.as_deref());
                    FileRow {
                        trust: verdict.trust,
                        info: f,
                        on: false,
                    }
                })
                .collect();
            let _ = tx.send(Msg::Files(cat.id, v));
        });
    }

    fn details_ui(&mut self, ui: &mut Ui, i: usize, _now: f64) {
        let (p, l) = (self.p, self.l());
        let review = self.rows[i].cat.special == Special::ReviewOnly;
        ui.indent(("det", i), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if review {
                let id = self.rows[i].cat.id.clone();
                let Some(files) = self.rows[i].files.as_mut() else {
                    ui.label(text(l.tr("Загрузка…", "Loading…"), 12.0, p.t3));
                    return;
                };
                let hidden = files.iter().filter(|f| f.trust == Trust::Low).count();
                let mut open_card: Option<FileInfo> = None;
                for f in files.iter_mut().filter(|f| f.trust != Trust::Low) {
                    let (rect, r) = ui.allocate_exact_size(
                        vec2(ui.available_width(), theme::FILE_ROW_H),
                        Sense::click(),
                    );
                    let h = anim(ui.ctx(), r.id, r.hovered(), 0.10);
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), alpha(p.bg3, h));
                    let cb = Rect::from_min_size(rect.min, vec2(32.0, 32.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(cb), |ui| {
                        if widgets::checkbox(
                            ui,
                            &p,
                            if f.on { Check::On } else { Check::Off },
                            false,
                        ) {
                            f.on = !f.on;
                        }
                    });
                    let clip = ui.painter().with_clip_rect(Rect::from_min_max(
                        rect.min + vec2(36.0, 0.0),
                        rect.max - vec2(180.0, 0.0),
                    ));
                    clip.text(
                        rect.left_center() + vec2(36.0, 0.0),
                        Align2::LEFT_CENTER,
                        short_path(&f.info.path),
                        FontId::monospace(12.0),
                        p.t2,
                    );
                    ui.painter().text(
                        rect.right_center() - vec2(110.0, 0.0),
                        Align2::RIGHT_CENTER,
                        fmt_size(l == crate::config::Lang::Ru, f.info.size),
                        FontId::monospace(12.0),
                        p.t1,
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(Rect::from_min_size(
                            pos2(rect.right() - 98.0, rect.center().y - 10.0),
                            vec2(90.0, 20.0),
                        )),
                        |ui| {
                            widgets::badge(ui, &p, l, f.trust);
                        },
                    );
                    widgets::pointer(&r);
                    if r.clicked() {
                        open_card = Some(f.info.clone());
                    }
                }
                if hidden > 0 {
                    ui.label(text(
                        format!(
                            "{hidden} {}",
                            l.tr(
                                "файлов низкого уровня скрыто — они защищены",
                                "low-level files hidden — they are protected"
                            )
                        ),
                        12.0,
                        p.t3,
                    ));
                }
                if let Some(file) = open_card {
                    self.suspect = Some(Suspect { row: id, file });
                }
            } else {
                match &self.rows[i].places {
                    None => {
                        ui.label(text(l.tr("Загрузка…", "Loading…"), 12.0, p.t3));
                    }
                    Some(v) => {
                        for (root, s) in v {
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), theme::FILE_ROW_H),
                                Sense::hover(),
                            );
                            let clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                rect.min,
                                rect.max - vec2(110.0, 0.0),
                            ));
                            clip.text(
                                rect.left_center() + vec2(8.0, 0.0),
                                Align2::LEFT_CENTER,
                                short_path(root),
                                FontId::monospace(12.0),
                                p.t2,
                            );
                            ui.painter().text(
                                rect.right_center() - vec2(8.0, 0.0),
                                Align2::RIGHT_CENTER,
                                fmt_size(l == crate::config::Lang::Ru, s.bytes),
                                FontId::monospace(12.0),
                                p.t1,
                            );
                        }
                    }
                }
            }
        });
    }

    fn bottom_bar(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let (bytes, files, cats) = self.selected_bytes();
        let policy = self.cfg.quarantine;
        let mut go = false;
        egui::Frame::new()
            .fill(p.bg2)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(CornerRadius::same(theme::R_CARD))
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(semi(
                            format!(
                                "{} {}",
                                l.tr("Выбрано", "Selected"),
                                fmt_size(l == crate::config::Lang::Ru, bytes)
                            ),
                            13.0,
                            p.t1,
                        ));
                        let medium_on =
                            self.rows
                                .iter()
                                .any(|r| r.cat.trust == Trust::Medium && r.on)
                                || self.rows.iter().any(|r| {
                                    r.files.as_ref().is_some_and(|f| f.iter().any(|x| x.on))
                                });
                        ui.label(text(
                            format!(
                                "{} {} · {} {} · {}",
                                group_digits(files),
                                l.tr("файлов", "files"),
                                cats,
                                l.tr("категорий", "categories"),
                                if medium_on {
                                    l.tr("включён Средний уровень", "Medium level included")
                                } else {
                                    l.tr("Средний уровень не выбран", "Medium level not selected")
                                }
                            ),
                            12.0,
                            p.t3,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = format!(
                            "{} {}",
                            l.tr("Очистить", "Clean"),
                            fmt_size(l == crate::config::Lang::Ru, bytes)
                        );
                        if button(
                            ui,
                            &p,
                            &label,
                            Kind::Primary,
                            Btn {
                                big: true,
                                icon: Some(Icon::Trash),
                                disabled: bytes == 0,
                                ..Btn::default()
                            },
                        )
                        .clicked()
                        {
                            go = true;
                        }
                        let mode = match policy {
                            crate::config::QuarantinePolicy::Off => {
                                l.tr("Сразу навсегда", "Delete permanently")
                            }
                            _ => {
                                let s = format!(
                                    "{} {} {}",
                                    l.tr("В карантин на", "To quarantine for"),
                                    self.cfg.quarantine_days,
                                    l.tr("дн.", "d")
                                );
                                ui.label(text(s, 12.0, p.t2));
                                ""
                            }
                        };
                        if !mode.is_empty() {
                            ui.label(text(mode, 12.0, p.lo));
                        }
                    });
                });
            });
        if go {
            self.start_clean(now);
        }
    }

    // --- 5 · cleaning ---------------------------------------------------------------------

    fn start_clean(&mut self, now: f64) {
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
        self.planned = self.selected_bytes().0;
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
        self.phase = Phase::Done;
        self.phase_t0 = now;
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
        let k = theme::since(ui.ctx(), self.phase_t0, 0.3);
        let partial = c.failed > 0;
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().circle_stroke(
                    r.center(),
                    20.0,
                    Stroke::new(2.0, if partial { p.me } else { p.hi }),
                );
                // The tick is drawn progressively with the counter.
                let (a, m, e) = (
                    r.center() + vec2(-8.0, 1.0),
                    r.center() + vec2(-2.5, 7.0),
                    r.center() + vec2(9.0, -6.0),
                );
                let first = (k * 2.0).min(1.0);
                let second = (k * 2.0 - 1.0).max(0.0);
                let mut pts = vec![a, a + (m - a) * first];
                if second > 0.0 {
                    pts.push(m + (e - m) * second);
                }
                ui.painter().add(egui::Shape::line(
                    pts,
                    Stroke::new(2.5, if partial { p.me } else { p.hi }),
                ));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(text(l.tr("Освобождено", "Freed"), 12.0, p.t3));
                    ui.label(
                        mono(
                            fmt_size(l == crate::config::Lang::Ru, (c.freed as f32 * k) as u64),
                            34.0,
                            p.t1,
                        )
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
                if let Some(d) = self.drives.get(self.sel_drive) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.label(text(
                                format!("{} {}", l.tr("Диск", "Drive"), self.drive_label()),
                                12.0,
                                p.t3,
                            ));
                            ui.label(mono(
                                format!(
                                    "{} → {}",
                                    fmt_size(
                                        l == crate::config::Lang::Ru,
                                        d.free.saturating_sub(c.freed)
                                    ),
                                    fmt_size(l == crate::config::Lang::Ru, d.free)
                                ),
                                14.0,
                                p.t1,
                            ));
                            ui.label(text(
                                format!(
                                    "{} {}",
                                    l.tr("Занято", "Used"),
                                    fmt_size(l == crate::config::Lang::Ru, d.used())
                                ),
                                12.0,
                                p.t3,
                            ));
                        });
                    });
                }
            });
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

    fn restore_latest(&mut self) {
        let want = Config::now_unix().saturating_sub(self.clean_secs as u64 + 600);
        let tx = self.msg_tx.clone();
        std::thread::spawn(move || {
            let q = Quarantine::default_location();
            let (mut ok, mut skipped) = (0, 0);
            for b in q.list().into_iter().filter(|b| b.created_unix >= want) {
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
