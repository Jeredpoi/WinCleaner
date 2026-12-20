//! Tiny built-in translation table (English / Russian).

use crate::config::Lang;

/// `(key, English, Russian)`
const T: &[(&str, &str, &str)] = &[
    // navigation
    ("nav.clean", "Cleaner", "Очистка"),
    ("nav.auto", "Automation", "Автоматизация"),
    ("nav.settings", "Settings", "Настройки"),
    ("nav.about", "About", "О программе"),
    ("side.freed", "Freed in total", "Всего освобождено"),
    ("side.admin", "Administrator", "Администратор"),
    ("side.user", "Standard user", "Обычный пользователь"),
    // cleaner
    ("clean.title", "Deep clean", "Глубокая очистка"),
    (
        "clean.sub",
        "Pick a drive — WinCleaner will find everything you can safely delete.",
        "Выберите диск — WinCleaner найдёт всё, что можно безопасно удалить.",
    ),
    ("clean.free", "free of", "свободно из"),
    ("clean.scan", "Scan", "Сканировать"),
    ("clean.ready", "Ready to scan", "Готов к сканированию"),
    ("clean.scanning", "Scanning…", "Сканирую…"),
    ("clean.cleaning", "Cleaning…", "Очищаю…"),
    ("clean.found_files", "files found", "файлов найдено"),
    ("clean.cancel", "Cancel", "Отмена"),
    ("clean.rescan", "Rescan", "Пересканировать"),
    ("clean.clean", "Clean", "Очистить"),
    (
        "clean.can_free",
        "can be safely removed",
        "можно безопасно удалить",
    ),
    ("clean.selected", "selected", "выбрано"),
    (
        "clean.nothing",
        "Your system is already clean. Nothing to remove!",
        "Система уже чистая. Удалять нечего!",
    ),
    ("clean.freed", "Freed", "Освобождено"),
    ("clean.done_stats", "files removed", "файлов удалено"),
    (
        "clean.skipped",
        "skipped (in use)",
        "пропущено (используются)",
    ),
    ("clean.again", "Back to start", "Вернуться"),
    (
        "clean.need_admin",
        "Some system areas need administrator rights.",
        "Для части системных областей нужны права администратора.",
    ),
    (
        "clean.restart_admin",
        "Restart as administrator",
        "Перезапустить от администратора",
    ),
    ("clean.no_drives", "No drives found", "Диски не найдены"),
    (
        "clean.confirm",
        "Selected items will be deleted permanently.",
        "Выбранное будет удалено безвозвратно.",
    ),
    ("badge.careful", "careful", "осторожно"),
    ("badge.admin", "admin", "админ"),
    // groups
    ("g.System", "Windows system", "Система Windows"),
    ("g.Browsers", "Browsers", "Браузеры"),
    ("g.Apps", "Applications", "Приложения"),
    ("g.Dev", "Developer caches", "Кэши разработчика"),
    ("g.Drive", "Whole drive", "Весь диск"),
    // categories: n.<id> = name, d.<id> = description
    ("n.user_temp", "Temporary files", "Временные файлы"),
    (
        "d.user_temp",
        "Leftovers of apps and installers in your Temp folder",
        "Остатки программ и установщиков в папке Temp",
    ),
    ("n.win_temp", "Windows temp", "Временные файлы Windows"),
    (
        "d.win_temp",
        "System-wide temporary files",
        "Системные временные файлы",
    ),
    (
        "n.wu_cache",
        "Windows Update cache",
        "Кэш Центра обновления",
    ),
    (
        "d.wu_cache",
        "Already installed update downloads",
        "Скачанные и уже установленные обновления",
    ),
    (
        "n.delivery_opt",
        "Delivery Optimization",
        "Оптимизация доставки",
    ),
    (
        "d.delivery_opt",
        "Cached update pieces shared with other PCs",
        "Кэш обновлений для раздачи другим ПК",
    ),
    ("n.thumbnails", "Thumbnail cache", "Кэш миниатюр"),
    (
        "d.thumbnails",
        "Explorer rebuilds it automatically",
        "Проводник пересоздаст его сам",
    ),
    (
        "n.error_reports",
        "Error reports & crash dumps",
        "Отчёты об ошибках и дампы",
    ),
    (
        "d.error_reports",
        "Windows Error Reporting and app crash dumps",
        "Отчёты Windows об ошибках и дампы падений программ",
    ),
    (
        "n.memory_dumps",
        "System memory dumps",
        "Дампы памяти системы",
    ),
    (
        "d.memory_dumps",
        "Blue-screen dumps, often gigabytes",
        "Дампы синих экранов, часто гигабайты",
    ),
    ("n.win_logs", "Windows logs", "Журналы Windows"),
    (
        "d.win_logs",
        "Old CBS / DISM / setup logs",
        "Старые журналы CBS, DISM и установки",
    ),
    (
        "n.shader_cache",
        "Graphics shader cache",
        "Кэш шейдеров видеокарты",
    ),
    (
        "d.shader_cache",
        "DirectX, NVIDIA, AMD — rebuilt on demand",
        "DirectX, NVIDIA, AMD — пересоздаётся при необходимости",
    ),
    ("n.prefetch", "Prefetch", "Prefetch"),
    (
        "d.prefetch",
        "App launch hints; next launches are slightly slower",
        "Подсказки запуска; следующие запуски чуть медленнее",
    ),
    (
        "n.windows_old",
        "Previous Windows installation",
        "Предыдущая установка Windows",
    ),
    (
        "d.windows_old",
        "Windows.old — you will not be able to roll back",
        "Windows.old — откат на прежнюю версию станет невозможен",
    ),
    ("n.br_chrome", "Google Chrome", "Google Chrome"),
    ("n.br_edge", "Microsoft Edge", "Microsoft Edge"),
    ("n.br_brave", "Brave", "Brave"),
    ("n.br_vivaldi", "Vivaldi", "Vivaldi"),
    ("n.br_opera", "Opera", "Opera"),
    ("n.br_firefox", "Firefox", "Firefox"),
    (
        "d.br",
        "Page cache, code cache, GPU cache (no passwords or history)",
        "Кэш страниц, кода и GPU (пароли и история не затрагиваются)",
    ),
    ("n.app_discord", "Discord", "Discord"),
    ("n.app_slack", "Slack", "Slack"),
    ("n.app_vscode", "VS Code", "VS Code"),
    ("n.app_teams", "Microsoft Teams", "Microsoft Teams"),
    ("n.app_spotify", "Spotify", "Spotify"),
    ("n.app_steam", "Steam web cache", "Веб-кэш Steam"),
    (
        "d.app",
        "Cache only — your accounts and settings stay",
        "Только кэш — аккаунты и настройки сохраняются",
    ),
    (
        "n.dev_caches",
        "Package manager caches",
        "Кэши менеджеров пакетов",
    ),
    (
        "d.dev_caches",
        "npm, pip, NuGet, Yarn, Cargo — re-downloaded when needed",
        "npm, pip, NuGet, Yarn, Cargo — скачиваются заново при необходимости",
    ),
    ("n.recycle_bin", "Recycle Bin", "Корзина"),
    (
        "d.recycle_bin",
        "Everything you have already deleted",
        "Всё, что вы уже удалили",
    ),
    ("n.junk_files", "Stray junk files", "Разбросанный мусор"),
    (
        "d.junk_files",
        "*.tmp, *.chk, *.dmp, Thumbs.db anywhere on the drive",
        "*.tmp, *.chk, *.dmp, Thumbs.db по всему диску",
    ),
    // automation
    ("auto.title", "Automation", "Автоматизация"),
    (
        "auto.sub",
        "Let WinCleaner keep your PC clean without your attention.",
        "Пусть WinCleaner сам следит за чистотой.",
    ),
    (
        "auto.startup",
        "Start with Windows",
        "Запускать вместе с Windows",
    ),
    (
        "auto.startup_d",
        "Scan the system right after you sign in",
        "Сканировать систему сразу после входа",
    ),
    (
        "auto.notify",
        "Notify about found junk",
        "Уведомлять о найденном мусоре",
    ),
    (
        "auto.notify_d",
        "Show how much can be safely removed",
        "Показать, сколько можно безопасно удалить",
    ),
    (
        "auto.threshold",
        "Only notify if more than",
        "Уведомлять, если больше",
    ),
    (
        "auto.autoclean",
        "Automatic cleaning",
        "Автоматическая очистка",
    ),
    (
        "auto.autoclean_d",
        "Silently clean the selected categories in the background",
        "Тихо очищать выбранные категории в фоне",
    ),
    ("auto.remind", "Cleaning reminder", "Напоминание об очистке"),
    (
        "auto.remind_d",
        "Get a notification when it's time to clean",
        "Получать уведомление, когда пора чистить",
    ),
    ("auto.every", "Every", "Каждые"),
    (
        "auto.note",
        "Scheduled jobs run through Windows Task Scheduler, so WinCleaner uses no memory while waiting.",
        "Задачи выполняются через Планировщик Windows — пока WinCleaner ждёт, он не занимает память.",
    ),
    ("unit.Minutes", "minutes", "мин."),
    ("unit.Hours", "hours", "ч."),
    ("unit.Days", "days", "дн."),
    // settings
    ("set.title", "Settings", "Настройки"),
    ("set.sub", "Make it yours.", "Настройте под себя."),
    ("set.lang", "Language", "Язык"),
    ("set.accent", "Accent color", "Цвет акцента"),
    ("set.age", "Protect recent files", "Защита свежих файлов"),
    (
        "set.age_d",
        "Never delete files modified within the last",
        "Не удалять файлы, изменённые за последние",
    ),
    ("set.hours", "h", "ч"),
    ("set.cats", "What to clean", "Что очищать"),
    (
        "set.cats_d",
        "Choose which categories are included by default — also used by automatic cleaning.",
        "Выберите категории по умолчанию — их же использует автоочистка.",
    ),
    ("set.reset", "Reset statistics", "Сбросить статистику"),
    // about
    (
        "about.tagline",
        "Fast. Light. Beautiful.",
        "Быстро. Легко. Красиво.",
    ),
    (
        "about.text",
        "WinCleaner is written in Rust: a single small file, no background services and almost no memory use.",
        "WinCleaner написан на Rust: один небольшой файл, никаких фоновых служб и минимум памяти.",
    ),
    (
        "about.license",
        "Source-available — see LICENSE",
        "Открытый исходный код — см. LICENSE",
    ),
    ("about.version", "Version", "Версия"),
    // notifications
    (
        "notif.found.title",
        "WinCleaner found junk",
        "WinCleaner нашёл мусор",
    ),
    (
        "notif.found.body",
        "{} can be safely removed. Open WinCleaner to clean it.",
        "{} можно безопасно удалить. Откройте WinCleaner, чтобы очистить.",
    ),
    (
        "notif.cleaned.title",
        "Automatic cleaning done",
        "Автоочистка завершена",
    ),
    ("notif.cleaned.body", "Freed {}.", "Освобождено {}."),
    (
        "notif.remind.title",
        "Time to clean your PC",
        "Пора почистить компьютер",
    ),
    (
        "notif.remind.body",
        "Open WinCleaner and free some space.",
        "Откройте WinCleaner и освободите место.",
    ),
];

