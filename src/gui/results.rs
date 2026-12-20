//! The results screen: one honest number (what Clean will do), quick selection presets,
//! level filters, and the list of what was found.

use super::clean::{cat_icon, group_digits, group_name, short_path};
use super::icons::{self, Icon};
use super::select::{self, Preset};
use super::theme::{self, Pal, alpha, anim, mix};
use super::widgets::{self, Btn, Check, Kind, button, mono, semi, text};
use super::{App, CachedScan, FileRow, Msg, Phase, Sort};
use crate::config::{Lang, QuarantinePolicy};
use crate::intel::{self, Reason};
use crate::rules::{Group, Special, Trust};
use crate::scanner::{self, Options};
use crate::util::fmt_size;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use std::sync::Arc;

const GROUPS: [Group; 6] = [
    Group::System,
    Group::Browsers,
    Group::Apps,
    Group::Dev,
    Group::Drive,
    Group::Rules,
];
const TRUSTS: [Trust; 3] = [Trust::High, Trust::Medium, Trust::Low];

impl App {
    pub fn drive_key(&self, i: usize) -> String {
        self.drives
            .get(i)
            .map(|d| d.root.display().to_string())
            .unwrap_or_default()
    }

    /// Switches the drive on the Scanning / Results screens. The results of the drive
    /// being left are kept; coming back to a scanned drive is instant.
    pub fn switch_drive(&mut self, i: usize, now: f64) {
        if i == self.sel_drive || i >= self.drives.len() {
            return;
        }
        if self.phase == Phase::Results && !self.rows.is_empty() {
            let key = self.drive_key(self.sel_drive);
            let rows = std::mem::take(&mut self.rows);
            self.cache.insert(
                key,
                CachedScan {
                    rows,
                    unix: self.results_unix,
                    secs: self.scan_secs,
                },
            );
        }
        self.sel_drive = i;
        self.filter = None;
        self.search.clear();
        self.search_open = false;
        if let Some(c) = self.cache.remove(&self.drive_key(i)) {
            self.rows = c.rows;
            self.results_unix = c.unix;
            self.scan_secs = c.secs;
            self.phase = Phase::Results;
            self.phase_t0 = now;
            let off = crate::sys::local_offset_secs();
            let l = self.l();
            self.toast(
                format!(
                    "{} {} {} {}",
                    l.tr("Результаты", "Results for"),
                    self.drive_label(),
                    l.tr("от", "from"),
                    crate::util::fmt_hm(c.unix, off)
                ),
                now,
            );
        } else {
            self.start_scan(now);
        }
    }

    fn level_rows(&self, t: Trust) -> usize {
        self.rows
            .iter()
            .filter(|r| r.stats.bytes > 0 && r.cat.trust == t)
            .count()
    }

    /// Does the current filter/search let this row through?
    fn row_visible(&self, i: usize, needle: &str) -> bool {
        let r = &self.rows[i];
        r.stats.bytes > 0
            && self.filter.is_none_or(|f| r.cat.trust == f)
            && (needle.is_empty() || self.cat_title(&r.cat).to_lowercase().contains(needle))
    }

    fn mode_note(&self) -> (String, bool) {
        let l = self.l();
        match self.cfg.quarantine {
            QuarantinePolicy::Off => (
                l.tr("Удаляется сразу и навсегда", "Deleted at once, for good")
                    .to_owned(),
                true,
            ),
            _ => (
                l.tr(
                    "Удалённое попадёт в Корзину — вернуть можно оттуда",
                    "Deleted items go to the Recycle Bin — you can restore them from there",
                )
                .to_owned(),
                false,
            ),
        }
    }

