//! The animated scan screen. The real scan runs at full speed on worker threads; what
//! the user sees is a paced timeline (at least [`theme::MIN_SCAN_VISIBLE`] seconds,
//! one area after another) blended with the real numbers, so a fast disk never makes
//! the screen look frozen or skipped.

use super::clean::{group_digits, group_icon, group_name};
use super::icons::{self, Icon};
use super::theme::{self, Pal, alpha, mix};
use super::widgets::{self, Btn, Kind, button, mono, semi, text};
use super::{App, Phase};
use crate::config::Lang;
use crate::rules::{Group, Trust};
use crate::util::fmt_size;
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Layout, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    pos2, vec2,
};

pub struct Area {
    pub g: Group,
    pub weight: f32,
    pub dur: f64,
    pub active_at: Option<f64>,
    pub done_at: Option<f64>,
}

#[derive(Default)]
pub struct ScanVis {
    pub t0: f64,
    pub started: bool,
    pub real_done: bool,
    pub areas: Vec<Area>,
    pub lead: f64,
    pub fin: f64,
    pub min_total: f64,
    pub fin_at: Option<f64>,
    pub cur: String,
    pub cur_t: f64,
}

const GROUPS_ORDER: [Group; 5] = [
    Group::System,
    Group::Browsers,
    Group::Apps,
    Group::Dev,
    Group::Drive,
];

impl ScanVis {
    /// Builds the timeline for a scan of the chosen areas.
    pub fn begin(now: f64, scope: &[bool; 5]) -> Self {
        let groups: Vec<Group> = GROUPS_ORDER
            .iter()
            .zip(scope)
            .filter(|(_, on)| **on)
            .map(|(g, _)| *g)
            .collect();
        let weight = |g: Group| if g == Group::Drive { 3.0f32 } else { 1.0 };
        let total_w: f32 = groups.iter().map(|g| weight(*g)).sum::<f32>().max(1.0);
        let (lead, unit, fin, min_total) = if std::env::var_os("WINCLEANER_NO_MIN_SCAN").is_some() {
            (0.0, 0.0, 0.0, 0.0)
        } else if theme::reduce_motion() {
            (0.2, f64::from(1.6 / total_w), 0.3, theme::MIN_SCAN_REDUCED)
        } else {
            (
                0.45,
                f64::from(4.8 / total_w).clamp(0.3, 1.1),
                0.75,
                theme::MIN_SCAN_VISIBLE,
            )
        };
        Self {
            t0: now,
            started: false,
            real_done: false,
            areas: groups
                .into_iter()
                .map(|g| Area {
                    g,
                    weight: weight(g),
                    dur: unit * f64::from(weight(g)),
                    active_at: None,
                    done_at: None,
                })
                .collect(),
            lead,
            fin,
            min_total,
            fin_at: None,
            cur: String::new(),
            cur_t: 0.0,
        }
    }

    pub fn all_done(&self) -> bool {
        self.areas.iter().all(|a| a.done_at.is_some())
    }
}

impl App {
    fn group_ready(&self, g: Group) -> bool {
        self.scan.started
            && self
                .rows
                .iter()
                .filter(|r| r.cat.group == g)
                .all(|r| r.scanned)
    }

    /// Moves the scripted timeline forward; `true` when the results may be shown.
    pub fn advance_scan(&mut self, now: f64) -> bool {
        let n = self.scan.areas.len();
        for i in 0..n {
            if self.scan.areas[i].done_at.is_some() {
                continue;
            }
            if self.scan.areas[i].active_at.is_none() {
                let gate = if i == 0 {
                    self.scan.t0 + self.scan.lead
                } else {
                    self.scan.areas[i - 1].done_at.unwrap_or(f64::MAX)
                };
                if now < gate {
                    break;
                }
                self.scan.areas[i].active_at = Some(gate);
            }
            let (start, dur, g) = {
                let a = &self.scan.areas[i];
                (a.active_at.unwrap_or(now), a.dur, a.g)
            };
            if now - start >= dur && self.group_ready(g) {
                let nominal = start + dur;
                self.scan.areas[i].done_at = Some(if now - nominal > 0.1 { now } else { nominal });
            } else {
                break;
            }
        }
        if self.scan.all_done() && self.scan.fin_at.is_none() {
            let last = self
                .scan
                .areas
                .iter()
                .filter_map(|a| a.done_at)
                .fold(self.scan.t0, f64::max);
            self.scan.fin_at = Some(last + self.scan.fin);
        }
        self.scan.real_done
            && self.scan.fin_at.is_some_and(|f| now >= f)
            && now >= self.scan.t0 + self.scan.min_total
    }