/// Looks a string up; unknown keys show as `?` (visible, never a panic).
pub fn t(lang: Lang, key: &str) -> &'static str {
    lookup(lang, key).unwrap_or("?")
}

fn lookup(lang: Lang, key: &str) -> Option<&'static str> {
    T.iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, en, ru)| if lang == Lang::Ru { *ru } else { *en })
}

/// Name of a category, e.g. `cat_name(lang, "br_chrome")`.
pub fn cat_name(lang: Lang, id: &str) -> &'static str {
    lookup(lang, &format!("n.{id}")).unwrap_or("?")
}

/// One-line description of a category (browsers and apps share one text).
pub fn cat_desc(lang: Lang, id: &str) -> &'static str {
    let key = if id.starts_with("br_") {
        "d.br".to_string()
    } else if id.starts_with("app_") {
        "d.app".to_string()
    } else {
        format!("d.{id}")
    };
    lookup(lang, &key).unwrap_or("")
}

/// `fmt("{} left", "5 MB")`-style single placeholder substitution.
pub fn fill(template: &str, value: &str) -> String {
    template.replacen("{}", value, 1)
}

pub fn fmt_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    match i {
        0 => format!("{b} B"),
        1 | 2 => format!("{v:.0} {}", U[i]),
        _ => format!("{v:.2} {}", U[i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<_> = T.iter().map(|t| t.0).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(n, keys.len());
    }

    #[test]
    fn every_catalog_category_is_translated() {
        let mut cats = crate::rules::catalog(None);
        cats.push(crate::rules::Category {
            id: "recycle_bin",
            group: crate::rules::Group::Drive,
            safety: crate::rules::Safety::Safe,
            needs_admin: false,
            special: crate::rules::Special::None,
            targets: vec![],
        });
        for id in [
            "user_temp",
            "win_temp",
            "wu_cache",
            "delivery_opt",
            "thumbnails",
            "error_reports",
            "memory_dumps",
            "win_logs",
            "shader_cache",
            "prefetch",
            "windows_old",
            "br_chrome",
            "br_edge",
            "br_brave",
            "br_vivaldi",
            "br_opera",
            "br_firefox",
            "app_discord",
            "app_slack",
            "app_vscode",
            "app_teams",
            "app_spotify",
            "app_steam",
            "dev_caches",
            "recycle_bin",
            "junk_files",
        ] {
            for lang in [Lang::En, Lang::Ru] {
                assert_ne!(cat_name(lang, id), "?", "{id}");
                assert!(!cat_desc(lang, id).is_empty(), "{id}");
            }
        }
        for c in cats {
            assert_ne!(cat_name(Lang::En, c.id), "?", "{}", c.id);
        }
    }

    #[test]
    fn bytes() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1536 * 1024 * 1024), "1.50 GB");
    }
}