    pub fn results_ui(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        let title = format!("{} · {}", l.tr("Результаты", "Results"), self.drive_label());
        let items = self.drive_items();
        let sel_drive = self.sel_drive;
        let off = crate::sys::local_offset_secs();
        let sub = format!(
            "{} {} · {}",
            l.tr("Сканирование в", "Scanned at"),
            crate::util::fmt_hm(self.results_unix, off),
            l.tr(
                "ничего не удалится, пока вы не нажмёте «Очистить»",
                "nothing is deleted until you press Clean"
            )
        );
        let mut rescan = false;
        let mut picked = None;
        self.header(ui, &title, &sub, |ui| {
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
            super::clean::drive_switcher(ui, &p, l, &items, sel_drive, &mut picked);
        });
        if rescan {
            self.start_scan(now);
            return;
        }
        if let Some(i) = picked {
            self.switch_drive(i, now);
            return;
        }
        // Everything below the header scrolls as one page; only the Clean bar stays put.
        let page_h = (ui.available_height() - 72.0).max(160.0);
        let (t, sel_shown) = egui::ScrollArea::vertical()
            .id_salt("results")
            .max_height(page_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
        ui.set_width(ui.available_width() - 10.0);
        if self.skipped_note {
            self.admin_banner(ui);
            ui.add_space(theme::GAP);
        }
        let ctx = ui.ctx().clone();
        let t = select::totals(&self.rows);
        let serial = self.scan_serial;
        let sid = move |k: &str| egui::Id::NULL.with((k, serial));

        // First results: how to read the levels (once).
        if !self.cfg.legend_seen {
            let msg = l.tr(
                "Метки: «Безопасно» — удалять можно, «Проверьте» — посмотрите сами, «Защищено» — не трогаем. Подробнее — кнопка «?» над списком.",
                "Labels: “Safe” — fine to delete, “Review” — take a look first, “Protected” — we never touch it. More: the “?” button above the list.",
            );
            if strip(
                ui,
                &p,
                Icon::Info,
                msg,
                p.acc,
                Some(l.tr("Понятно", "Got it")),
            ) {
                self.cfg.legend_seen = true;
            }
            ui.add_space(8.0);
        }

        // Hero: selected = what Clean will do.
        let k_in = theme::since(&ctx, self.phase_t0, theme::T_COUNT);
        let sel_shown = widgets::follow(&ctx, sid("sel"), t.sel_bytes as f32, 0.09) as u64;
        let found_shown = (t.found_bytes as f32 * k_in) as u64;
        let preset = select::detect(&self.rows);
        let mut set_preset: Option<Preset> = None;
        let mut toggle_level: Option<Trust> = None;
        widgets::card(ui, &p, |ui| {
            ui.set_width(ui.available_width());
            let right_w = if ui.available_width() > 560.0 {
                236.0
            } else {
                0.0
            };
            let left_w = ui.available_width() - right_w - if right_w > 0.0 { 16.0 } else { 0.0 };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.allocate_ui_with_layout(
                    vec2(left_w, 84.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(text(l.tr("Будет очищено", "Will be cleaned"), 12.0, p.t3));
                        ui.label(
                            mono(
                                fmt_size(ru, sel_shown),
                                34.0,
                                if t.sel_bytes > 0 { p.acc } else { p.t2 },
                            )
                            .family(theme::semi()),
                        );
                        let more = if t.listed_bytes > 0 {
                            format!(
                                " · {} {}",
                                fmt_size(ru, t.listed_bytes),
                                l.tr(
                                    "крупных файлов — выбираете сами",
                                    "in big files — you choose"
                                )
                            )
                        } else {
                            String::new()
                        };
                        ui.label(text(
                            format!(
                                "{} {} {}{more}",
                                l.tr("из", "of"),
                                fmt_size(ru, found_shown),
                                l.tr("найденного", "found")
                            ),
                            12.5,
                            p.t2,
                        ));
                    },
                );
                if right_w > 0.0 {
                    ui.allocate_ui_with_layout(
                        vec2(right_w, 84.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for tr in TRUSTS {
                                if let Some(c) = legend_row(ui, &p, l, tr, &t, right_w) {
                                    toggle_level = Some(c);
                                }
                            }
                        },
                    );
                }
            });
            ui.add_space(8.0);
            // Stacked bar: selected / safe left over / review left over.
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            let found = t.found_bytes.max(1) as f32;
            let seg = |b: u64| (bar.width() * (b as f32 / found)).max(0.0);
            let (s1, s2, s3) = (
                seg(t.sel_bytes),
                seg(t.safe_bytes.saturating_sub(t.safe_sel)),
                seg(t.review_bytes.saturating_sub(t.review_sel)),
            );
            let pt = ui.painter();
            pt.rect_filled(bar, CornerRadius::same(4), p.bg3);
            let mut x = bar.left();
            for (w, c) in [
                (s1, p.acc),
                (s2, alpha(p.hi, 0.35)),
                (s3, alpha(p.me, 0.35)),
            ] {
                if w > 0.5 {
                    let r =
                        Rect::from_min_size(pos2(x, bar.top()), vec2(w.min(bar.right() - x), 8.0));
                    pt.rect_filled(r, CornerRadius::same(4), c);
                    x += w;
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(text(l.tr("Выбрать:", "Select:"), 12.5, p.t3));
                let opts = [
                    l.tr("Безопасное", "Safe"),
                    l.tr("+ Проверьте", "+ Review"),
                    l.tr("Всё", "All"),
                    l.tr("Ничего", "None"),
                ];
                let cur = match preset {
                    Some(Preset::Safe) => 0,
                    Some(Preset::Plus) => 1,
                    Some(Preset::All) => 2,
                    Some(Preset::None) => 3,
                    None => usize::MAX,
                };
                if let Some(i) = widgets::segmented(ui, &p, &opts, cur) {
                    set_preset = Some([Preset::Safe, Preset::Plus, Preset::All, Preset::None][i]);
                }
                let hint = match preset {
                    Some(Preset::Safe) => l.tr(
                        "Только то, что Windows и программы создадут заново.",
                        "Only what Windows and apps recreate on their own.",
                    ),
                    Some(Preset::Plus) => l.tr(
                        "И то, что стоит посмотреть. Крупные файлы — вручную.",
                        "Plus what is worth a look. Big files stay manual.",
                    ),
                    Some(Preset::All) => l.tr(
                        "Всё, что можно выбрать, включая показанные крупные файлы.",
                        "Everything selectable, including the listed big files.",
                    ),
                    Some(Preset::None) => l.tr("Ничего не выбрано.", "Nothing selected."),
                    None => l.tr(
                        "Свой выбор — вы отметили вручную.",
                        "Custom selection — you ticked by hand.",
                    ),
                };
                ui.label(text(hint, 12.0, p.t3));
            });
        });
        ui.add_space(theme::GAP);
        if let Some(pr) = set_preset {
            select::apply(&mut self.rows, pr);
            if pr == Preset::All {
                for i in 0..self.rows.len() {
                    if select::is_listed(&self.rows[i]) && self.rows[i].want_all {
                        self.load_files(i, false);
                    }
                }
            }
        }
        if let Some(tr) = toggle_level {
            let all_on = self
                .rows
                .iter()
                .filter(|r| level_toggle_row(r, tr))
                .all(|r| r.on);
            for r in self.rows.iter_mut().filter(|r| level_toggle_row(r, tr)) {
                r.on = !all_on;
            }
        }

