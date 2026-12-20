//! "Journal": every cleaning is recorded; a row opens to show what exactly was removed.
//! Files that went to the Recycle Bin are restored from Explorer; batches left by the old
//! own-quarantine mode (if any) can still be restored here.

use super::auto_page::pages_widgets as pw;
use super::icons::Icon;
use super::theme;
use super::widgets::{self, Btn, Kind, button, mono, semi, text};
use super::{App, Msg};
use crate::config::{Config, HistCat, HistoryItem, Lang};
use crate::quarantine::{BatchInfo, Quarantine};
use crate::rules::Trust;
use crate::util::{fmt_date, fmt_day, fmt_hm, fmt_size};
use eframe::egui::{self, Align, Align2, FontId, Layout, Rect, Sense, Ui, pos2, vec2};
use std::time::Instant;

const CARD_H: f32 = 100.0;

fn source_name(l: Lang, s: &str) -> &'static str {
    match s {
        "auto" => l.tr("Автоочистка", "Auto-clean"),
        "rule" => l.tr("Правило папки", "Folder rule"),
        _ => l.tr("Вручную", "Manual"),
    }
}

/// The old quarantine batch that belongs to a journal entry, if it still exists. Entries
/// that know their batch id use it; older ones are matched by time, and a batch belongs
/// to the single closest entry only, so "Restore" can never bring back another run's files.
fn batch_of<'a>(
    batches: &'a [BatchInfo],
    all: &[HistoryItem],
    h: &HistoryItem,
) -> Option<&'a BatchInfo> {
    if !h.batch_id.is_empty() {
        return batches.iter().find(|b| b.id == h.batch_id);
    }
    if !h.is_legacy_quarantine() {
        return None;
    }
    let closest = |b: &BatchInfo| {
        all.iter()
            .filter(|x| x.batch_id.is_empty() && x.is_legacy_quarantine())
            .min_by_key(|x| x.unix.abs_diff(b.created_unix))
            .is_some_and(|x| x.unix == h.unix)
    };
    batches
        .iter()
        .filter(|b| b.created_unix.abs_diff(h.unix) <= 1800)
        .min_by_key(|b| b.created_unix.abs_diff(h.unix))
        .filter(|b| closest(b))
}

fn trust_of(c: &HistCat) -> Trust {
    match c.trust.as_str() {
        "medium" => Trust::Medium,
        "low" => Trust::Low,
        _ => Trust::High,
    }
}

impl App {
    fn hist_cat_title(&self, c: &HistCat) -> String {
        if !c.title.is_empty() {
            return c.title.clone();
        }
        crate::i18n::cat_name(self.l(), &c.id)
            .map(str::to_owned)
            .unwrap_or_else(|| c.id.clone())
    }

