//! Background modes started by Windows (autostart / Task Scheduler). No window,
//! no resident process: do the job, notify, exit.

use crate::config::{Config, HistDetail, Lang};
use crate::quarantine::Quarantine;
use crate::rules::{self, Category, Special, Trust};
use crate::scanner::{self, CleanStats, Disposer, Event, Options, Shared, Stats};
use crate::{sys, util::fmt_bytes};
use std::path::PathBuf;

/// What background modes may touch: enabled, High-trust categories and the user's
/// folder rules. Medium/Low trust needs the user, so it is never part of this.
pub fn auto_categories(cfg: &Config) -> Vec<Category> {
    let drive = std::env::var("SystemDrive")
        .ok()
        .map(|d| PathBuf::from(format!("{d}\\")));
    auto_categories_on(cfg, drive.as_deref())
}

/// [`auto_categories`] for an explicit system drive (tests).
pub fn auto_categories_on(cfg: &Config, drive: Option<&std::path::Path>) -> Vec<Category> {
    let elevated = sys::is_elevated();
    // The Recycle Bin is never emptied unattended: that is irreversible and the user may
    // be keeping files there on purpose. Review-only categories are not cleaned anyway.
    let plain = |c: &Category| matches!(c.special, Special::None);
    let mut cats: Vec<Category> = rules::catalog(drive)
        .into_iter()
        .filter(|c| {
            plain(c) && c.trust == Trust::High && cfg.is_enabled(c) && (elevated || !c.needs_admin)
        })
        .collect();
    if cfg.intel_enabled {
        // The OS vendor's own cleanup list (High trust). Community-database categories need
        // consent, so they are never part of unattended runs.
        let extra = crate::db::categories(&crate::db::Db::load(), &cats);
        cats.extend(extra.into_iter().filter(|c| {
            plain(c) && c.trust == Trust::High && cfg.is_enabled(c) && (elevated || !c.needs_admin)
        }));
    }
    // Only rules the user marked "delete automatically" *and* confirmed run unattended.
    let silent: Vec<_> = cfg
        .rules
        .iter()
        .filter(|r| r.silent && crate::retention::validate_silent(r).is_ok())
        .cloned()
        .collect();
    cats.extend(rules::rule_categories(&silent));
    rules::apply_exclusions(&mut cats, &cfg.exclusions);
    cats
}

fn scan_total(cats: &[Category], cfg: &Config) -> Stats {
    let opts = Options::from_hours(cfg.min_age_hours);
    let sh = Shared::default();
    let (tx, rx) = std::sync::mpsc::channel();
    scanner::scan_all(cats, &opts, &sh, &tx);
    drop(tx);
    rx.into_iter().fold(Stats::default(), |acc, ev| match ev {
        Event::Scanned { stats, .. } => Stats {
            bytes: acc.bytes + stats.bytes,
            files: acc.files + stats.files,
        },
        Event::Cleaned { .. } => acc,
    })
}

fn msg(lang: Lang, key: &str, size: &str) -> (String, String) {
    let ru = lang == Lang::Ru;
    match key {
        "found" => (
            if ru {
                "WinCleaner нашёл мусор"
            } else {
                "WinCleaner found junk"
            }
            .into(),
            if ru {
                format!("{size} можно безопасно удалить. Откройте WinCleaner, чтобы очистить.")
            } else {
                format!("{size} can be safely removed. Open WinCleaner to clean it.")
            },
        ),
        "cleaned" => (
            if ru {
                "Автоочистка завершена"
            } else {
                "Automatic cleaning done"
            }
            .into(),
            if ru {
                format!("Освобождено {size}.")
            } else {
                format!("Freed {size}.")
            },
        ),
        _ => (
            if ru {
                "Пора почистить компьютер"
            } else {
                "Time to clean your PC"
            }
            .into(),
            if ru {
                "Откройте WinCleaner и освободите место."
            } else {
                "Open WinCleaner and free some space."
            }
            .into(),
        ),
    }
}

/// Right after sign-in: scan quietly, then say how much can be removed safely.
pub fn startup(cfg: &Config) {
    if !cfg.startup_scan {
        return;
    }
    std::thread::sleep(std::time::Duration::from_secs(25)); // let the desktop settle first
    if cfg.intel_enabled {
        crate::catalog::refresh(Config::now_unix());
    }
    let total = scan_total(&auto_categories(cfg), cfg);
    if cfg.startup_notify && total.bytes >= u64::from(cfg.notify_threshold_mb) * 1024 * 1024 {
        let (t, b) = msg(cfg.lang, "found", &fmt_bytes(total.bytes));
        sys::notify(&t, &b);
    }
}