        // Filter chips + search + sort (never overlapping: the search drops to its own row).
        let chips: [(Option<Trust>, &str, Option<usize>); 4] = [
            (
                None,
                l.tr("Все", "All"),
                Some(self.rows.iter().filter(|r| r.stats.bytes > 0).count()),
            ),
            (
                Some(Trust::High),
                widgets::trust_name(l, Trust::High),
                Some(self.level_rows(Trust::High)),
            ),
            (
                Some(Trust::Medium),
                widgets::trust_name(l, Trust::Medium),
                Some(self.level_rows(Trust::Medium)),
            ),
            (
                Some(Trust::Low),
                widgets::trust_name(l, Trust::Low),
                Some(self.level_rows(Trust::Low)),
            ),
        ];
        let chips_w: f32 = chips
            .iter()
            .map(|(f, n, c)| widgets::chip_width(ui, n, *c, f.is_some()) + 6.0)
            .sum::<f32>()
            + 32.0;
        let sort_w = (ui.available_width() - chips_w - 44.0).clamp(84.0, 150.0);
        let field_w = 210.0;
        let search_w = if self.search_open { field_w } else { 32.0 };
        let fits = chips_w + 12.0 + sort_w + 6.0 + search_w <= ui.available_width();
        let ctrl_f = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
        if ctrl_f {
            self.search_open = true;
        }
        let mut field_below = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (f, name, c) in chips {
                let r = widgets::chip(
                    ui,
                    &p,
                    name,
                    c,
                    self.filter == f,
                    f.map(|t| p.trust_color(t)),
                );
                if r.clicked() {
                    self.filter = f;
                }
            }
            let hb = widgets::icon_button(
                ui,
                &p,
                Icon::Help,
                l.tr("Что означают уровни?", "What do the levels mean?"),
            );
            egui::Popup::menu(&hb)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(400.0);
                    ui.label(semi(
                        l.tr("Что значат уровни", "What the levels mean"),
                        13.0,
                        p.t1,
                    ));
                    ui.add_space(4.0);
                    legend_ui(ui, &p, l);
                });
            let rest = sort_w + 22.0 + if fits { search_w } else { 32.0 };
            ui.add_space((ui.available_width() - rest).max(0.0));
            if fits {
                self.search_ui(ui, field_w);
            } else {
                if self.search_open || !self.search.is_empty() {
                    field_below = true;
                }
                if widgets::icon_button(
                    ui,
                    &p,
                    Icon::Search,
                    l.tr("Поиск (Ctrl+F)", "Search (Ctrl+F)"),
                )
                .clicked()
                {
                    self.search_open = !self.search_open;
                }
            }
            self.sort_ui(ui, sort_w);
        });
        if field_below && !fits {
            ui.add_space(6.0);
            self.search_ui(ui, ui.available_width());
        }
        if self.sort != Sort::SizeDesc
            || ui
                .ctx()
                .data(|d| d.get_temp::<Sort>(egui::Id::NULL.with("sorted")))
                != Some(self.sort)
        {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::NULL.with("sorted"), self.sort));
            self.sort_rows();
        }
        ui.add_space(theme::GAP);

        // Strips: things the user should not miss.
        let needle = self.search.trim().to_lowercase();
        let hidden_sel = (0..self.rows.len())
            .filter(|&i| {
                let r = &self.rows[i];
                !self.row_visible(i, &needle)
                    && r.stats.bytes > 0
                    && if select::is_listed(r) {
                        select::file_selection(r).1 > 0
                    } else {
                        r.on
                    }
            })
            .count();
        if hidden_sel > 0 {
            let msg = format!(
                "{} {hidden_sel} {}",
                l.tr(
                    "Ещё выбрано, но скрыто фильтром:",
                    "Also selected but hidden by the filter:"
                ),
                l.tr("кат.", "cat.")
            );
            if strip(
                ui,
                &p,
                Icon::Info,
                &msg,
                p.acc,
                Some(l.tr("Показать всё", "Show all")),
            ) {
                self.filter = None;
                self.search.clear();
            }
            ui.add_space(8.0);
        }
        if self
            .rows
            .iter()
            .any(|r| r.on && matches!(r.cat.special, Special::RecycleBin(_)))
        {
            strip(
                ui,
                &p,
                Icon::Warning,
                l.tr(
                    "Корзина Windows очищается безвозвратно — вернуть из неё ничего нельзя.",
                    "The Windows Recycle Bin is emptied for good — nothing can be restored from it.",
                ),
                p.lo,
                None,
            );
            ui.add_space(8.0);
        } else if t.review_on {
            let (m, danger) = self.mode_note();
            strip(
                ui,
                &p,
                Icon::Info,
                &format!(
                    "{} {m}.",
                    l.tr(
                        "Выбраны файлы уровня «Проверьте».",
                        "Files marked “Review” are selected."
                    )
                ),
                if danger { p.lo } else { p.me },
                None,
            );
            ui.add_space(8.0);
        }

        self.list_ui(ui, now, &needle);
        ui.add_space(24.0);
        (t, sel_shown)
            })
            .inner;
        ui.add_space(8.0);
        self.bottom_bar(ui, now, &t, sel_shown);
        self.anchors.insert("results_hero", ui.min_rect());
    }

    fn search_ui(&mut self, ui: &mut Ui, w: f32) {
        let (p, l) = (self.p, self.l());
        if !self.search_open && self.search.is_empty() {
            if widgets::icon_button(
                ui,
                &p,
                Icon::Search,
                l.tr("Поиск (Ctrl+F)", "Search (Ctrl+F)"),
            )
            .clicked()
            {
                self.search_open = true;
            }
            return;
        }
        let mut q = std::mem::take(&mut self.search);
        let r = widgets::field(
            ui,
            &p,
            &mut q,
            l.tr("Поиск по списку", "Search the list"),
            w,
        );
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && r.has_focus() {
            q.clear();
            self.search_open = false;
        }
        self.search = q;
    }

    fn sort_ui(&mut self, ui: &mut Ui, w: f32) {
        let l = self.l();
        let cur = self.sort;
        let name = |s: Sort| match s {
            Sort::SizeDesc => l.tr("Размер ↓", "Size ↓"),
            Sort::SizeAsc => l.tr("Размер ↑", "Size ↑"),
            Sort::Name => l.tr("Название", "Name"),
            Sort::Trust => l.tr("Безопасность", "Safety"),
        };
        egui::ComboBox::from_id_salt("sort")
            .width(w)
            .selected_text(name(cur))
            .show_ui(ui, |ui| {
                for s in [Sort::SizeDesc, Sort::SizeAsc, Sort::Name, Sort::Trust] {
                    if ui.selectable_label(cur == s, name(s)).clicked() {
                        self.sort = s;
                    }
                }
            });
    }

    fn list_ui(&mut self, ui: &mut Ui, now: f64, needle: &str) {
        let (p, l) = (self.p, self.l());
        let total: u64 = self.rows.iter().map(|r| r.stats.bytes).sum();
        let mut shown = 0usize;
        let mut cascade = 0usize;
        for g in GROUPS {
            let idxs: Vec<usize> = (0..self.rows.len())
                .filter(|&i| self.rows[i].cat.group == g && self.row_visible(i, needle))
                .collect();
            if idxs.is_empty() {
                continue;
            }
            let sum: u64 = idxs.iter().map(|&i| self.rows[i].stats.bytes).sum();
            ui.add_space(if shown == 0 { 0.0 } else { 8.0 });
            // Group header 34 px with a tri-state checkbox for its plain categories.
            let tickable: Vec<usize> = idxs
                .iter()
                .copied()
                .filter(|&i| {
                    !select::is_listed(&self.rows[i]) && self.rows[i].cat.trust != Trust::Low
                })
                .collect();
            let on_n = tickable.iter().filter(|&&i| self.rows[i].on).count();
            let state = if tickable.is_empty() {
                None
            } else if on_n == tickable.len() {
                Some(Check::On)
            } else if on_n > 0 {
                Some(Check::Mixed)
            } else {
                Some(Check::Off)
            };
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), theme::GROUP_H), Sense::hover());
            if let Some(st) = state {
                let mut toggled = false;
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        rect.min + vec2(8.0, 1.0),
                        vec2(32.0, 32.0),
                    )),
                    |ui| toggled = widgets::checkbox(ui, &p, st, false),
                );
                if toggled {
                    let want = st != Check::On;
                    for &i in &tickable {
                        self.rows[i].on = want;
                        self.persist_row(i);
                    }
                }
            }
            let pt = ui.painter();
            let name = group_name(l, g);
            let gal = pt.layout_no_wrap(name.to_owned(), FontId::new(12.5, theme::semi()), p.t2);
            let gw = gal.size().x;
            pt.galley(
                pos2(rect.left() + 48.0, rect.center().y - gal.size().y / 2.0),
                gal,
                p.t2,
            );
            pt.text(
                pos2(rect.left() + 48.0 + gw + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                format!("· {}", idxs.len()),
                FontId::proportional(11.5),
                p.t3,
            );
            pt.text(
                rect.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                fmt_size(l == Lang::Ru, sum),
                FontId::monospace(12.0),
                p.t2,
            );
            for i in idxs {
                // Rows appear top to bottom: 320 ms each, 40 ms apart (first 12), 8 px slide.
                let delay = cascade.min(12) as f64 * 0.04;
                let k = theme::since(ui.ctx(), self.phase_t0 + delay + 0.1, 0.32);
                cascade += 1;
                shown += 1;
                ui.set_opacity(k);
                ui.add_space(8.0 * (1.0 - k));
                self.row_ui(ui, i, total, now);
            }
            ui.set_opacity(1.0);
        }
        if shown == 0 {
            let all_zero = self.rows.iter().all(|r| r.stats.bytes == 0);
            let (t, s) = if all_zero {
                (
                    l.tr("Чисто — удалять нечего", "All clean — nothing to delete"),
                    l.tr(
                        "Ничего лишнего не найдено.",
                        "Nothing unnecessary was found.",
                    ),
                )
            } else {
                (
                    l.tr("Ничего не найдено", "Nothing found"),
                    l.tr(
                        "Попробуйте другой фильтр или поиск.",
                        "Try another filter or search.",
                    ),
                )
            };
            self.empty_state(ui, t, s);
            if !all_zero
                && button(
                    ui,
                    &p,
                    l.tr("Сбросить фильтр и поиск", "Reset filter and search"),
                    Kind::Secondary,
                    Btn::default(),
                )
                .clicked()
            {
                self.filter = None;
                self.search.clear();
            }
        }
    }

    fn persist_row(&mut self, i: usize) {
        // Only Safe categories are remembered (they also steer the automatic cleaning).
        let r = &self.rows[i];
        if r.cat.trust == Trust::High {
            self.cfg.categories.insert(r.cat.id.clone(), r.on);
        }
    }

    fn row_state(&self, i: usize) -> Check {
        let r = &self.rows[i];
        if r.cat.trust == Trust::Low {
            Check::Locked
        } else if select::is_listed(r) {
            let (_, n) = select::file_selection(r);
            match &r.files {
                _ if r.want_all => Check::On,
                Some(f) if n > 0 && f.iter().all(|x| x.on || x.trust == Trust::Low) => Check::On,
                Some(_) if n > 0 => Check::Mixed,
                _ => Check::Off,
            }
        } else if r.on {
            Check::On
        } else {
            Check::Off
        }
    }

    fn row_desc(&self, i: usize) -> (String, Color32) {
        let (p, l) = (self.p, self.l());
        let r = &self.rows[i];
        if select::is_listed(r) {
            return (
                l.tr(
                    "Крупные файлы: откройте список и отметьте нужные",
                    "Big files: open the list and tick what you want",
                )
                .to_owned(),
                p.t3,
            );
        }
        if matches!(r.cat.special, Special::RecycleBin(_)) {
            return (
                l.tr(
                    "Очищается безвозвратно — вернуть нельзя",
                    "Emptied for good — cannot be undone",
                )
                .to_owned(),
                p.lo,
            );
        }
        (self.row_text(&r.cat), p.t3)
    }

    fn row_ui(&mut self, ui: &mut Ui, i: usize, total: u64, now: f64) {
        let (p, l) = (self.p, self.l());
        let (title, (desc, desc_col)) = (self.cat_title(&self.rows[i].cat), self.row_desc(i));
        let (icon, trust, bytes, open, loading) = {
            let r = &self.rows[i];
            (
                cat_icon(&r.cat),
                r.cat.trust,
                r.stats.bytes,
                r.open,
                r.loading,
            )
        };
        let review = select::is_listed(&self.rows[i]);
        let state = self.row_state(i);
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), theme::ROW_H), Sense::click());
        let h = anim(ui.ctx(), resp.id.with("h"), resp.hovered(), theme::T_HOVER);
        let w = rect.width();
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
        let right = rect.right() - 12.0;
        // chevron
        let rot = anim(ui.ctx(), resp.id.with("o"), open, theme::T_EXPAND);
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
        let icon_only = w < 580.0;
        let badge_w = widgets::badge_width(ui, l, trust, icon_only);
        let size_right = right - 24.0 - badge_w - 10.0;
        let pt = ui.painter();
        pt.text(
            pos2(size_right, rect.center().y),
            Align2::RIGHT_CENTER,
            fmt_size(l == Lang::Ru, bytes),
            FontId::monospace(12.5),
            p.t1,
        );
        let mut text_right = size_right - 78.0;
        if w >= 700.0 {
            let share = bytes as f32 / total.max(1) as f32;
            let bar = Rect::from_min_size(
                pos2(size_right - 78.0 - 56.0, rect.center().y - 2.0),
                vec2(56.0, 4.0),
            );
            pt.rect_filled(bar, CornerRadius::same(2), p.bg3);
            pt.rect_filled(
                Rect::from_min_size(bar.min, vec2((bar.width() * share).max(2.0), 4.0)),
                CornerRadius::same(2),
                alpha(p.trust_color(trust), 0.8),
            );
            text_right = bar.left() - 14.0;
        }
        let tx = rect.left() + 76.0;
        let max_w = (text_right - tx).max(60.0);
        let tf = FontId::new(13.5, theme::semi());
        let df = FontId::new(12.0, egui::FontFamily::Proportional);
        let title = widgets::ellipsize(ui, &title, &tf, max_w);
        let desc = widgets::ellipsize(ui, &desc, &df, max_w);
        let pt = ui.painter();
        pt.text(
            pos2(tx, rect.center().y - 8.5),
            Align2::LEFT_CENTER,
            title,
            tf,
            p.t1,
        );
        pt.text(
            pos2(tx, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            desc,
            df,
            desc_col,
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(right - 24.0 - badge_w, rect.center().y - 10.0),
                vec2(badge_w, 20.0),
            )),
            |ui| {
                widgets::badge_ex(ui, &p, l, trust, icon_only);
            },
        );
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
                if state == Check::On {
                    select::set_files(&mut self.rows[i], false, false);
                } else {
                    // Ticks now if the list is here, otherwise the moment it arrives.
                    self.rows[i].want_all = true;
                    if self.rows[i].files.is_some() {
                        select::set_files(&mut self.rows[i], true, false);
                    } else {
                        self.load_files(i, false);
                    }
                    self.rows[i].open = true;
                }
            } else {
                self.rows[i].on = !self.rows[i].on;
                self.persist_row(i);
            }
        }
        if clicked {
            let r = &mut self.rows[i];
            r.open = !r.open;
            if r.open {
                self.load_details(i);
            }
        }
        let k = anim(ui.ctx(), resp.id.with("exp"), open, theme::T_EXPAND);
        if k > 0.01 {
            ui.set_opacity(k * ui.opacity());
            self.details_ui(ui, i, now);
            ui.set_opacity(1.0);
        }
        if loading {
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }

    fn row_text(&self, c: &crate::rules::Category) -> String {
        let l = self.l();
        if c.id.starts_with("rule:") {
            return c
                .targets
                .first()
                .map(|t| t.root.display().to_string())
                .unwrap_or_default();
        }
        let d = crate::i18n::cat_desc(l, &c.id);
        if d.is_empty() {
            c.targets
                .first()
                .map(|t| t.root.display().to_string())
                .unwrap_or_default()
        } else {
            d.to_owned()
        }
    }

    pub fn load_details(&mut self, i: usize) {
        if select::is_listed(&self.rows[i]) {
            self.load_files(i, false);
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
            let v: Vec<(std::path::PathBuf, scanner::Stats)> = cat
                .targets
                .iter()
                .map(|t| (t.root.clone(), scanner::scan_target(t, &opts, &sh)))
                .filter(|(_, s)| s.bytes > 0)
                .collect();
            let _ = tx.send(Msg::Places(cat.id, v));
        });
    }

    /// Lists the biggest files of a review-only row (`more` = extend the list).
    pub fn load_files(&mut self, i: usize, more: bool) {
        if self.rows[i].loading || (self.rows[i].files.is_some() && !more) {
            return;
        }
        if more {
            self.rows[i].file_limit += 60;
        }
        self.rows[i].loading = true;
        let cat = self.rows[i].cat.clone();
        let limit = self.rows[i].file_limit;
        let tx = self.msg_tx.clone();
        let opts = Options::from_hours(self.cfg.min_age_hours);
        let learned = self.learned.clone();
        let db = self.cfg.intel_enabled.then(|| self.db.clone());
        std::thread::spawn(move || {
            let sh = scanner::Shared::default();
            let list = scanner::list_files(&cat, &opts, &sh, limit);
            let v = list
                .into_iter()
                .map(|f| {
                    let verdict = intel::classify(&f.path, f.size, Some(&learned), db.as_deref());
                    FileRow {
                        trust: verdict.trust,
                        reason: Some(verdict.reason),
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
        let ru = l == Lang::Ru;
        let review = select::is_listed(&self.rows[i]);
        ui.add_space(4.0);
        // Child rows sit under a thin rail aligned with the parent's checkbox.
        let rail_x = ui.cursor().left() + 24.0;
        let top = ui.cursor().top();
        ui.indent(("det", i), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(0.0);
            if review {
                let id = self.rows[i].cat.id.clone();
                if self.rows[i].files.is_none() {
                    for _ in 0..3 {
                        let w = ui.available_width() - 16.0;
                        widgets::skeleton(ui, &p, w, 22.0);
                        ui.add_space(6.0);
                    }
                    return;
                }
                let (bytes_all, files_all) = (self.rows[i].stats.bytes, self.rows[i].stats.files);
                let limit_loading = self.rows[i].loading;
                let (shown, shown_bytes, hidden, any_safe) = {
                    let fs = self.rows[i].files.as_ref().map_or(&[][..], |v| &v[..]);
                    (
                        fs.iter().filter(|f| f.trust != Trust::Low).count(),
                        fs.iter().filter(|f| f.trust != Trust::Low).map(|f| f.info.size).sum::<u64>(),
                        fs.iter().filter(|f| f.trust == Trust::Low).count(),
                        fs.iter().any(|f| f.trust == Trust::High),
                    )
                };
                let more_exists = (self.rows[i].file_limit as u64) < files_all;
                ui.label(text(
                    format!(
                        "{} {shown} {} {} ({}) {} {}. {}",
                        l.tr("Показаны", "Showing"),
                        l.tr("самых больших файлов", "biggest files"),
                        l.tr("— всего", "— of"),
                        fmt_size(ru, shown_bytes),
                        group_digits(files_all),
                        format_args!("({})", fmt_size(ru, bytes_all)),
                        l.tr(
                            "Остальные сами не выбираются.",
                            "The rest are never selected for you."
                        )
                    ),
                    12.0,
                    p.t3,
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let c = Btn { compact: true, ..Btn::default() };
                    if button(ui, &p, l.tr("Отметить все показанные", "Tick all shown"), Kind::Secondary, c).clicked() {
                        select::set_files(&mut self.rows[i], true, false);
                    }
                    if any_safe
                        && button(ui, &p, l.tr("Только безопасные", "Only the safe ones"), Kind::Secondary, c).clicked()
                    {
                        select::set_files(&mut self.rows[i], true, true);
                    }
                    if button(ui, &p, l.tr("Снять", "Clear"), Kind::Ghost, c).clicked() {
                        select::set_files(&mut self.rows[i], false, false);
                    }
                });
                ui.add_space(6.0);
                let mut open_card = None;
                if let Some(files) = self.rows[i].files.as_mut() {
                    for f in files.iter_mut().filter(|f| f.trust != Trust::Low) {
                        file_row(ui, &p, l, f, &mut open_card);
                    }
                }
                if hidden > 0 {
                    let r = ui.label(text(
                        format!(
                            "{hidden} {}",
                            l.tr("защищённых файлов скрыто — их нельзя выбрать", "protected files hidden — they cannot be selected")
                        ),
                        12.0,
                        p.t3,
                    ));
                    r.on_hover_text(l.tr(
                        "Системные и важные файлы (программы, документы, настройки) мы никогда не предлагаем удалять.",
                        "System and important files (programs, documents, settings) are never offered for deletion.",
                    ));
                }
                if more_exists {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if button(
                            ui,
                            &p,
                            l.tr("Показать ещё 60", "Show 60 more"),
                            Kind::Secondary,
                            Btn { compact: true, loading: limit_loading, ..Btn::default() },
                        )
                        .clicked()
                        {
                            self.load_files(i, true);
                        }
                    });
                }
                if let Some(file) = open_card {
                    self.suspect = Some(super::Suspect { row: id, file });
                }
                ui.add_space(8.0);
            } else {
                match &self.rows[i].places {
                    None => {
                        for _ in 0..2 {
                            let w = ui.available_width() - 16.0;
                            widgets::skeleton(ui, &p, w, 22.0);
                            ui.add_space(6.0);
                        }
                    }
                    Some(v) => {
                        for (root, s) in v {
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::FILE_ROW_H), Sense::hover());
                            let f = FontId::monospace(12.0);
                            let shown = widgets::ellipsize_middle(ui, &short_path(root), &f, rect.width() - 110.0);
                            ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, shown, f, p.t2);
                            ui.painter().text(
                                rect.right_center() - vec2(8.0, 0.0),
                                Align2::RIGHT_CENTER,
                                fmt_size(ru, s.bytes),
                                FontId::monospace(12.0),
                                p.t1,
                            );
                        }
                        ui.add_space(8.0);
                    }
                }
            }
        });
        let bottom = ui.cursor().top();
        ui.painter().line_segment(
            [pos2(rail_x, top), pos2(rail_x, bottom - 8.0)],
            Stroke::new(1.0, p.line2),
        );
    }

    fn bottom_bar(&mut self, ui: &mut Ui, now: f64, t: &select::Totals, sel_shown: u64) {
        let (p, l) = (self.p, self.l());
        let ru = l == Lang::Ru;
        let mut go = false;
        let mut safe = false;
        let (mode, danger) = self.mode_note();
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
                        if t.sel_bytes == 0 {
                            ui.label(semi(
                                l.tr("Ничего не выбрано", "Nothing selected"),
                                13.0,
                                p.t1,
                            ));
                            ui.horizontal(|ui| {
                                let safe_b = t.safe_bytes;
                                if safe_b > 0
                                    && button(
                                        ui,
                                        &p,
                                        &format!(
                                            "{} {}",
                                            l.tr("Выбрать безопасное", "Select the safe ones"),
                                            fmt_size(ru, safe_b)
                                        ),
                                        Kind::Ghost,
                                        Btn {
                                            compact: true,
                                            ..Btn::default()
                                        },
                                    )
                                    .clicked()
                                {
                                    safe = true;
                                }
                            });
                        } else {
                            ui.label(semi(
                                format!(
                                    "{} · {} {} · {} {}",
                                    fmt_size(ru, sel_shown),
                                    t.sel_cats,
                                    l.tr("катег.", "cat."),
                                    group_digits(t.sel_files),
                                    l.tr("файлов", "files")
                                ),
                                13.0,
                                p.t1,
                            ));
                            ui.label(text(mode, 12.0, if danger { p.lo } else { p.t3 }));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label =
                            format!("{} {}", l.tr("Очистить", "Clean"), fmt_size(ru, sel_shown));
                        let r = button(
                            ui,
                            &p,
                            &label,
                            Kind::Primary,
                            Btn {
                                big: true,
                                icon: Some(Icon::Trash),
                                disabled: t.sel_bytes == 0,
                                ..Btn::default()
                            },
                        );
                        self.anchors.insert("clean_btn", r.rect);
                        if r.clicked() {
                            go = true;
                        }
                    });
                });
            });
        if safe {
            select::apply(&mut self.rows, Preset::Safe);
        }
        if go {
            self.start_clean(now);
        }
    }
}

