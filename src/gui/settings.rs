//! "Settings": language, appearance, protection and the knowledge bases.

use super::auto_page::section;
use super::icons::{self, Icon};
use super::theme::{self, ACCENTS, accent_color};
use super::widgets::{self, Btn, Kind, button, mono, text};
use super::{App, Upd};
use crate::config::{Lang, ThemeMode};
use eframe::egui::{self, Align, Layout, Sense, Stroke, Ui, vec2};
use std::time::Instant;

#[derive(Default)]
pub struct SettingsUi {
    pub new_excl: String,
    pub purge_armed: Option<Instant>,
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
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            section(ui, &p, l.tr("Общие", "General"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(text(l.tr("Язык", "Language"), 13.0, p.t2));
                    let cur = usize::from(self.cfg.lang == Lang::En);
                    if let Some(i) = widgets::segmented(ui, &p, &["Русский", "English"], cur) {
                        self.cfg.lang = if i == 0 { Lang::Ru } else { Lang::En };
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(text(l.tr("Тема", "Theme"), 13.0, p.t2));
                    let cur = match self.cfg.theme {
                        ThemeMode::Dark => 0,
                        ThemeMode::Light => 1,
                        ThemeMode::System => 2,
                    };
                    if let Some(i) = widgets::segmented(ui, &p, &[l.tr("Тёмная", "Dark"), l.tr("Светлая", "Light"), l.tr("Системная", "System")], cur) {
                        self.cfg.theme = [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System][i];
                    }
                });
                ui.label(text(l.tr("Акцентный цвет", "Accent colour"), 13.0, p.t2));
                ui.horizontal(|ui| {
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
            section(ui, &p, l.tr("Защита свежих файлов", "Recent-file protection"), |ui| {
                ui.label(text(
                    l.tr("Файлы младше этого срока не трогаются никогда.", "Files younger than this are never touched."),
                    12.0,
                    p.t3,
                ));
                widgets::stepper(ui, &p, &mut self.cfg.min_age_hours, 0, 720, l.tr("часа", "hours"));
            });
            section(ui, &p, l.tr("Исключения", "Exclusions"), |ui| {
                ui.label(text(
                    l.tr("Папки и файлы, которые сканер никогда не открывает.", "Folders and files the scanner never opens."),
                    12.0,
                    p.t3,
                ));
                let mut del = None;
                for (i, e) in self.cfg.exclusions.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(mono(e.clone(), 12.0, p.t1));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(ui, &p, Icon::Close, l.tr("Убрать", "Remove")).clicked() {
                                del = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = del {
                    self.cfg.exclusions.remove(i);
                }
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
            section(ui, &p, "Cloud Intelligence", |ui| {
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
                    l.tr("Использовать базы знаний", "Use knowledge bases"),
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
        });
    }
}
