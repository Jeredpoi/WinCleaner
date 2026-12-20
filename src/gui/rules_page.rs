//! "Folder rules": keep files in a folder for N hours/days, then delete them.

use super::auto_page::pages_widgets as pw;
use super::icons::Icon;
use super::theme::{self, alpha};
use super::widgets::{self, Btn, Kind, button, mono, semi, text};
use super::{App, Msg, RulePreview};
use crate::config::{Config, RetentionRule, Unit};
use crate::retention::{self, RuleError};
use crate::rules;
use crate::scanner::{self, Options};
use crate::util::fmt_size;
use eframe::egui::{
    self, Align, CornerRadius, Layout, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::HashMap;
use std::time::Instant;

pub struct Edit {
    pub rule: RetentionRule,
    pub is_new: bool,
    pub folder_text: String,
    pub mask_text: String,
}

#[derive(Default)]
pub struct RulesUi {
    pub edit: Option<Edit>,
    pub previews: HashMap<String, RulePreview>,
    pub err: Option<&'static str>,
    pub asked: HashMap<String, Instant>,
    pub dirty_at: Option<Instant>,
    /// A native folder dialog is open; its answer arrives here.
    pub pick: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
    /// The advanced "paste a path" field is shown.
    pub typed: bool,
}

impl RulesUi {
    pub fn set_preview(&mut self, id: &str, pv: RulePreview) {
        self.previews.insert(id.to_owned(), pv);
    }
}

fn error_text(l: crate::config::Lang, e: &RuleError) -> &'static str {
    match e {
        RuleError::TooShort => l.tr(
            "Срок — не меньше 1 часа.",
            "The period must be at least 1 hour.",
        ),
        RuleError::Protected => l.tr(
            "Эта папка системная или личная — правило для неё запрещено.",
            "This is a system or personal folder — a rule for it is not allowed.",
        ),
        RuleError::SyncFolder => l.tr(
            "Папка облачной синхронизации: удаление затронуло бы и копию в облаке.",
            "A cloud-sync folder: deleting would also delete the cloud copy.",
        ),
        RuleError::Link => l.tr(
            "Папка — это ссылка (junction/symlink). Укажите саму папку.",
            "The folder is a link (junction/symlink). Use the real folder.",
        ),
        RuleError::NotAFolder => l.tr("Такой папки нет.", "No such folder."),
        RuleError::NotConfirmed => l.tr(
            "Поставьте галочку: правило будет удалять файлы без вопросов.",
            "Tick the box: the rule will delete files without asking.",
        ),
        RuleError::PersonalTooBroad => l.tr(
            "Это личная папка (Документы, Рабочий стол, Загрузки…). Для автоудаления задайте типы файлов или срок от 1 дня.",
            "This is a personal folder (Documents, Desktop, Downloads…). For automatic deletion set file types or an age of 1 day or more.",
        ),
    }
}

/// `(name, parent)` of a folder for display: the name is what the user recognises.
fn folder_parts(p: &std::path::Path) -> (String, String) {
    match p.file_name() {
        Some(n) => (
            n.to_string_lossy().into_owned(),
            p.parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
        ),
        None => (p.display().to_string(), String::new()),
    }
}