/// Rows a click on a level in the hero legend toggles (plain categories only).
fn level_toggle_row(r: &super::Row, t: Trust) -> bool {
    r.cat.trust == t && r.cat.special == Special::None && r.stats.bytes > 0 && t != Trust::Low
}

fn legend_row(
    ui: &mut Ui,
    p: &Pal,
    l: Lang,
    t: Trust,
    tot: &select::Totals,
    w: f32,
) -> Option<Trust> {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, 26.0),
        if t == Trust::Low {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    let h = anim(
        ui.ctx(),
        resp.id.with("h"),
        resp.hovered() && t != Trust::Low,
        theme::T_HOVER,
    );
    let pt = ui.painter();
    pt.rect_filled(rect, CornerRadius::same(6), alpha(p.bg3, h));
    widgets::trust_glyph(pt, p, pos2(rect.left() + 13.0, rect.center().y), 12.0, t);
    let name_w = pt
        .text(
            pos2(rect.left() + 28.0, rect.center().y),
            Align2::LEFT_CENTER,
            widgets::trust_name(l, t),
            FontId::new(12.5, theme::semi()),
            p.trust_color(t),
        )
        .width();
    let (bytes, sel) = match t {
        Trust::High => (tot.safe_bytes, tot.safe_sel),
        Trust::Medium => (tot.review_bytes, tot.review_sel),
        Trust::Low => (tot.protected_bytes, 0),
    };
    pt.text(
        pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        fmt_size(l == Lang::Ru, bytes),
        FontId::monospace(12.0),
        p.t1,
    );
    let status = match t {
        Trust::Low => l.tr("нельзя выбрать", "can't be selected"),
        _ if bytes == 0 => "",
        _ if sel == 0 => l.tr("не выбрано", "unticked"),
        _ if sel >= bytes => l.tr("выбрано всё", "all selected"),
        _ => l.tr("выбрано часть", "partly selected"),
    };
    pt.text(
        pos2(rect.left() + 28.0 + name_w + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        status,
        FontId::proportional(11.5),
        p.t3,
    );
    let resp = if t == Trust::Low {
        resp
    } else {
        widgets::pointer(&resp);
        resp
    };
    let clicked = resp.clicked();
    resp.on_hover_ui(|ui| {
        ui.set_max_width(260.0);
        ui.label(text(widgets::trust_meaning(l, t), 12.0, p.t2));
        ui.label(text(widgets::trust_level_word(l, t), 11.5, p.t3));
    });
    (clicked && t != Trust::Low).then_some(t)
}

/// The three levels explained in plain words (first-results card and the "?" popup).
pub fn legend_ui(ui: &mut Ui, p: &Pal, l: Lang) {
    for t in TRUSTS {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 24.0), Sense::hover());
            widgets::trust_glyph(ui.painter(), p, r.center(), 13.0, t);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(semi(widgets::trust_name(l, t), 12.5, p.trust_color(t)));
                    ui.label(text(
                        format!("· {}", widgets::trust_default(l, t)),
                        12.0,
                        p.t3,
                    ));
                });
                ui.label(text(widgets::trust_meaning(l, t), 12.0, p.t2));
            });
        });
        ui.add_space(4.0);
    }
    ui.label(text(
        l.tr(
            "Автоматическая очистка трогает только «Безопасно».",
            "Automatic cleaning only touches “Safe”.",
        ),
        11.5,
        p.t3,
    ));
}

