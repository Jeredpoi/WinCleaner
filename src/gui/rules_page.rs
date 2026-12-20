//! "Folder rules": keep files in a folder for N hours/days, then delete them.

use super::icons::Icon;
use super::theme::{self, alpha};
use super::widgets::{self, Btn, Kind, button, mono, semi, text};
use super::{App, Msg, RulePreview};
use crate::config::{Config, RetentionRule, Unit};
use crate::retention::{self, RuleError};
use crate::rules;
use crate::scanner::{self, Options};
use crate::util::fmt_size;
use eframe::egui::{self, Align, CornerRadius, Layout, Sense, Stroke, StrokeKind, Ui, vec2};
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
    }
}

impl App {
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
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(mono(r.folder.display().to_string(), 13.0, p.t1));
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
                                ui.label(text(
                                    format!(
                                        "{} {} {unit} · {masks} · {}",
                                        l.tr("старше", "older than"),
                                        r.older_than,
                                        if r.silent {
                                            l.tr("удалять тихо", "delete silently")
                                        } else {
                                            l.tr("спрашивать", "ask first")
                                        }
                                    ),
                                    12.0,
                                    p.t2,
                                ));
                                ui.label(text(
                                    if !r.enabled {
                                        l.tr("правило выключено", "rule is off").to_owned()
                                    } else if let Some(pv) = pv {
                                        format!(
                                            "{} {} · {} — {}",
                                            pv.stats.files,
                                            l.tr("файлов", "files"),
                                            fmt_size(l == crate::config::Lang::Ru, pv.stats.bytes),
                                            l.tr("под правилом сейчас", "under the rule now")
                                        )
                                    } else {
                                        l.tr("проверяю…", "checking…").to_owned()
                                    },
                                    12.0,
                                    p.t3,
                                ));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::icon_button(
                                    ui,
                                    &p,
                                    Icon::Trash,
                                    l.tr("Удалить правило", "Delete rule"),
                                )
                                .clicked()
                                {
                                    remove = Some(i);
                                }
                                if widgets::icon_button(
                                    ui,
                                    &p,
                                    Icon::Sliders,
                                    l.tr("Изменить", "Edit"),
                                )
                                .clicked()
                                {
                                    edit = Some(i);
                                }
                                widgets::toggle(ui, &p, &mut r.enabled);
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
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
                    let w = ui.available_width();
                    if widgets::field(ui, &p, &mut e.folder_text, "D:\\Recordings", w.min(560.0))
                        .changed()
                    {
                        e.rule.folder = e.folder_text.trim().into();
                    }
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
                    ui.label(text(l.tr("Действие", "Action"), 12.0, p.t3));
                    let cur = usize::from(!e.rule.silent);
                    if let Some(i) = widgets::segmented(
                        ui,
                        &p,
                        &[
                            l.tr(
                                "Удалять тихо (в карантин)",
                                "Delete silently (to quarantine)",
                            ),
                            l.tr("Спрашивать", "Ask first"),
                        ],
                        cur,
                    ) {
                        e.rule.silent = i == 0;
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
            match retention::validate_rule(&e.rule) {
                Ok(_) => {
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