    pub fn page_journal(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let batches = self.quarantine_list();
        let off = crate::sys::local_offset_secs();
        self.header(
            ui,
            l.tr("Журнал", "Journal"),
            l.tr(
                "Каждая очистка: когда, что и сколько удалено. Нажмите на запись, чтобы увидеть подробности.",
                "Every cleaning: when, what and how much was removed. Click an entry for details.",
            ),
            |_| {},
        );
        let mut restore: Option<String> = None;
        let mut purge = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                self.journal_cards(ui, off);
                ui.add_space(theme::GAP);
                if !batches.is_empty() {
                    self.legacy_card(ui, &batches, off, &mut restore, &mut purge);
                    ui.add_space(theme::GAP);
                }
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
                self.history_table(ui, &history, &batches, off, &mut restore);
                ui.add_space(theme::PAD);
            });
        if purge {
            let tx = self.msg_tx.clone();
            std::thread::spawn(move || {
                Quarantine::default_location().purge_older_than(0);
                let _ = tx.send(Msg::Purged);
            });
        }
        if let Some(id) = restore {
            let tx = self.msg_tx.clone();
            std::thread::spawn(move || {
                let rep = Quarantine::default_location().restore(&id);
                let _ = tx.send(Msg::Restored(id, rep.restored, rep.skipped));
            });
            self.toast(l.tr("Восстанавливаю…", "Restoring…"), now);
        }
    }

    /// Three equal cards: all-time total, last cleaning, where to restore from.
    fn journal_cards(&mut self, ui: &mut Ui, off: i64) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        let last = self.cfg.history.last().cloned();
        let n = self.cfg.history.len() as u64;
        let total = self.cfg.total_freed_bytes;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            let avail = ui.available_width() - 2.0 * theme::GAP;
            let widths = [avail * 0.30, avail * 0.30, avail * 0.40];
            for (i, w) in widths.into_iter().enumerate() {
                ui.allocate_ui_with_layout(vec2(w, CARD_H), Layout::top_down(Align::Min), |ui| {
                    widgets::card(ui, &p, |ui| {
                        ui.set_width(w - 34.0);
                        ui.set_min_height(CARD_H - 34.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        match i {
                            0 => {
                                ui.label(text(
                                    l.tr("Удалено всего", "Removed in total"),
                                    12.0,
                                    p.t3,
                                ));
                                ui.label(
                                    mono(fmt_size(ru, total), 20.0, p.t1).family(theme::semi()),
                                );
                                ui.label(text(
                                    if ru {
                                        format!(
                                            "{} {}",
                                            pw::group_digits(n),
                                            pw::plural_ru(n, "очистка", "очистки", "очисток")
                                        )
                                    } else {
                                        format!(
                                            "{n} {}",
                                            if n == 1 { "cleaning" } else { "cleanings" }
                                        )
                                    },
                                    12.0,
                                    p.t3,
                                ));
                            }
                            1 => {
                                ui.label(text(
                                    l.tr("Последняя очистка", "Last cleaning"),
                                    12.0,
                                    p.t3,
                                ));
                                match &last {
                                    Some(h) => {
                                        ui.label(
                                            mono(
                                                format!(
                                                    "{} {}",
                                                    fmt_day(h.unix, off),
                                                    fmt_hm(h.unix, off)
                                                ),
                                                20.0,
                                                p.t1,
                                            )
                                            .family(theme::semi()),
                                        );
                                        ui.label(text(
                                            format!(
                                                "{} {}",
                                                fmt_size(ru, h.freed),
                                                l.tr("удалено", "removed")
                                            ),
                                            12.0,
                                            p.t3,
                                        ));
                                    }
                                    None => {
                                        ui.label(mono("—", 20.0, p.t1).family(theme::semi()));
                                        ui.label(text(
                                            l.tr("пока не было", "none yet"),
                                            12.0,
                                            p.t3,
                                        ));
                                    }
                                }
                            }
                            _ => {
                                ui.label(text(
                                    l.tr("Вернуть удалённое", "Get files back"),
                                    12.0,
                                    p.t3,
                                ));
                                ui.add(
                                    egui::Label::new(text(
                                        l.tr(
                                            "Удалённое лежит в Корзине Windows",
                                            "Removed files wait in the Windows Recycle Bin",
                                        ),
                                        12.0,
                                        p.t2,
                                    ))
                                    .truncate(),
                                );
                                if button(
                                    ui,
                                    &p,
                                    l.tr("Открыть Корзину", "Open Recycle Bin"),
                                    Kind::Secondary,
                                    Btn {
                                        compact: true,
                                        icon: Some(Icon::Restore),
                                        ..Btn::default()
                                    },
                                )
                                .clicked()
                                {
                                    crate::sys::open_recycle_bin();
                                }
                            }
                        }
                    });
                });
            }
        });
    }

    /// Batches that the previous version put into its own quarantine folder.
    fn legacy_card(
        &mut self,
        ui: &mut Ui,
        batches: &[BatchInfo],
        off: i64,
        restore: &mut Option<String>,
        purge: &mut bool,
    ) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        let ttl = u64::from(self.cfg.quarantine_days) * 86_400;
        let total: u64 = batches.iter().map(|b| b.bytes).sum();
        let armed = self
            .set_ui
            .purge_armed
            .is_some_and(|t| t.elapsed().as_secs() < 5);
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                ui.label(semi(l.tr("Старый карантин", "Old quarantine"), 14.0, p.t1));
                ui.label(text(fmt_size(ru, total), 12.5, p.t3));
            });
            ui.label(text(
                l.tr(
                    "Эти файлы остались от прежней версии. Верните их или удалите насовсем — новые очистки идут в Корзину.",
                    "These files are left from an earlier version. Restore them or delete them for good — new cleanings go to the Recycle Bin.",
                ),
                12.0,
                p.t3,
            ));
            for b in batches {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                let pt = ui.painter();
                pt.text(
                    rect.left_center(),
                    Align2::LEFT_CENTER,
                    format!(
                        "{} {}",
                        fmt_day(b.created_unix, off),
                        fmt_hm(b.created_unix, off)
                    ),
                    FontId::monospace(12.5),
                    p.t1,
                );
                pw::paint_trunc(
                    pt,
                    rect.left_center() + vec2(130.0, 0.0),
                    &format!(
                        "{} · {} · {} {}",
                        pw::files(ru, b.files as u64),
                        fmt_size(ru, b.bytes),
                        l.tr("до", "until"),
                        fmt_day(b.created_unix + ttl, off)
                    ),
                    FontId::new(12.5, egui::FontFamily::Proportional),
                    p.t2,
                    rect.width() - 130.0 - 140.0,
                );
                let mut cu = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_center_size(
                            rect.right_center() - vec2(60.0, 0.0),
                            vec2(120.0, 28.0),
                        ))
                        .layout(Layout::right_to_left(Align::Center)),
                );
                if button(
                    &mut cu,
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
                    *restore = Some(b.id.clone());
                }
            }
            widgets::separator(ui, &p);
            ui.horizontal(|ui| {
                ui.label(text(l.tr("Хранить", "Keep for"), 13.0, p.t2));
                widgets::stepper(
                    ui,
                    &p,
                    &mut self.cfg.quarantine_days,
                    1,
                    365,
                    l.tr("дней", "days"),
                );
                ui.add_space(8.0);
                let label = if armed {
                    l.tr("Точно удалить навсегда?", "Really delete for good?")
                } else {
                    l.tr("Удалить старый карантин", "Delete old quarantine")
                };
                if button(
                    ui,
                    &p,
                    label,
                    Kind::Danger,
                    Btn {
                        compact: true,
                        icon: Some(Icon::Trash),
                        ..Btn::default()
                    },
                )
                .clicked()
                {
                    if armed {
                        *purge = true;
                        self.set_ui.purge_armed = None;
                    } else {
                        self.set_ui.purge_armed = Some(Instant::now());
                    }
                }
            });
        });
    }

    fn history_table(
        &mut self,
        ui: &mut Ui,
        history: &[HistoryItem],
        batches: &[BatchInfo],
        off: i64,
        restore: &mut Option<String>,
    ) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        let day_now = (Config::now_unix() as i64 + off).div_euclid(86_400);
        let ttl = u64::from(self.cfg.quarantine_days) * 86_400;
        // Column x offsets as fractions of the row, so nothing collides in a narrow window.
        let cols = |w: f32| {
            let inner = w - 40.0 - 12.0;
            (
                40.0,
                40.0 + inner * 0.30,
                40.0 + inner * 0.52,
                40.0 + inner * 0.70,
                inner,
            )
        };
        let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        let (x_when, x_src, x_size, x_stat, _) = cols(hr.width());
        for (x, s) in [
            (x_when, l.tr("Когда", "When")),
            (x_src, l.tr("Источник", "Source")),
            (x_size, l.tr("Удалено", "Removed")),
            (x_stat, l.tr("Куда ушло", "Where it went")),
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
            let open = self.set_ui.hist_open.contains(&h.unix);
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), theme::ROW_H), Sense::click());
            let hv = theme::anim(ui.ctx(), r.id, r.hovered(), 0.10);
            let ot = theme::anim(ui.ctx(), r.id.with("open"), open, 0.26);
            let pt = ui.painter();
            pt.rect_filled(
                rect,
                egui::CornerRadius::same(theme::R_BTN),
                theme::alpha(p.bg2, (hv * 0.8).max(ot)),
            );
            let (x_when, x_src, x_size, x_stat, _) = cols(rect.width());
            let c = rect.left_center();
            pw::chevron(pt, c + vec2(20.0, 0.0), ot, mix_t(&p, hv, ot));
            let when = if (h.unix as i64 + off).div_euclid(86_400) == day_now {
                format!("{} {}", l.tr("Сегодня", "Today"), fmt_hm(h.unix, off))
            } else {
                format!("{} {}", fmt_day(h.unix, off), fmt_hm(h.unix, off))
            };
            pw::paint_trunc(
                pt,
                c + vec2(x_when, 0.0),
                &when,
                FontId::monospace(12.5),
                p.t1,
                x_src - x_when - 8.0,
            );
            pw::paint_trunc(
                pt,
                c + vec2(x_src, 0.0),
                source_name(l, &h.source),
                FontId::new(13.0, egui::FontFamily::Proportional),
                p.t2,
                x_size - x_src - 8.0,
            );
            pw::paint_trunc(
                pt,
                c + vec2(x_size, 0.0),
                &fmt_size(ru, h.freed),
                FontId::monospace(12.5),
                p.t1,
                x_stat - x_size - 8.0,
            );
            let batch = batch_of(batches, history, h);
            let (status, color) = self.status_of(h, batch, ttl, off);
            let g = pt.layout_no_wrap(status.clone(), FontId::new(11.5, theme::semi()), color);
            let room = rect.right() - 8.0 - (rect.left() + x_stat);
            if g.size().x + 16.0 <= room {
                pw::paint_pill(pt, &p, pos2(rect.left() + x_stat, c.y), &status, color);
            } else {
                pw::paint_trunc(
                    pt,
                    pos2(rect.left() + x_stat, c.y),
                    &status,
                    FontId::new(12.0, theme::semi()),
                    color,
                    room,
                );
            }
            widgets::focus_ring(ui, &p, &r, rect, theme::R_BTN);
            widgets::pointer(&r);
            if r.clicked() {
                if open {
                    self.set_ui.hist_open.remove(&h.unix);
                } else {
                    self.set_ui.hist_open.insert(h.unix);
                }
            }
            if ot > 0.0 {
                self.detail(ui, h, batch, ot, off, restore);
            }
            widgets::separator(ui, &p);
        }
    }

    /// Text + colour of the "where it went" pill.
    fn status_of(
        &self,
        h: &HistoryItem,
        batch: Option<&BatchInfo>,
        ttl: u64,
        off: i64,
    ) -> (String, egui::Color32) {
        let (p, l) = (self.p, self.l());
        match h.mode.as_str() {
            "recycle" => (l.tr("В Корзину", "To Recycle Bin").to_owned(), p.acc),
            "mixed" => (
                l.tr("Частично в Корзину", "Partly to Recycle Bin")
                    .to_owned(),
                p.acc,
            ),
            "permanent" => (l.tr("Навсегда", "Permanently").to_owned(), p.lo),
            _ if h.quarantined == 0 => (l.tr("Навсегда", "Permanently").to_owned(), p.lo),
            _ if batch.is_some() => (
                format!(
                    "{} {}",
                    l.tr("Карантин до", "Quarantine until"),
                    fmt_day(h.unix + ttl, off)
                ),
                p.acc,
            ),
            _ => (
                l.tr("Карантин: срок истёк", "Quarantine expired")
                    .to_owned(),
                p.t3,
            ),
        }
    }

    /// The expanded body of a journal row.
    fn detail(
        &self,
        ui: &mut Ui,
        h: &HistoryItem,
        batch: Option<&BatchInfo>,
        t: f32,
        off: i64,
        restore: &mut Option<String>,
    ) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        let id = ui.make_persistent_id(("journal-detail", h.unix));
        let full: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
        let w = ui.available_width();
        let cur = if full > 0.0 { full * t } else { 1.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(w, cur), Sense::hover());
        let clip = rect.intersect(ui.clip_rect());
        let pt = ui.painter().with_clip_rect(clip);
        pt.rect_filled(
            rect,
            egui::CornerRadius::same(theme::R_BTN),
            theme::alpha(p.bg2, 1.0),
        );
        let inner = Rect::from_min_size(rect.min + vec2(16.0, 12.0), vec2(w - 32.0, 10_000.0));
        let mut cu = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        cu.set_clip_rect(clip);
        cu.spacing_mut().item_spacing.y = 8.0;
        let iw = inner.width();

        // Summary.
        let mut parts: Vec<String> = vec![pw::files(ru, h.files)];
        if !h.cats.is_empty() {
            parts.push(pw::categories(ru, h.cats.len() as u64));
        }
        if h.duration_ms > 0 {
            parts.push(pw::fmt_dur(ru, h.duration_ms));
        }
        if !h.drive.is_empty() {
            parts.push(format!("{} {}", l.tr("диск", "drive"), h.drive));
        }
        cu.label(text(parts.join(" · "), 12.5, p.t2));
        cu.label(text(
            format!(
                "{} · {}",
                source_name(l, &h.source),
                fmt_date(h.unix, off) + " " + &fmt_hm(h.unix, off)
            ),
            12.0,
            p.t3,
        ));

        // Where the files went.
        let (head, note): (&str, &str) = match h.mode.as_str() {
            "recycle" => (
                l.tr("Отправлено в Корзину", "Sent to the Recycle Bin"),
                l.tr(
                    "Файлы можно вернуть из Корзины в Проводнике, пока вы её не очистили. Место на диске освободится после очистки Корзины.",
                    "You can bring the files back from the Recycle Bin in Explorer until you empty it. Disk space is freed once the Recycle Bin is emptied.",
                ),
            ),
            "mixed" => (
                l.tr("Частично в Корзину", "Partly to the Recycle Bin"),
                l.tr(
                    "Часть файлов в Корзине (их можно вернуть), временные кэши стёрты сразу — они пересоздаются сами.",
                    "Some files are in the Recycle Bin (restorable); temporary caches were erased at once — they rebuild themselves.",
                ),
            ),
            "permanent" => (
                l.tr("Удалено навсегда", "Deleted permanently"),
                l.tr("Вернуть эти файлы нельзя.", "These files cannot be brought back."),
            ),
            _ if h.quarantined > 0 => (
                l.tr("Был карантин", "Went to quarantine"),
                l.tr(
                    "Запись из прошлой версии: файлы лежали в карантине WinCleaner.",
                    "An entry from an earlier version: the files were kept in WinCleaner's quarantine.",
                ),
            ),
            _ => (
                l.tr("Удалено навсегда", "Deleted permanently"),
                l.tr("Вернуть эти файлы нельзя.", "These files cannot be brought back."),
            ),
        };
        cu.label(semi(head, 13.0, p.t1));
        cu.label(text(note, 12.0, p.t3));

        // Categories.
        if h.cats.is_empty() {
            cu.label(text(
                l.tr(
                    "Раскладка по категориям для этой записи не сохранилась — она записывается у очисток, сделанных в новой версии.",
                    "No per-category breakdown was saved for this entry — new cleanings record it.",
                ),
                12.0,
                p.t3,
            ));
        } else {
            let (hr, _) = cu.allocate_exact_size(vec2(iw, 20.0), Sense::hover());
            let (x_lvl, x_size_r, x_files_r) = (iw * 0.50, iw * 0.80, iw);
            for (x, s, right) in [
                (0.0, l.tr("Категория", "Category"), false),
                (x_lvl, l.tr("Уровень", "Level"), false),
                (x_size_r, l.tr("Размер", "Size"), true),
                (x_files_r, l.tr("Файлов", "Files"), true),
            ] {
                let pos = pos2(hr.left() + x, hr.center().y);
                let font = FontId::new(11.0, theme::semi());
                if right {
                    pw::paint_trunc_right(cu.painter(), pos, s, font, p.t3, 80.0);
                } else {
                    pw::paint_trunc(cu.painter(), pos, s, font, p.t3, 120.0);
                }
            }
            for c in &h.cats {
                let (rr, _) = cu.allocate_exact_size(vec2(iw, 26.0), Sense::hover());
                let pt = cu.painter();
                let cy = rr.center().y;
                pt.line_segment(
                    [pos2(rr.left(), rr.top()), pos2(rr.right(), rr.top())],
                    egui::Stroke::new(1.0, theme::alpha(p.line, 0.7)),
                );
                pw::paint_trunc(
                    pt,
                    pos2(rr.left(), cy),
                    &self.hist_cat_title(c),
                    FontId::new(12.5, egui::FontFamily::Proportional),
                    p.t1,
                    x_lvl - 12.0,
                );
                let tr = trust_of(c);
                widgets::trust_glyph(pt, &p, pos2(rr.left() + x_lvl + 7.0, cy), 11.0, tr);
                pw::paint_trunc(
                    pt,
                    pos2(rr.left() + x_lvl + 20.0, cy),
                    widgets::trust_name(l, tr),
                    FontId::new(12.0, egui::FontFamily::Proportional),
                    p.t2,
                    x_size_r - x_lvl - 100.0,
                );
                pw::paint_trunc_right(
                    pt,
                    pos2(rr.left() + x_size_r, cy),
                    &fmt_size(ru, c.bytes),
                    FontId::monospace(12.0),
                    p.t1,
                    90.0,
                );
                pw::paint_trunc_right(
                    pt,
                    pos2(rr.right(), cy),
                    &pw::group_digits(c.files),
                    FontId::monospace(12.0),
                    p.t2,
                    80.0,
                );
            }
        }
        if h.errors > 0 {
            cu.label(text(
                format!(
                    "{} {}",
                    l.tr("Не удалось удалить:", "Could not remove:"),
                    pw::files(ru, h.errors)
                ) + &format!(
                    " — {}",
                    l.tr(
                        "файлы остались на месте (заняты, нет доступа или изменились)",
                        "files stayed in place (in use, no permission or changed)"
                    )
                ),
                12.0,
                p.me,
            ));
        }
        // Actions.
        let mut act = None;
        if let Some(b) = batch {
            if button(
                &mut cu,
                &p,
                l.tr("Восстановить из карантина", "Restore from quarantine"),
                Kind::Secondary,
                Btn {
                    compact: true,
                    icon: Some(Icon::Restore),
                    ..Btn::default()
                },
            )
            .clicked()
            {
                act = Some(b.id.clone());
            }
        } else if h.quarantined > 0
            && !h.is_legacy_quarantine()
            && button(
                &mut cu,
                &p,
                l.tr("Открыть Корзину", "Open Recycle Bin"),
                Kind::Secondary,
                Btn {
                    compact: true,
                    icon: Some(Icon::Restore),
                    ..Btn::default()
                },
            )
            .clicked()
        {
            crate::sys::open_recycle_bin();
        }
        if act.is_some() {
            *restore = act;
        }
        let natural = cu.min_rect().height() + 12.0 + 12.0;
        ui.ctx().data_mut(|d| d.insert_temp(id, natural));
        if (natural - full).abs() > 0.5 || t < 1.0 {
            ui.ctx().request_repaint();
        }
    }
}

fn mix_t(p: &theme::Pal, hover: f32, open: f32) -> egui::Color32 {
    theme::mix(p.t3, p.t1, hover.max(open))
}