/// One-line notice with an optional action; returns `true` when the action was clicked.
fn strip(ui: &mut Ui, p: &Pal, icon: Icon, msg: &str, col: Color32, action: Option<&str>) -> bool {
    let mut clicked = false;
    egui::Frame::new()
        .fill(alpha(col, 0.09))
        .stroke(Stroke::new(1.0, alpha(col, 0.35)))
        .corner_radius(CornerRadius::same(theme::R_BTN))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                icons::draw(
                    ui.painter(),
                    icon,
                    ui.cursor().min + vec2(9.0, 11.0),
                    16.0,
                    col,
                );
                ui.add_space(24.0);
                let reserve = if action.is_some() { 120.0 } else { 0.0 };
                let w = (ui.available_width() - reserve).max(80.0);
                ui.allocate_ui_with_layout(
                    vec2(w, 0.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(egui::Label::new(text(msg, 12.5, p.t1)).wrap());
                    },
                );
                if let Some(a) = action {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        clicked = button(
                            ui,
                            p,
                            a,
                            Kind::Ghost,
                            Btn {
                                compact: true,
                                ..Btn::default()
                            },
                        )
                        .clicked();
                    });
                }
            });
        });
    clicked
}

fn file_row(
    ui: &mut Ui,
    p: &Pal,
    l: Lang,
    f: &mut FileRow,
    open_card: &mut Option<crate::scanner::FileInfo>,
) {
    let (rect, r) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::FILE_ROW_H),
        Sense::click(),
    );
    let h = anim(ui.ctx(), r.id, r.hovered(), theme::T_HOVER);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), alpha(p.bg3, h));
    let cb = Rect::from_min_size(rect.min, vec2(32.0, 32.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(cb), |ui| {
        if widgets::checkbox(ui, p, if f.on { Check::On } else { Check::Off }, false) {
            f.on = !f.on;
        }
    });
    let narrow = rect.width() < 520.0;
    let bw = widgets::badge_width(ui, l, f.trust, narrow);
    let size_x = rect.right() - 12.0 - bw - 8.0;
    let font = FontId::monospace(12.0);
    let name = widgets::ellipsize_middle(
        ui,
        &short_path(&f.info.path),
        &font,
        (size_x - 70.0 - rect.left() - 40.0).max(60.0),
    );
    ui.painter().text(
        rect.left_center() + vec2(36.0, 0.0),
        Align2::LEFT_CENTER,
        name,
        font,
        p.t2,
    );
    ui.painter().text(
        pos2(size_x, rect.center().y),
        Align2::RIGHT_CENTER,
        fmt_size(l == Lang::Ru, f.info.size),
        FontId::monospace(12.0),
        p.t1,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(rect.right() - 12.0 - bw, rect.center().y - 10.0),
            vec2(bw, 20.0),
        )),
        |ui| {
            widgets::badge_ex(ui, p, l, f.trust, narrow);
        },
    );
    widgets::pointer(&r);
    let why = reason_text(l, f.reason, f.trust);
    let r = r.on_hover_text(why);
    if r.clicked() {
        *open_card = Some(f.info.clone());
    }
}

