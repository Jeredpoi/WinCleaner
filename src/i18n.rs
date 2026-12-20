//! Category names and the language helper. Screen texts are written inline as
//! `l.tr("русский", "english")`; only the catalog (ids from `rules`) lives in a table.

use crate::config::Lang;

impl Lang {
    /// Picks the Russian or the English text.
    pub fn tr(self, ru: &'static str, en: &'static str) -> &'static str {
        if self == Lang::Ru { ru } else { en }
    }
}

/// `(key, English, Russian)`
const T: &[(&str, &str, &str)] = &[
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
    ("n.large_files", "Large files", "Большие файлы"),
    (
        "d.large_files",
        "Over 256 MB — you pick what goes",
        "Больше 256 МБ — вы сами выбираете, что удалить",
    ),
    (
        "n.db_ms",
        "Windows Disk Cleanup handlers",
        "Обработчики очистки диска Windows",
    ),
    (
        "d.db_ms",
        "Locations Microsoft itself lists as safe to clean",
        "Места, которые сама Microsoft считает безопасными для очистки",
    ),
    (
        "n.db_catalog",
        "Caches of known apps (WinCleaner catalog)",
        "Кэши известных программ (каталог WinCleaner)",
    ),
    (
        "d.db_catalog",
        "Listed in the WinCleaner catalog — check before deleting",
        "Есть в каталоге WinCleaner — проверьте перед удалением",
    ),
    (
        "n.db_community",
        "Other apps' caches (community lists)",
        "Кэши других программ (списки сообщества)",
    ),
    (
        "d.db_community",
        "Found in a community list — check before deleting",
        "Найдено в списке сообщества — проверьте перед удалением",
    ),
];

fn lookup(lang: Lang, key: &str) -> Option<&'static str> {
    T.iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, en, ru)| if lang == Lang::Ru { *ru } else { *en })
}

/// Display name of a category id; user rules show their own name, unknown ids their id.
pub fn cat_name(lang: Lang, id: &str) -> Option<&'static str> {
    lookup(lang, &format!("n.{id}"))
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
    fn catalog_is_translated() {
        let cats = crate::rules::catalog(None);
        for c in cats {
            for lang in [Lang::En, Lang::Ru] {
                assert!(cat_name(lang, &c.id).is_some(), "{}", c.id);
            }
        }
        for id in [
            "recycle_bin",
            "junk_files",
            "large_files",
            "db_ms",
            "db_catalog",
            "db_community",
        ] {
            assert!(cat_name(Lang::Ru, id).is_some(), "{id}");
            assert!(!cat_desc(Lang::En, id).is_empty(), "{id}");
        }
    }
}
