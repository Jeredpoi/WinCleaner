//! "Settings": language, appearance, protection and the knowledge bases.

use super::auto_page::{pages_widgets as pw, section};
use super::icons::{self, Icon};
use super::theme::{self, ACCENTS, accent_color};
use super::widgets::{self, Btn, Kind, button, text};
use super::{App, Upd};
use crate::config::{Lang, ThemeMode};
use eframe::egui::{self, Sense, Stroke, Ui, vec2};
use std::time::Instant;

#[derive(Default)]
pub struct SettingsUi {
    pub new_excl: String,
    pub purge_armed: Option<Instant>,
    /// Journal rows that are expanded (keyed by the entry's unix time).
    pub hist_open: std::collections::HashSet<u64>,
    /// A folder dialog is open for the exclusions list.
    pub excl_pick: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
    /// The "paste a path" field of the exclusions list is visible.
    pub excl_typed: bool,
}

impl App {
    pub fn page_settings(&mut self, ui: &mut Ui) {
        let (p, l) = (self.p, self.l());
        self.header(
            ui,
            l.tr("Настройки", "Settings"),
            l.tr(
                "Язык, внешний вид, защита и приватность.",
                "Language, appearance, protection and privacy.",
            ),
            |_| {},
        );
        let mut restart_tour = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            section(ui, &p, l.tr("Общие", "General"), |ui| {
                pw::form_row(ui, &p, l.tr("Язык", "Language"), |ui| {
                    let cur = usize::from(self.cfg.lang == Lang::En);
                    if let Some(i) = widgets::segmented(ui, &p, &["Русский", "English"], cur) {
                        self.cfg.lang = if i == 0 { Lang::Ru } else { Lang::En };
                    }
                });
                pw::form_row(ui, &p, l.tr("Знакомство", "Intro"), |ui| {
                    if button(ui, &p, l.tr("Показать тур заново", "Show the tour again"), Kind::Secondary, Btn::default()).clicked() {
                        restart_tour = true;
                    }
                });
                pw::form_row(ui, &p, l.tr("Тема", "Theme"), |ui| {
                    let cur = match self.cfg.theme {
                        ThemeMode::Dark => 0,
                        ThemeMode::Light => 1,
                        ThemeMode::System => 2,
                    };
                    if let Some(i) = widgets::segmented(ui, &p, &[l.tr("Тёмная", "Dark"), l.tr("Светлая", "Light"), l.tr("Системная", "System")], cur) {
                        self.cfg.theme = [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System][i];
                    }
                });
                pw::form_row(ui, &p, l.tr("Акцентный цвет", "Accent colour"), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for (i, (ru, en, _)) in ACCENTS.iter().enumerate() {
                        let col = accent_color(i, p.dark);
                        let on = self.cfg.accent == i;
                        let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        let k = theme::anim(ui.ctx(), r.id, on, 0.12);
                        ui.painter().circle_filled(rect.center(), 12.0, col);
                        if k > 0.0 {
                            ui.painter().circle_stroke(rect.center(), 12.0 + 3.0 * k, Stroke::new(2.0, theme::alpha(p.t1, k)));
                            icons::draw(ui.painter(), Icon::Check, rect.center(), 14.0, theme::alpha(p.acc_t, k));
                        }
                        widgets::focus_ring(ui, &p, &r, rect, 14);
                        widgets::pointer(&r);
                        if r.on_hover_text(l.tr(ru, en)).clicked() {
                            self.cfg.accent = i;
                        }
                    }
                });
            });
            section(ui, &p, l.tr("Свежие файлы", "Recent files"), |ui| {
                ui.label(text(
                    l.tr("Файлы новее этого срока не трогаются никогда.", "Files newer than this are never touched."),
                    12.0,
                    p.t3,
                ));
                pw::form_row(ui, &p, l.tr("Не трогать младше", "Never touch younger than"), |ui| {
                    widgets::stepper(ui, &p, &mut self.cfg.min_age_hours, 0, 720, l.tr("ч", "h"));
                });
            });
            section(ui, &p, l.tr("Никогда не трогать", "Never touch"), |ui| {
                ui.label(text(
                    l.tr("Папки и файлы, которые сканер никогда не открывает.", "Folders and files the scanner never opens."),
                    12.0,
                    p.t3,
                ));
                // Result of the folder dialog, if one was open.
                if let Some(rx) = &self.set_ui.excl_pick {
                    match rx.try_recv() {
                        Ok(res) => {
                            self.set_ui.excl_pick = None;
                            if let Some(path) = res {
                                let s = path.display().to_string();
                                if !self.cfg.exclusions.iter().any(|e| e.eq_ignore_ascii_case(&s)) {
                                    self.cfg.exclusions.push(s);
                                }
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
                        }
                        Err(_) => self.set_ui.excl_pick = None,
                    }
                }
                let mut del = None;
                for (i, e) in self.cfg.exclusions.iter().enumerate() {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                    let pt = ui.painter();
                    let path = std::path::Path::new(e);
                    let name = path.file_name().map_or_else(|| e.clone(), |n| n.to_string_lossy().into_owned());
                    let parent = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                    icons::draw(pt, Icon::Folder, rect.left_center() + vec2(10.0, 0.0), 16.0, p.t3);
                    let w = pw::paint_trunc(pt, rect.left_center() + vec2(26.0, 0.0), &name, egui::FontId::new(13.0, theme::semi()), p.t1, (rect.width() - 80.0) * 0.4);
                    if !parent.is_empty() {
                        pw::paint_trunc(
                            pt,
                            rect.left_center() + vec2(26.0 + w + 10.0, 0.0),
                            &parent,
                            egui::FontId::new(12.0, egui::FontFamily::Proportional),
                            p.t3,
                            rect.width() - 26.0 - w - 10.0 - 44.0,
                        );
                    }
                    let br = egui::Rect::from_center_size(rect.right_center() - vec2(16.0, 0.0), vec2(28.0, 28.0));
                    let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(br));
                    if widgets::icon_button(&mut cu, &p, Icon::Close, l.tr("Убрать", "Remove")).clicked() {
                        del = Some(i);
                    }
                }
                if let Some(i) = del {
                    self.cfg.exclusions.remove(i);
                }
                ui.horizontal(|ui| {
                    let busy = self.set_ui.excl_pick.is_some();
                    if button(ui, &p, l.tr("Выбрать папку…", "Choose folder…"), Kind::Secondary, Btn { icon: Some(Icon::Folder), disabled: busy, ..Btn::default() }).clicked() {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let title = l.tr("Папка, которую нужно исключить", "Folder to exclude").to_owned();
                        std::thread::spawn(move || {
                            let _ = tx.send(crate::sys::pick_folder(&title, None));
                        });
                        self.set_ui.excl_pick = Some(rx);
                    }
                    let label = if self.set_ui.excl_typed {
                        l.tr("Скрыть ввод пути", "Hide path entry")
                    } else {
                        l.tr("Ввести путь вручную", "Type a path")
                    };
                    if button(ui, &p, label, Kind::Ghost, Btn::default()).clicked() {
                        self.set_ui.excl_typed = !self.set_ui.excl_typed;
                    }
                });
                if self.set_ui.excl_typed {
                    ui.horizontal(|ui| {
                        let mut s = std::mem::take(&mut self.set_ui.new_excl);
                        widgets::field(ui, &p, &mut s, "D:\\Projects", 360.0);
                        let ok = !s.trim().is_empty() && !s.contains(['*', '?']);
                        if button(ui, &p, l.tr("Добавить", "Add"), Kind::Secondary, Btn { icon: Some(Icon::Plus), disabled: !ok, ..Btn::default() }).clicked() {
                            self.cfg.exclusions.push(s.trim().to_owned());
                            s.clear();
                        }
                        self.set_ui.new_excl = s;
                    });
                    if self.set_ui.new_excl.contains(['*', '?']) {
                        ui.label(text(l.tr("Маски пока не поддерживаются — укажите папку или файл.", "Masks are not supported yet — enter a folder or a file."), 12.0, p.me));
                    }
                }
            });
            section(ui, &p, l.tr("Обновления", "Updates"), |ui| {
                ui.label(text(format!("{} {}", l.tr("Установленная версия:", "Installed version:"), crate::update::CURRENT),
                    13.0,
                    p.t1,
                ));
                let status = match &self.upd {
                    Upd::Idle => String::new(),
                    Upd::Checking => l.tr("Проверяю…", "Checking…").to_string(),
                    Upd::UpToDate => l.tr("У вас последняя версия.", "You are up to date.").to_string(),
                    Upd::Available(r) => format!("{} {}", l.tr("Доступна новая версия", "New version available:"), r.version),
                    Upd::Downloading(r) => format!("{} {}…", l.tr("Скачиваю и устанавливаю версию", "Downloading and installing version"), r.version),
                    Upd::Failed(e) => format!("{} {e}", l.tr("Не удалось:", "Failed:")),
                };
                if !status.is_empty() {
                    let col = if matches!(self.upd, Upd::Failed(_)) { p.lo } else { p.t2 };
                    ui.label(text(status.clone(), 12.5, col));
                }
                if let Upd::Available(r) = &self.upd {
                    if !r.notes.trim().is_empty() {
                        let short: String = r.notes.trim().chars().take(400).collect();
                        ui.label(text(short, 12.0, p.t3));
                    }
                }
                ui.horizontal(|ui| {
                    let busy = matches!(self.upd, Upd::Checking | Upd::Downloading(_));
                    if let Upd::Available(r) = self.upd.clone() {
                        if button(ui, &p, l.tr("Обновить и перезапустить", "Update and restart"), Kind::Primary, Btn::default()).clicked() {
                            self.install_update(r);
                        }
                    }
                    if button(ui, &p, l.tr("Проверить обновления", "Check for updates"), Kind::Secondary, Btn { disabled: busy, ..Btn::default() }).clicked() {
                        self.check_updates();
                    }
                });
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Проверять при запуске", "Check on start"),
                    l.tr("Раз в несколько часов приложение спрашивает GitHub о новой версии. Ставится только с вашего согласия.", "Every few hours the app asks GitHub for a newer version. It installs only with your consent."),
                    &mut self.cfg.update_check,
                );
            });
            section(ui, &p, l.tr("Умные подсказки", "Smart hints"), |ui| {
                ui.label(text(
                    l.tr(
                        "Приложение сверяется с базами знаний: своими правилами, каталогом из репозитория проекта, списком очистки Microsoft и списками сообщества. Это только подсказка — решение принимает локальная проверка.",
                        "The app consults knowledge bases: its own rules, the catalog hosted in the project repository, Microsoft's cleanup list and community lists. It is only a hint — the local check decides.",
                    ),
                    12.5,
                    p.t2,
                ));
                widgets::switch_row(
                    ui,
                    &p,
                    l.tr("Использовать списки известных файлов", "Use known-files lists"),
                    l.tr("Сверка идёт на этом компьютере. Раз в сутки приложение скачивает свежий каталог с GitHub (проверяется по контрольной сумме); данные о ваших файлах никуда не отправляются.", "Matching happens on this PC. Once a day the app downloads the latest catalog from GitHub (checked against a checksum); nothing about your files is sent."),
                    &mut self.cfg.intel_enabled,
                );
                let cat = crate::catalog::load();
                ui.label(text(
                    &if l == crate::config::Lang::Ru {
                        format!("Каталог: версия {} · {}", cat.version, if cat.updated { "обновлён из репозитория" } else { "встроенная копия" })
                    } else {
                        format!("Catalog: version {} · {}", cat.version, if cat.updated { "updated from the repository" } else { "built-in copy" })
                    },
                    12.0,
                    p.t3,
                ));
            });
            ui.add_space(theme::PAD);
        });
        if restart_tour {
            self.restart_tour();
        }
    }
}