    /// `(bytes, files)` the "Found" counter should head for right now.
    fn scan_target(&self, now: f64) -> (f64, f64) {
        let live = self.sh.totals();
        let total_b: u64 = self.rows.iter().map(|r| r.stats.bytes).sum();
        let total_f: u64 = self.rows.iter().map(|r| r.stats.files).sum();
        if self.scan.all_done() {
            return if self.scan.real_done {
                (total_b as f64, total_f as f64)
            } else {
                (live.bytes as f64, live.files as f64)
            };
        }
        let scanned_b: u64 = self
            .rows
            .iter()
            .filter(|r| r.scanned)
            .map(|r| r.stats.bytes)
            .sum();
        let scanned_f: u64 = self
            .rows
            .iter()
            .filter(|r| r.scanned)
            .map(|r| r.stats.files)
            .sum();
        let (mut b, mut f) = (0.0f64, 0.0f64);
        for a in &self.scan.areas {
            let (gb, gf) = self
                .rows
                .iter()
                .filter(|r| r.cat.group == a.g)
                .fold((0u64, 0u64), |(x, y), r| {
                    (x + r.stats.bytes, y + r.stats.files)
                });
            if a.done_at.is_some() {
                b += gb as f64;
                f += gf as f64;
            } else if let Some(t) = a.active_at {
                let mut ramp = ((now - t) / a.dur.max(0.001)).clamp(0.0, 1.0);
                if self.group_ready(a.g) {
                    b += gb as f64 * ramp;
                    f += gf as f64 * ramp;
                } else {
                    ramp = ramp.min(0.92);
                    b += live.bytes.saturating_sub(scanned_b) as f64 * ramp;
                    f += live.files.saturating_sub(scanned_f) as f64 * ramp;
                }
                break;
            } else {
                break;
            }
        }
        (b, f)
    }

    fn scan_progress(&self, now: f64) -> f32 {
        let total: f32 = self
            .scan
            .areas
            .iter()
            .map(|a| a.weight)
            .sum::<f32>()
            .max(1.0);
        let mut done = 0.0;
        for a in &self.scan.areas {
            if a.done_at.is_some() {
                done += a.weight;
            } else if let Some(t) = a.active_at {
                let mut ramp = ((now - t) / a.dur.max(0.001)).clamp(0.0, 1.0) as f32;
                if !self.group_ready(a.g) {
                    ramp = ramp.min(0.9);
                }
                done += a.weight * ramp;
            }
        }
        let f = done / total;
        if self.scan.all_done() && self.scan.real_done {
            1.0
        } else {
            f.min(0.99)
        }
    }

    fn scan_phase_text(&self) -> String {
        let l = self.l();
        if self.scan.all_done() {
            return if self.cfg.intel_enabled {
                l.tr(
                    "Сверяюсь с базой знаний (Cloud Intelligence)…",
                    "Checking the knowledge base (Cloud Intelligence)…",
                )
                .to_owned()
            } else {
                l.tr("Считаю итог…", "Adding it up…").to_owned()
            };
        }
        match self.scan.areas.iter().find(|a| a.done_at.is_none()) {
            Some(a) if a.active_at.is_some() => {
                let what = match a.g {
                    Group::System => l.tr(
                        "Читаю временные файлы Windows…",
                        "Reading Windows temp files…",
                    ),
                    Group::Browsers => l.tr("Проверяю кэши браузеров…", "Checking browser caches…"),
                    Group::Apps => l.tr(
                        "Смотрю кэши приложений и игр…",
                        "Looking at app and game caches…",
                    ),
                    Group::Dev => l.tr(
                        "Ищу кэши инструментов разработки…",
                        "Looking for developer tool caches…",
                    ),
                    Group::Drive => l.tr(
                        "Ищу крупные и забытые файлы по всему диску…",
                        "Looking for big and forgotten files across the drive…",
                    ),
                    Group::Rules => l.tr("Применяю правила папок…", "Applying folder rules…"),
                };
                what.to_owned()
            }
            _ => l.tr("Подготовка…", "Getting ready…").to_owned(),
        }
    }

