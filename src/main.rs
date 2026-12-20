#![cfg_attr(windows, windows_subsystem = "windows")]

use wincleaner::{config::Config, headless, rules, scanner, util::fmt_bytes};

fn main() {
    let mut cfg = Config::load();
    match std::env::args().nth(1).as_deref() {
        Some("--startup") => headless::startup(&cfg),
        Some("--auto-clean") => {
            headless::auto_clean(&mut cfg);
        }
        Some("--remind") => headless::remind(&cfg),
        // Developer helper: print what a scan would find (all trust levels, no deletion).
        Some("--scan") => scan_report(&cfg),
        _ => {
            if let Err(e) = wincleaner::gui::run(cfg) {
                eprintln!("WinCleaner: {e}");
            }
        }
    }
}

fn scan_report(cfg: &Config) {
    let opts = scanner::Options::from_hours(cfg.min_age_hours);
    let sh = scanner::Shared::default();
    let drive = std::env::var("SystemDrive")
        .ok()
        .map(|d| std::path::PathBuf::from(format!("{d}\\")));
    let mut cats = rules::catalog(drive.as_deref());
    if cfg.intel_enabled {
        let db = wincleaner::db::Db::load();
        eprintln!(
            "knowledge bases: {} sources, {} rules",
            db.sources.len(),
            db.rule_count()
        );
        let extra = wincleaner::db::categories(&db, &cats);
        cats.extend(extra);
    }
    cats.extend(rules::rule_categories(&cfg.rules));
    let (tx, rx) = std::sync::mpsc::channel();
    scanner::scan_all(&cats, &opts, &sh, &tx);
    drop(tx);
    for ev in rx {
        if let scanner::Event::Scanned { id, stats } = ev {
            println!(
                "{id:<16} {:>10}  {} files",
                fmt_bytes(stats.bytes),
                stats.files
            );
        }
    }
}