impl App {
    /// Folder chooser of the rule editor: a native dialog, the chosen folder shown by name
    /// with its parent dimmed, and a tucked-away "paste a path" field for power users.
    fn folder_picker(&mut self, ui: &mut Ui, e: &mut Edit) {
        let (p, l) = (self.p, self.l());
        // Answer of a dialog that was open.
        if let Some(rx) = &self.rules_ui.pick {
            match rx.try_recv() {
                Ok(res) => {
                    self.rules_ui.pick = None;
                    if let Some(path) = res {
                        e.folder_text = path.display().to_string();
                        e.rule.folder = path;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(120));
                }
                Err(_) => self.rules_ui.pick = None,
            }
        }
        let busy = self.rules_ui.pick.is_some();
        let browse;
        if e.rule.folder.as_os_str().is_empty() {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
            let pt = ui.painter();
            pt.rect(
                rect,
                CornerRadius::same(theme::R_CARD),
                alpha(p.acc, 0.05),
                Stroke::new(1.0, p.line2),
                StrokeKind::Inside,
            );
            super::icons::draw(
                pt,
                Icon::Folder,
                pos2(rect.left() + 34.0, rect.center().y),
                24.0,
                p.t3,
            );
            pw::paint_trunc(
                pt,
                pos2(rect.left() + 64.0, rect.center().y - 10.0),
                l.tr("Папка не выбрана", "No folder chosen"),
                egui::FontId::new(13.5, theme::semi()),
                p.t1,
                rect.width() - 240.0,
            );
            pw::paint_trunc(
                pt,
                pos2(rect.left() + 64.0, rect.center().y + 10.0),
                l.tr(
                    "Откроется окно выбора — ничего вводить не нужно.",
                    "A chooser opens — no typing needed.",
                ),
                egui::FontId::new(12.0, egui::FontFamily::Proportional),
                p.t3,
                rect.width() - 240.0,
            );
            let mut cu = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_center_size(
                        rect.right_center() - vec2(80.0, 0.0),
                        vec2(150.0, 36.0),
                    ))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            browse = button(
                &mut cu,
                &p,
                if busy {
                    l.tr("Выбор…", "Choosing…")
                } else {
                    l.tr("Обзор…", "Browse…")
                },
                Kind::Primary,
                Btn {
                    icon: Some(Icon::Folder),
                    disabled: busy,
                    ..Btn::default()
                },
            )
            .clicked();
        } else {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
            let (name, parent) = folder_parts(&e.rule.folder);
            let pt = ui.painter();
            pt.rect(
                rect,
                CornerRadius::same(theme::R_CARD),
                p.bg3,
                Stroke::new(1.0, p.line2),
                StrokeKind::Inside,
            );
            let tile =
                Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), vec2(36.0, 36.0));
            pt.rect_filled(tile, CornerRadius::same(theme::R_BTN), alpha(p.acc, 0.14));
            super::icons::draw(pt, Icon::Folder, tile.center(), 18.0, p.acc);
            let tw = rect.width() - 64.0 - 200.0;
            pw::paint_trunc(
                pt,
                pos2(rect.left() + 64.0, rect.center().y - 10.0),
                &name,
                egui::FontId::new(14.0, theme::semi()),
                p.t1,
                tw,
            );
            pw::paint_trunc(
                pt,
                pos2(rect.left() + 64.0, rect.center().y + 10.0),
                &parent,
                egui::FontId::new(12.0, egui::FontFamily::Proportional),
                p.t3,
                tw,
            );
            let mut cu = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_center_size(
                        rect.right_center() - vec2(96.0, 0.0),
                        vec2(176.0, 32.0),
                    ))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            if widgets::icon_button(
                &mut cu,
                &p,
                Icon::Close,
                l.tr("Убрать папку", "Remove folder"),
            )
            .clicked()
            {
                e.rule.folder = std::path::PathBuf::new();
                e.folder_text.clear();
            }
            browse = button(
                &mut cu,
                &p,
                l.tr("Изменить…", "Change…"),
                Kind::Secondary,
                Btn {
                    compact: true,
                    disabled: busy,
                    ..Btn::default()
                },
            )
            .clicked();
        }
        if browse {
            let start = e.rule.folder.clone();
            let title = l
                .tr("Выберите папку для правила", "Choose a folder for the rule")
                .to_owned();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::sys::pick_folder(&title, Some(&start)));
            });
            self.rules_ui.pick = Some(rx);
        }
        // Advanced: paste a path.
        let label = if self.rules_ui.typed {
            l.tr("Скрыть ввод пути", "Hide path entry")
        } else {
            l.tr("Вставить путь вручную", "Paste a path instead")
        };
        if button(
            ui,
            &p,
            label,
            Kind::Ghost,
            Btn {
                compact: true,
                ..Btn::default()
            },
        )
        .clicked()
        {
            self.rules_ui.typed = !self.rules_ui.typed;
        }
        if self.rules_ui.typed {
            let w = ui.available_width();
            if widgets::field(ui, &p, &mut e.folder_text, "D:\\Recordings", w.min(560.0)).changed()
            {
                e.rule.folder = e.folder_text.trim().into();
            }
        }
    }

    fn ask_preview(&mut self, rule: &RetentionRule, force: bool) {
        if rule.id.is_empty() {
            return;
        }
        let fresh = self
            .rules_ui
            .asked
            .get(&rule.id)
            .is_some_and(|t| t.elapsed().as_secs() < 20);
        if fresh && !force {
            return;
        }
        self.rules_ui.asked.insert(rule.id.clone(), Instant::now());
        let tx = self.msg_tx.clone();
        let rule = RetentionRule {
            enabled: true,
            ..rule.clone()
        };
        let opts = Options::from_hours(0);
        std::thread::spawn(move || {
            let id = rule.id.clone();
            let cats = rules::rule_categories(std::slice::from_ref(&rule));
            let Some(cat) = cats.first() else {
                let _ = tx.send(Msg::Preview(id, RulePreview::default()));
                return;
            };
            let sh = scanner::Shared::default();
            let stats = scanner::scan_category(cat, &opts, &sh);
            let samples = scanner::list_files(cat, &opts, &sh, 2)
                .into_iter()
                .map(|f| (f.path, f.size))
                .collect();
            let _ = tx.send(Msg::Preview(
                id,
                RulePreview {
                    stats,
                    samples,
                    oldest_days: None,
                },
            ));
        });
    }

    pub fn page_rules(&mut self, ui: &mut Ui, now: f64) {
        let (p, l) = (self.p, self.l());
        let _ = now;
        // Preview of every rule once per visit (20 s cache).
        let list = self.cfg.rules.clone();
        for r in list.iter().filter(|r| r.enabled) {
            self.ask_preview(r, false);
        }
        let mut add = false;
        self.header(
            ui,
            l.tr("Правила папок", "Folder rules"),
            l.tr(
                "Для папки — срок хранения. Просроченное находится при запуске.",
                "A retention period per folder. Overdue files are found at startup.",
            ),
            |ui| {
                if button(
                    ui,
                    &p,
                    l.tr("Добавить правило", "Add rule"),
                    Kind::Primary,
                    Btn {
                        icon: Some(Icon::Plus),
                        ..Btn::default()
                    },
                )
                .clicked()
                {
                    add = true;
                }
            },
        );
        if add {
            let id = format!("r{}", Config::now_unix());
            self.rules_ui.err = None;
            self.rules_ui.edit = Some(Edit {
                rule: RetentionRule {
                    id,
                    ..RetentionRule::default()
                },
                is_new: true,
                folder_text: String::new(),
                mask_text: String::new(),
            });
        }
        let overdue: (u64, u64) = list
            .iter()
            .filter(|r| r.enabled)
            .filter_map(|r| self.rules_ui.previews.get(&r.id))
            .fold((0, 0), |a, pv| (a.0 + pv.stats.files, a.1 + pv.stats.bytes));
        if overdue.0 > 0 && self.rules_ui.edit.is_none() {
            egui::Frame::new()
                .fill(alpha(p.acc, 0.10))
                .stroke(Stroke::new(1.0, alpha(p.acc, 0.4)))
                .corner_radius(CornerRadius::same(theme::R_CARD))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(text(
                        format!(
                            "{}: {} {} · {}",
                            l.tr("При запуске найдено просроченное", "Overdue files found"),
                            overdue.0,
                            l.tr("файлов", "files"),
                            fmt_size(l == crate::config::Lang::Ru, overdue.1)
                        ),
                        13.0,
                        p.t1,
                    ));
                });
            ui.add_space(theme::GAP);
        }
        if let Some(mut e) = self.rules_ui.edit.take() {
            if self.rule_editor(ui, &mut e) {
                self.rules_ui.edit = Some(e);
            }
            return;
        }
        if list.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(70.0);
                super::icons::draw(
                    ui.painter(),
                    Icon::Timer,
                    ui.cursor().center_top() + vec2(0.0, 20.0),
                    32.0,
                    p.t3,
                );
                ui.add_space(52.0);
                ui.label(semi(l.tr("Правил пока нет", "No rules yet"), 16.0, p.t1));
                ui.label(text(
                    l.tr(
                        "Выберите папку и задайте срок: файлы старше 3 дней — удалять.",
                        "Pick a folder and a period: delete files older than 3 days.",
                    ),
                    13.0,
                    p.t3,
                ));
            });
            return;
        }
        let mut remove: Option<usize> = None;
        let mut edit: Option<usize> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, r) in self.cfg.rules.iter_mut().enumerate() {
                    let pv = self.rules_ui.previews.get(&r.id);
                    widgets::card(ui, &p, |ui| {
                        ui.set_width(ui.available_width());
                        let (rect, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
                        let ctl_w = 132.0;
                        let tile =
                            Rect::from_min_size(rect.left_top() + vec2(0.0, 7.0), vec2(40.0, 40.0));
                        let pt = ui.painter();
                        pt.rect_filled(
                            tile,
                            CornerRadius::same(theme::R_BTN),
                            alpha(p.acc, if r.enabled { 0.14 } else { 0.06 }),
                        );
                        super::icons::draw(
                            pt,
                            Icon::Folder,
                            tile.center(),
                            20.0,
                            if r.enabled { p.acc } else { p.t3 },
                        );
                        let tx = rect.left() + 54.0;
                        let tw = (rect.width() - 54.0 - ctl_w - 8.0).max(60.0);
                        let (name, parent) = folder_parts(&r.folder);
                        let nw = pw::paint_trunc(
                            pt,
                            pos2(tx, rect.top() + 12.0),
                            &name,
                            egui::FontId::new(13.5, theme::semi()),
                            if r.enabled { p.t1 } else { p.t3 },
                            tw * 0.55,
                        );
                        pw::paint_trunc(
                            pt,
                            pos2(tx + nw + 8.0, rect.top() + 12.0),
                            &parent,
                            egui::FontId::new(12.0, egui::FontFamily::Proportional),
                            p.t3,
                            (tw - nw - 8.0).max(0.0),
                        );
                        let masks = if r.patterns.is_empty() {
                            l.tr("все файлы", "all files").to_owned()
                        } else {
                            r.patterns.join(" ")
                        };
                        let unit = match r.unit {
                            Unit::Minutes => l.tr("мин.", "min"),
                            Unit::Hours => l.tr("ч", "h"),
                            Unit::Days => l.tr("дн.", "d"),
                        };
                        let how = if r.silent {
                            l.tr("удалять автоматически", "delete automatically")
                        } else {
                            l.tr("сначала спрашивать", "ask first")
                        };
                        pw::paint_trunc(
                            pt,
                            pos2(tx, rect.top() + 30.0),
                            &format!(
                                "{} {} {unit} · {masks} · {how}",
                                l.tr("старше", "older than"),
                                r.older_than
                            ),
                            egui::FontId::new(12.0, egui::FontFamily::Proportional),
                            p.t2,
                            tw,
                        );
                        let status = if !r.enabled {
                            l.tr("правило выключено", "rule is off").to_owned()
                        } else if let Some(pv) = pv {
                            if pv.stats.files == 0 {
                                l.tr(
                                    "сейчас ничего не подпадает под правило",
                                    "nothing matches the rule right now",
                                )
                                .to_owned()
                            } else {
                                format!(
                                    "{} · {} — {}",
                                    pw::files(l == crate::config::Lang::Ru, pv.stats.files),
                                    fmt_size(l == crate::config::Lang::Ru, pv.stats.bytes),
                                    l.tr("под правилом сейчас", "under the rule now")
                                )
                            }
                        } else {
                            l.tr("проверяю…", "checking…").to_owned()
                        };
                        pw::paint_trunc(
                            pt,
                            pos2(tx, rect.top() + 48.0),
                            &status,
                            egui::FontId::new(12.0, egui::FontFamily::Proportional),
                            p.t3,
                            tw,
                        );
                        let ctl = Rect::from_min_size(
                            rect.right_top() + vec2(-ctl_w, 0.0),
                            vec2(ctl_w, 54.0),
                        );
                        let mut cu = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(ctl)
                                .layout(Layout::right_to_left(Align::Center)),
                        );
                        if widgets::icon_button(
                            &mut cu,
                            &p,
                            Icon::Trash,
                            l.tr("Удалить правило", "Delete rule"),
                        )
                        .clicked()
                        {
                            remove = Some(i);
                        }
                        if widgets::icon_button(
                            &mut cu,
                            &p,
                            Icon::Sliders,
                            l.tr("Изменить", "Edit"),
                        )
                        .clicked()
                        {
                            edit = Some(i);
                        }
                        widgets::toggle(&mut cu, &p, &mut r.enabled);
                    });
                    ui.add_space(8.0);
                }
                ui.add_space(theme::PAD);
            });
        if let Some(i) = remove {
            self.cfg.rules.remove(i);
        }
        if let Some(i) = edit {
            let rule = self.cfg.rules[i].clone();
            self.rules_ui.err = None;
            self.rules_ui.edit = Some(Edit {
                folder_text: rule.folder.display().to_string(),
                mask_text: rule.patterns.join(" "),
                rule,
                is_new: false,
            });
        }
    }

    /// Returns `false` when the editor should close.
    fn rule_editor(&mut self, ui: &mut Ui, e: &mut Edit) -> bool {
        let (p, l) = (self.p, self.l());
        let mut keep = true;
        let mut save = false;
        // Live preview: re-ask 400 ms after the last change.
        let before = (
            e.rule.folder.clone(),
            e.rule.older_than,
            e.rule.unit,
            e.rule.patterns.clone(),
        );
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                widgets::card(ui, &p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.label(semi(l.tr("Правило", "Rule"), 14.0, p.t1));
                    ui.label(text(l.tr("Папка", "Folder"), 12.0, p.t3));
                    self.folder_picker(ui, e);
                    ui.label(text(
                        l.tr("Удалять файлы старше", "Delete files older than"),
                        12.0,
                        p.t3,
                    ));
                    ui.horizontal(|ui| {
                        widgets::stepper(ui, &p, &mut e.rule.older_than, 1, 9999, "");
                        let cur = usize::from(e.rule.unit == Unit::Days);
                        if let Some(i) = widgets::segmented(
                            ui,
                            &p,
                            &[l.tr("Часы", "Hours"), l.tr("Дни", "Days")],
                            cur,
                        ) {
                            e.rule.unit = if i == 0 { Unit::Hours } else { Unit::Days };
                        }
                    });
                    ui.label(text(
                        l.tr(
                            "Маски файлов (через пробел; пусто — все файлы)",
                            "File masks (space-separated; empty — all files)",
                        ),
                        12.0,
                        p.t3,
                    ));
                    if widgets::field(ui, &p, &mut e.mask_text, "*.mkv *.log", 360.0).changed() {
                        e.rule.patterns =
                            e.mask_text.split_whitespace().map(str::to_owned).collect();
                    }
                    ui.label(text(l.tr("Что делать с просроченным", "What to do with overdue files"), 12.0, p.t3));
                    let cur = usize::from(!e.rule.silent);
                    if let Some(i) = widgets::segmented(
                        ui,
                        &p,
                        &[
                            l.tr("Удалять автоматически", "Delete automatically"),
                            l.tr("Сначала спрашивать", "Ask me first"),
                        ],
                        cur,
                    ) {
                        e.rule.silent = i == 0;
                    }
                    let recycle = self.cfg.quarantine.is_recycle();
                    ui.label(text(
                        if !e.rule.silent {
                            l.tr(
                                "Найденное покажется в результатах очистки — вы сами решаете, что удалить.",
                                "Matches appear in the cleaning results — you decide what to delete.",
                            )
                        } else if recycle {
                            l.tr(
                                "Правило срабатывает в фоне, без окон. Файлы уходят в Корзину — их можно вернуть.",
                                "The rule runs in the background, silently. Files go to the Recycle Bin and can be restored.",
                            )
                        } else {
                            l.tr(
                                "Правило срабатывает в фоне, без окон. Файлы удаляются навсегда (режим меняется в «Автоматизации»).",
                                "The rule runs in the background, silently. Files are deleted permanently (change the mode under Automation).",
                            )
                        },
                        12.0,
                        if e.rule.silent && !recycle { p.me } else { p.t3 },
                    ));
                    if e.rule.silent {
                        let on = e.rule.silent_confirmed;
                        ui.horizontal(|ui| {
                            let state = if on { widgets::Check::On } else { widgets::Check::Off };
                            if widgets::checkbox(ui, &p, state, false) {
                                e.rule.silent_confirmed = !on;
                            }
                            ui.label(text(
                                l.tr(
                                    "Понимаю: подходящие файлы будут удаляться без вопросов",
                                    "I understand: matching files are deleted without asking",
                                ),
                                13.0,
                                p.t1,
                            ));
                        });
                        if let Err(err @ RuleError::PersonalTooBroad) = retention::validate_silent(&e.rule) {
                            ui.label(text(error_text(l, &err), 12.0, p.me));
                        }
                    }
                    let mut rec = e.rule.recursive;
                    ui.horizontal(|ui| {
                        if widgets::checkbox(
                            ui,
                            &p,
                            if rec {
                                widgets::Check::On
                            } else {
                                widgets::Check::Off
                            },
                            false,
                        ) {
                            rec = !rec;
                        }
                        ui.label(text(
                            l.tr("Включая вложенные папки", "Include sub-folders"),
                            13.0,
                            p.t1,
                        ));
                    });
                    e.rule.recursive = rec;
                });
                ui.add_space(theme::GAP);
                // Preview.
                widgets::card(ui, &p, |ui| {
                    ui.set_width(ui.available_width());
                    match retention::validate_rule(&e.rule) {
                        Err(err) => {
                            if e.rule.folder.as_os_str().is_empty() {
                                ui.label(text(
                                    l.tr(
                                        "Укажите папку, чтобы увидеть, что будет удалено.",
                                        "Enter a folder to see what would be deleted.",
                                    ),
                                    13.0,
                                    p.t3,
                                ));
                            } else {
                                ui.label(text(error_text(l, &err), 13.0, p.lo));
                            }
                        }
                        Ok(_) => match self.rules_ui.previews.get(&e.rule.id) {
                            Some(pv) => {
                                ui.label(semi(
                                    format!(
                                        "{} {} {} · {}",
                                        l.tr("Будет удалено", "Will delete"),
                                        pv.stats.files,
                                        l.tr("файлов", "files"),
                                        fmt_size(l == crate::config::Lang::Ru, pv.stats.bytes)
                                    ),
                                    13.0,
                                    p.t1,
                                ));
                                for (path, size) in &pv.samples {
                                    ui.label(mono(
                                        format!(
                                            "{}  {}",
                                            super::clean::short_path(path),
                                            fmt_size(l == crate::config::Lang::Ru, *size)
                                        ),
                                        12.0,
                                        p.t2,
                                    ));
                                }
                            }
                            None => {
                                ui.label(text(l.tr("Считаю…", "Counting…"), 13.0, p.t3));
                            }
                        },
                    }
                });
                ui.add_space(theme::GAP);
                if let Some(m) = self.rules_ui.err {
                    ui.label(text(m, 12.5, p.lo));
                }
                ui.horizontal(|ui| {
                    if button(
                        ui,
                        &p,
                        l.tr("Сохранить", "Save"),
                        Kind::Primary,
                        Btn::default(),
                    )
                    .clicked()
                    {
                        save = true;
                    }
                    if button(
                        ui,
                        &p,
                        l.tr("Отмена", "Cancel"),
                        Kind::Secondary,
                        Btn::default(),
                    )
                    .clicked()
                    {
                        keep = false;
                    }
                });
            });
        let after = (
            e.rule.folder.clone(),
            e.rule.older_than,
            e.rule.unit,
            e.rule.patterns.clone(),
        );
        if before != after {
            self.rules_ui.dirty_at = Some(Instant::now());
            self.rules_ui.previews.remove(&e.rule.id);
        }
        if let Some(t) = self.rules_ui.dirty_at {
            if t.elapsed().as_millis() >= 400 {
                self.rules_ui.dirty_at = None;
                if retention::validate_rule(&e.rule).is_ok() {
                    let r = e.rule.clone();
                    self.ask_preview(&r, true);
                }
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(120));
            }
        } else if !self.rules_ui.previews.contains_key(&e.rule.id)
            && retention::validate_rule(&e.rule).is_ok()
        {
            let r = e.rule.clone();
            self.ask_preview(&r, false);
        }
        if save {
            let checked = retention::validate_rule(&e.rule).and_then(|_| {
                if e.rule.silent {
                    retention::validate_silent(&e.rule)
                } else {
                    Ok(())
                }
            });
            match checked {
                Ok(()) => {
                    if e.rule.name.is_empty() {
                        e.rule.name = e
                            .rule
                            .folder
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                    }
                    if e.is_new {
                        self.cfg.rules.push(e.rule.clone());
                    } else if let Some(r) = self.cfg.rules.iter_mut().find(|r| r.id == e.rule.id) {
                        *r = e.rule.clone();
                    }
                    self.rules_ui.err = None;
                    self.rules_ui.asked.clear();
                    keep = false;
                }
                Err(err) => self.rules_ui.err = Some(error_text(l, &err)),
            }
        }
        // Sense is imported for hit areas used by widgets in this module.
        let _ = (Sense::hover(), StrokeKind::Inside);
        keep
    }
}