    /// Folder shown under the counter: the real one while the walkers run, otherwise a
    /// location of the area being "revealed".
    fn scan_folder(&mut self, now: f64) -> String {
        if now - self.scan.cur_t < 0.12 && !self.scan.cur.is_empty() {
            return self.scan.cur.clone();
        }
        self.scan.cur_t = now;
        let mut s = if self.scan.real_done || self.sh.current_dir().is_empty() {
            String::new()
        } else {
            self.sh.current_dir()
        };
        if s.is_empty()
            && let Some(a) = self.scan.areas.iter().find(|a| a.done_at.is_none())
        {
            let roots: Vec<String> = self
                .rows
                .iter()
                .filter(|r| r.cat.group == a.g)
                .flat_map(|r| r.cat.targets.iter().map(|t| t.root.display().to_string()))
                .collect();
            if !roots.is_empty() {
                let k = ((now - a.active_at.unwrap_or(now)) / 0.25).max(0.0) as usize;
                s = roots[k % roots.len()].clone();
            }
        }
        if !s.is_empty() {
            self.scan.cur = s;
        }
        self.scan.cur.clone()
    }

    pub fn scanning_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let title = format!(
            "{} {}",
            l.tr("Сканирование", "Scanning"),
            self.drive_label()
        );
        let items = self.drive_items();
        let sel = self.sel_drive;
        let mut cancel = false;
        let mut picked: Option<usize> = None;
        self.header(
            ui,
            &title,
            l.tr(
                "Только чтение. Ничего не изменяется и не удаляется.",
                "Read-only. Nothing is changed or deleted.",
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
                super::clean::drive_switcher(ui, &p, l, &items, sel, &mut picked);
            },
        );
        if cancel {
            self.cancel_scan();
            return;
        }
        if let Some(i) = picked
            && i != self.sel_drive
        {
            let from = self.drive_label();
            self.cancel_scan();
            self.sel_drive = i;
            self.toast(
                format!(
                    "{} {from} {}",
                    l.tr("Сканирование", "Scan of"),
                    l.tr("отменено", "cancelled")
                ),
                now,
            );
            self.start_scan(now);
            return;
        }
        if self.skipped_note {
            self.admin_banner(ui);
            ui.add_space(theme::GAP);
        }
        let ctx = ui.ctx().clone();
        let serial = self.scan_serial;
        let id = move |k: &str| egui::Id::NULL.with((k, serial));
        let (tb, tf) = self.scan_target(now);
        let shown_b = widgets::follow(&ctx, id("sb"), tb as f32, 0.25).max(0.0);
        let shown_f = widgets::follow(&ctx, id("sf"), tf as f32, 0.25).max(0.0);
        let frac = widgets::follow(&ctx, id("sp"), self.scan_progress(now), 0.18);
        let done_n = self
            .scan
            .areas
            .iter()
            .filter(|a| a.done_at.is_some())
            .count();
        let total_n = self.scan.areas.len();
        let secs = (now - self.scan.t0).max(0.0) as u64;
        let phase = self.scan_phase_text();
        let folder = self.scan_folder(now);
        let reduced = theme::reduce_motion();

