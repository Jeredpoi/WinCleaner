#![cfg_attr(windows, windows_subsystem = "windows")]

use wincleaner::{config::Config, rules, scanner};

fn fmt_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

/// Temporary headless mode: `wincleaner --scan` prints what could be cleaned.
fn main() {
    let cfg = Config::load();
    let opts = scanner::Options::from_hours(cfg.min_age_hours);
    let sh = scanner::Shared::default();
    let drive = std::env::var("SystemDrive")
        .ok()
        .map(|d| std::path::PathBuf::from(format!("{d}\\")));
    let cats = rules::catalog(drive.as_deref());
    let (tx, rx) = std::sync::mpsc::channel();
    scanner::scan_all(&cats, &opts, &sh, &tx);
    drop(tx);
    let mut total = 0;
    for ev in rx {
        if let scanner::Event::Scanned { id, stats } = ev {
            println!(
                "{id:<16} {:>10}  {} files",
                fmt_bytes(stats.bytes),
                stats.files
            );
            total += stats.bytes;
        }
    }
    println!("TOTAL {}", fmt_bytes(total));
}