fn reason_text(l: Lang, r: Option<Reason>, t: Trust) -> String {
    let why = match r {
        Some(Reason::KnownJunk) => l.tr(
            "Известный тип временного файла.",
            "A known temporary file type.",
        ),
        Some(Reason::ConsensusSafe) => l.tr(
            "Базы известных файлов считают его безопасным.",
            "Known-file lists consider it safe.",
        ),
        Some(Reason::DbSafe) => l.tr(
            "Одна из баз советует удалить — решаете вы.",
            "One list suggests deleting it — you decide.",
        ),
        Some(Reason::LearnedSafe) => l.tr(
            "Вы уже удаляли похожие файлы.",
            "You deleted similar files before.",
        ),
        Some(Reason::LearnedRestored) => l.tr(
            "Вы возвращали такие файлы раньше — осторожнее.",
            "You restored such files before — be careful.",
        ),
        Some(Reason::DbUnsafe) => l.tr("База говорит: не удалять.", "A list says: do not delete."),
        Some(Reason::ProtectedLocation | Reason::ProtectedType) => l.tr(
            "Важный файл — не предлагается к удалению.",
            "An important file — never offered for deletion.",
        ),
        Some(Reason::Unknown) | None => l.tr(
            "Неизвестный файл — решаете вы.",
            "An unknown file — you decide.",
        ),
    };
    format!(
        "{} — {}\n{why}\n{}",
        widgets::trust_name(l, t),
        widgets::trust_meaning(l, t),
        l.tr("Нажмите, чтобы узнать подробнее.", "Click for details.")
    )
}