/// Scheduled silent cleaning.
pub fn auto_clean(cfg: &mut Config) -> CleanStats {
    let cats = auto_categories(cfg);
    let opts = Options::from_hours(cfg.min_age_hours);
    let sh = Shared::default();
    let started = Config::now_unix();
    let timer = std::time::Instant::now();
    let disp = Disposer::new(cfg.quarantine);
    let (tx, rx) = std::sync::mpsc::channel();
    scanner::clean_all(&cats, &opts, &sh, &disp, &tx);
    disp.finish();
    drop(tx);
    let mut per_cat: Vec<(String, CleanStats)> = Vec::new();
    let total = rx
        .into_iter()
        .fold(CleanStats::default(), |acc, ev| match ev {
            Event::Cleaned { id, stats } => {
                per_cat.push((id, stats));
                acc.merge(stats)
            }
            Event::Scanned { .. } => acc,
        });
    // Batches left by the old own-quarantine mode still expire.
    Quarantine::default_location().purge_older_than(cfg.quarantine_days);
    let drive = std::env::var("SystemDrive").unwrap_or_default();
    let detail = HistDetail::build(
        &cats,
        &per_cat,
        &drive,
        timer.elapsed().as_millis() as u64,
        &cfg.rules,
    );
    // Re-read the config before saving: the window may have changed settings meanwhile,
    // and writing our stale copy back would silently undo them.
    let mut fresh = Config::load();
    fresh.last_clean_unix = Config::now_unix();
    fresh.total_freed_bytes += total.freed;
    fresh.record_detailed("auto", started, &total, detail);
    fresh.save();
    *cfg = fresh;
    if total.freed > 0 {
        let (t, b) = msg(cfg.lang, "cleaned", &fmt_bytes(total.freed));
        sys::notify(&t, &b);
    }
    total
}

pub fn remind(cfg: &Config) {
    let (t, b) = msg(cfg.lang, "remind", "");
    sys::notify(&t, &b);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RetentionRule;
    use crate::rules::Source;

    /// Unattended runs may only touch High-trust built-ins and rules marked "silent".
    #[test]
    fn unattended_runs_never_touch_medium_or_low_trust() {
        let mut cfg = Config {
            intel_enabled: false,
            ..Config::default()
        };
        for (i, silent) in [false, true].into_iter().enumerate() {
            let folder = std::env::temp_dir().join(format!("wc-headless-rule-{i}"));
            std::fs::create_dir_all(&folder).unwrap();
            cfg.rules.push(RetentionRule {
                id: format!("t{i}"),
                folder,
                silent,
                ..RetentionRule::default()
            });
        }
        // enable everything the user could possibly have switched on
        for c in rules::catalog(None) {
            cfg.categories.insert(c.id.clone(), true);
        }
        cfg.rules[1].silent_confirmed = true;
        cfg.rules.push(RetentionRule {
            id: "t2".into(),
            folder: std::env::temp_dir(),
            silent: true,
            ..RetentionRule::default()
        });
        let cats = auto_categories_on(&cfg, Some(std::path::Path::new("C:\\")));
        assert!(!cats.is_empty());
        for c in &cats {
            assert!(matches!(c.special, Special::None), "{} is special", c.id);
        }
        assert!(
            rules::catalog(Some(std::path::Path::new("C:\\")))
                .iter()
                .any(|c| matches!(c.special, Special::RecycleBin(_))),
            "the catalog does have a Recycle Bin category to exclude"
        );
        for c in &cats {
            match c.source {
                Source::Builtin => assert_eq!(c.trust, Trust::High, "{} is not High trust", c.id),
                Source::Rule => {
                    assert_eq!(c.id, "rule:t1", "only the confirmed silent rule may run")
                }
            }
        }
        assert!(
            cats.iter().any(|c| c.id == "rule:t1"),
            "the silent rule runs"
        );
        for i in 0..2 {
            let _ =
                std::fs::remove_dir_all(std::env::temp_dir().join(format!("wc-headless-rule-{i}")));
        }
    }
}