        // Hero card: ring + live counter + current folder.
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                let (rr, _) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::hover());
                // A soft pulse every time an area completes.
                let pulse = self
                    .scan
                    .areas
                    .iter()
                    .filter_map(|a| a.done_at)
                    .map(|d| 1.0 - ((now - d) as f32 / 0.24).clamp(0.0, 1.0))
                    .fold(0.0f32, f32::max);
                let scale = 1.0
                    + 0.03
                        * (pulse * std::f32::consts::PI).sin().abs()
                        * f32::from(u8::from(!reduced));
                let working = !(self.scan.all_done() && self.scan.real_done);
                widgets::ring(ui, &p, rr.center(), 48.0 * scale, 8.0, frac, working);
                ui.painter().text(
                    rr.center(),
                    Align2::CENTER_CENTER,
                    format!("{:.0}%", frac * 100.0),
                    FontId::new(20.0, theme::semi()),
                    p.t1,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(text(l.tr("Найдено", "Found"), 12.0, p.t3));
                    ui.label(
                        mono(fmt_size(l == Lang::Ru, shown_b as u64), 40.0, p.t1)
                            .family(theme::semi()),
                    );
                    ui.label(text(
                        format!(
                            "{} {} · {done_n}/{total_n} {} · {:02}:{:02}",
                            group_digits(shown_f as u64),
                            l.tr("файлов", "files"),
                            l.tr("областей", "areas"),
                            secs / 60,
                            secs % 60
                        ),
                        12.5,
                        p.t2,
                    ));
                    ui.add_space(4.0);
                    let w = ui.available_width();
                    let (bar, _) = ui.allocate_exact_size(vec2(w, 4.0), Sense::hover());
                    paint_bar(ui, &p, bar, frac, now, !reduced);
                    ui.add_space(4.0);
                    let (line, _) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
                    icons::draw(
                        ui.painter(),
                        Icon::Folder,
                        pos2(line.left() + 8.0, line.center().y),
                        14.0,
                        p.t3,
                    );
                    let f = FontId::monospace(12.0);
                    let shown = widgets::ellipsize_middle(ui, &folder, &f, (w - 24.0).max(40.0));
                    ui.painter().text(
                        pos2(line.left() + 22.0, line.center().y),
                        Align2::LEFT_CENTER,
                        shown,
                        f,
                        p.t3,
                    );
                    // The phase text cross-fades whenever it changes.
                    let pid = id("phase");
                    let (prev, t0): (String, f64) = ctx
                        .data(|d| d.get_temp(pid))
                        .unwrap_or_else(|| (phase.clone(), now));
                    let t0 = if prev == phase { t0 } else { now };
                    ctx.data_mut(|d| d.insert_temp(pid, (phase.clone(), t0)));
                    let a = if reduced {
                        1.0
                    } else {
                        ((now - t0) / 0.18).clamp(0.0, 1.0) as f32
                    };
                    ui.label(text(phase.clone(), 13.0, alpha(p.t1, a)));
                });
            });
        });
        ui.add_space(theme::GAP);

        // Areas + findings map.
        let w = ui.available_width();
        let h = (ui.available_height() - 4.0).max(120.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            ui.allocate_ui_with_layout(
                vec2((w - theme::GAP) * 0.46, h),
                Layout::top_down(Align::Min),
                |ui| {
                    self.areas_card(ui, now);
                },
            );
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), h),
                Layout::top_down(Align::Min),
                |ui| {
                    widgets::card(ui, &p, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semi(l.tr("Карта находок", "Findings map"), 13.0, p.t1));
                        ui.add_space(4.0);
                        let rect = ui
                            .allocate_space(vec2(ui.available_width(), (h - 64.0).max(100.0)))
                            .1;
                        self.treemap(ui, rect, now);
                    });
                },
            );
        });
    }

    fn areas_card(&self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semi(l.tr("Области", "Areas"), 13.0, p.t1));
            ui.add_space(4.0);
            for (i, a) in self.scan.areas.iter().enumerate() {
                // Rows slide in one after another.
                let k = if theme::reduce_motion() {
                    1.0
                } else {
                    theme::ease_out(
                        ((now - self.scan.t0 - 0.3 - 0.04 * i as f64) / 0.3).clamp(0.0, 1.0) as f32,
                    )
                };
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                let rect = rect.translate(vec2(0.0, 6.0 * (1.0 - k)));
                let pt = ui.painter();
                let c = pos2(rect.left() + 14.0, rect.center().y);
                let (bytes, files): (u64, u64) = self
                    .rows
                    .iter()
                    .filter(|r| r.cat.group == a.g)
                    .fold((0, 0), |(x, y), r| (x + r.stats.bytes, y + r.stats.files));
                let _ = files;
                if let Some(d) = a.done_at {
                    let since = (now - d) as f32;
                    let flash = if theme::reduce_motion() {
                        0.0
                    } else {
                        1.0 - (since / 0.08).clamp(0.0, 1.0)
                    };
                    pt.rect_filled(rect, CornerRadius::same(6), alpha(p.bg3, flash));
                    // The tick is drawn from 0 to 1 over 220 ms.
                    let t = if theme::reduce_motion() {
                        1.0
                    } else {
                        (since / 0.22).clamp(0.0, 1.0)
                    };
                    let (p0, p1, p2) = (
                        c + vec2(-5.0, 0.5),
                        c + vec2(-1.5, 4.0),
                        c + vec2(5.5, -3.5),
                    );
                    let first = (t * 2.0).min(1.0);
                    let second = (t * 2.0 - 1.0).max(0.0);
                    let mut pts = vec![p0, p0 + (p1 - p0) * first];
                    if second > 0.0 {
                        pts.push(p1 + (p2 - p1) * second);
                    }
                    pt.add(Shape::line(pts, Stroke::new(2.0, alpha(p.hi, k))));
                } else if a.active_at.is_some() {
                    pt.rect_filled(rect, CornerRadius::same(6), alpha(p.acc, 0.07 * k));
                    widgets::spinner(pt, ui.ctx(), c, 16.0, alpha(p.acc, k));
                } else {
                    pt.circle_stroke(c, 5.5, Stroke::new(1.5, alpha(p.line2, k)));
                }
                icons::draw(
                    pt,
                    group_icon(a.g),
                    pos2(rect.left() + 42.0, rect.center().y),
                    18.0,
                    alpha(p.t2, k),
                );
                pt.text(
                    pos2(rect.left() + 60.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    group_name(l, a.g),
                    FontId::new(13.0, egui::FontFamily::Proportional),
                    alpha(
                        if a.done_at.is_some() || a.active_at.is_some() {
                            p.t1
                        } else {
                            p.t3
                        },
                        k,
                    ),
                );
                let (txt, col, font) = if let Some(d) = a.done_at {
                    let up = theme::ease_out(((now - d) as f32 / 0.4).clamp(0.0, 1.0));
                    (
                        fmt_size(l == Lang::Ru, (bytes as f32 * up) as u64),
                        p.t2,
                        FontId::monospace(12.0),
                    )
                } else if a.active_at.is_some() {
                    (
                        l.tr("сканирую…", "scanning…").to_owned(),
                        p.acc,
                        FontId::new(12.0, egui::FontFamily::Proportional),
                    )
                } else {
                    (
                        l.tr("в очереди", "queued").to_owned(),
                        p.t3,
                        FontId::new(12.0, egui::FontFamily::Proportional),
                    )
                };
                pt.text(
                    pos2(rect.right() - 10.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    txt,
                    font,
                    alpha(col, k),
                );
                // Trust dot of the area: green if everything found there is safe.
                let _ = Trust::High;
            }
        });
    }

    pub fn cancel_scan(&mut self) {
        self.sh
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.rows.clear();
        self.rx = None;
        self.phase = Phase::Idle;
    }

    /// Squarified-ish map of what was found; blocks grow in when their area completes.
    pub fn treemap(&self, ui: &Ui, rect: Rect, now: f64) {
        let (p, l) = (self.p, self.l());
        let reveal: Vec<(f64, Group)> = self
            .scan
            .areas
            .iter()
            .filter_map(|a| a.done_at.map(|d| (d, a.g)))
            .collect();
        let revealed = |g: Group| reveal.iter().find(|x| x.1 == g).map(|x| x.0);
        let phase_results = self.phase != Phase::Scanning;
        let mut items: Vec<(&super::Row, u64, f64)> = self
            .rows
            .iter()
            .filter(|r| r.stats.bytes > 0)
            .filter_map(|r| {
                if phase_results {
                    Some((r, r.stats.bytes, 0.0))
                } else {
                    revealed(r.cat.group).map(|d| (r, r.stats.bytes, d))
                }
            })
            .collect();
        items.sort_by_key(|x| std::cmp::Reverse(x.1));
        if items.is_empty() {
            // Empty map: dashed placeholders "waiting for findings".
            let shift = if theme::reduce_motion() {
                0.0
            } else {
                now as f32 * 30.0
            };
            let ph = [
                (0.0, 0.0, 0.6, 0.55),
                (0.6, 0.0, 0.4, 0.3),
                (0.6, 0.3, 0.4, 0.25),
                (0.0, 0.55, 0.35, 0.45),
                (0.35, 0.55, 0.65, 0.45),
            ];
            for (x, y, w, h) in ph {
                let r = Rect::from_min_size(
                    pos2(
                        rect.left() + rect.width() * x,
                        rect.top() + rect.height() * y,
                    ),
                    vec2(rect.width() * w, rect.height() * h),
                )
                .shrink(3.0);
                let pts = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ];
                for s in Shape::dashed_line_with_offset(
                    &pts,
                    Stroke::new(1.0, alpha(p.line2, 0.8)),
                    &[5.0],
                    &[5.0],
                    shift,
                ) {
                    ui.painter().add(s);
                }
            }
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                l.tr("Находки появятся здесь", "Findings will appear here"),
                FontId::new(12.5, egui::FontFamily::Proportional),
                p.t3,
            );
            return;
        }
        let mut area = rect;
        let mut left: u64 = items.iter().map(|x| x.1).sum();
        for (n, (r, b, appeared)) in items.iter().enumerate() {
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
            let k = if phase_results || theme::reduce_motion() {
                1.0
            } else {
                theme::ease_out(((now - appeared) as f32 / 0.32).clamp(0.0, 1.0))
            };
            if k < 1.0 {
                ui.ctx().request_repaint();
            }
            // Grows from the centre of its cell.
            let c = Rect::from_center_size(cell.center(), cell.size() * k.max(0.05)).shrink(1.5);
            ui.painter().rect(
                c,
                CornerRadius::same(6),
                alpha(col, 0.14 * k),
                Stroke::new(1.0, alpha(col, 0.5 * k)),
                StrokeKind::Inside,
            );
            if c.width() > 70.0 && c.height() > 34.0 && k > 0.7 {
                let clip = ui.painter().with_clip_rect(c.shrink(4.0));
                clip.text(
                    c.min + vec2(8.0, 8.0),
                    Align2::LEFT_TOP,
                    self.cat_title(&r.cat),
                    FontId::new(12.0, theme::semi()),
                    p.t1,
                );
                clip.text(
                    c.min + vec2(8.0, 24.0),
                    Align2::LEFT_TOP,
                    fmt_size(l == Lang::Ru, *b),
                    FontId::monospace(11.5),
                    p.t2,
                );
            }
        }
    }
}

/// 4 px bar: filled part plus a light shimmer that keeps moving even when the value is steady.
fn paint_bar(ui: &Ui, p: &Pal, rect: Rect, frac: f32, now: f64, shimmer: bool) {
    let pt = ui.painter();
    let r = CornerRadius::same(2);
    pt.rect_filled(rect, r, p.bg3);
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(4.0);
    let fill = Rect::from_min_size(rect.min, vec2(w, rect.height()));
    pt.rect_filled(fill, r, p.acc);
    if shimmer && frac < 1.0 {
        let t = (now as f32 % 1.4) / 1.4;
        let x = egui::lerp(fill.left() - 40.0..=fill.right(), t);
        let s = Rect::from_min_max(
            pos2(x.max(fill.left()), fill.top()),
            pos2((x + 40.0).min(fill.right()), fill.bottom()),
        );
        if s.width() > 0.0 {
            pt.rect_filled(s, r, alpha(mix(p.acc, egui::Color32::WHITE, 0.6), 0.55));
        }
    }
}