/// Compact 3-up trust illustration for the welcome screen.
pub fn levels_illustration(ui: &mut Ui, p: &Pal, l: Lang, t0: f64) {
    let w = ui.available_width().min(480.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 112.0), Sense::hover());
    let colw = w / 3.0;
    for (i, t) in TRUSTS.into_iter().enumerate() {
        let k = theme::since(ui.ctx(), t0 + 0.12 * i as f64 + 0.1, 0.4);
        let c = Rect::from_min_size(
            pos2(
                rect.left() + colw * i as f32 + 6.0,
                rect.top() + 8.0 * (1.0 - k),
            ),
            vec2(colw - 12.0, 104.0),
        );
        let pt = ui.painter();
        let col = p.trust_color(t);
        pt.rect(
            c,
            CornerRadius::same(theme::R_CARD),
            alpha(col, 0.07 * k),
            Stroke::new(1.0, alpha(col, 0.4 * k)),
            StrokeKind::Inside,
        );
        widgets::trust_glyph(pt, p, pos2(c.center().x, c.top() + 24.0), 20.0, t);
        pt.text(
            pos2(c.center().x, c.top() + 50.0),
            Align2::CENTER_CENTER,
            widgets::trust_name(l, t),
            FontId::new(13.0, theme::semi()),
            alpha(col, k),
        );
        // A mini checkbox: ticked, empty or locked.
        let b = Rect::from_center_size(pos2(c.center().x, c.top() + 74.0), vec2(14.0, 14.0));
        match t {
            Trust::High => {
                pt.rect_filled(b, CornerRadius::same(4), alpha(p.acc, k));
                pt.line_segment(
                    [b.center() + vec2(-3.5, 0.0), b.center() + vec2(-1.0, 2.8)],
                    Stroke::new(1.8, alpha(p.acc_t, k)),
                );
                pt.line_segment(
                    [b.center() + vec2(-1.0, 2.8), b.center() + vec2(3.8, -2.6)],
                    Stroke::new(1.8, alpha(p.acc_t, k)),
                );
            }
            Trust::Medium => {
                pt.rect_stroke(
                    b,
                    CornerRadius::same(4),
                    Stroke::new(1.5, alpha(p.line2, k)),
                    StrokeKind::Inside,
                );
            }
            Trust::Low => {
                icons::draw(pt, Icon::Lock, b.center(), 14.0, alpha(p.t3, k));
            }
        }
        pt.text(
            pos2(c.center().x, c.top() + 94.0),
            Align2::CENTER_CENTER,
            widgets::trust_default(l, t),
            FontId::proportional(11.5),
            alpha(p.t3, k),
        );
    }
}
