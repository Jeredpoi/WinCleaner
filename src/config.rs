//! User settings, stored as JSON in `%APPDATA%\WinCleaner\config.json`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    Ru,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Minutes,
    Hours,
    Days,
}

impl Unit {
    pub fn minutes(self) -> u64 {
        match self {
            Unit::Minutes => 1,
            Unit::Hours => 60,
            Unit::Days => 60 * 24,
        }
    }
}

/// One category's share of a cleaning, for the journal detail.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistCat {
    pub id: String,
    pub title: String,
    /// `high`, `medium` or `low`.
    pub trust: String,
    pub bytes: u64,
    pub files: u64,
}

/// What the cleaning pipeline knows beyond the totals. Optional: callers that only have
/// [`crate::scanner::CleanStats`] use [`Config::record`] and the detail stays empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistDetail {
    /// Drive root the scan ran on, e.g. `C:`.
    pub drive: String,
    pub duration_ms: u64,
    pub cats: Vec<HistCat>,
}

impl HistDetail {
    /// Builds the detail from what the cleaning pipeline has: the categories that were
    /// cleaned, the per-category `Event::Cleaned` stats (`id`, stats), the drive (`C:`)
    /// and how long it took. Folder rules are titled with the rule's own name.
    pub fn build(
        cats: &[crate::rules::Category],
        per_cat: &[(String, crate::scanner::CleanStats)],
        drive: &str,
        duration_ms: u64,
        rules: &[RetentionRule],
    ) -> Self {
        let cats = per_cat
            .iter()
            .filter(|(_, s)| s.deleted > 0)
            .map(|(id, s)| {
                let trust = cats
                    .iter()
                    .find(|c| &c.id == id)
                    .map_or("high", |c| match c.trust {
                        crate::rules::Trust::High => "high",
                        crate::rules::Trust::Medium => "medium",
                        crate::rules::Trust::Low => "low",
                    });
                let title = id
                    .strip_prefix("rule:")
                    .and_then(|rid| rules.iter().find(|r| r.id == rid))
                    .map(|r| {
                        if r.name.is_empty() {
                            r.folder.display().to_string()
                        } else {
                            r.name.clone()
                        }
                    })
                    .unwrap_or_default();
                HistCat {
                    id: id.clone(),
                    title,
                    trust: trust.to_owned(),
                    bytes: s.freed,
                    files: s.deleted,
                }
            })
            .collect();
        Self {
            drive: drive.trim_end_matches(['\\', '/']).to_owned(),
            duration_ms,
            cats,
        }
    }
}

/// One finished cleaning, for the journal. New fields are optional on disk, so
/// journals written by older versions still load.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryItem {
    pub unix: u64,
    /// `manual`, `auto` or `rule`.
    pub source: String,
    pub freed: u64,
    pub files: u64,
    /// Files that were restorable afterwards: moved to the Recycle Bin (or, in journals
    /// written before the Recycle Bin mode existed, to WinCleaner's own quarantine).
    pub quarantined: u64,
    /// `recycle`, `permanent` or `mixed`; empty in journals from before this field existed.
    pub mode: String,
    pub drive: String,
    pub duration_ms: u64,
    /// Largest categories first (at most [`MAX_HIST_CATS`]).
    pub cats: Vec<HistCat>,
    /// Files that could not be removed (in use, no permission…).
    pub errors: u64,
    /// Id of the old own-quarantine batch this cleaning created, if any.
    pub batch_id: String,
}

/// Categories kept per journal entry.
pub const MAX_HIST_CATS: usize = 20;

impl HistoryItem {
    /// Entry written by the old own-quarantine mode (restorable from a quarantine batch).
    pub fn is_legacy_quarantine(&self) -> bool {
        self.mode.is_empty() && self.quarantined > 0
    }
}

/// Window theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

/// What happens to files WinCleaner removes.
///
/// The type keeps its historical name; in the interface it is the "deletion mode":
/// Recycle Bin (default) or permanent. Journals from the old quarantine era load too
/// (`All` and `MediumAndRules` both mean "Recycle Bin" now).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuarantinePolicy {
    /// Delete permanently, always.
    Off,
    /// Move to the Recycle Bin, so the user can bring files back from Explorer.
    /// Regenerable built-in caches (High trust: temp files, browser caches…) are erased
    /// at once, because filling the Bin with them would not free any space.
    #[serde(alias = "All")]
    MediumAndRules,
}

impl QuarantinePolicy {
    /// `true` for the Recycle Bin mode.
    pub fn is_recycle(self) -> bool {
        self == QuarantinePolicy::MediumAndRules
    }
}

/// "Delete files in `folder` older than N" — a user-defined retention rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionRule {
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
    pub older_than: u32,
    pub unit: Unit,
    /// File masks such as `*.mp4`; empty means every file.
    pub patterns: Vec<String>,
    pub recursive: bool,
    pub enabled: bool,
    /// Delete in the background without asking (to the Recycle Bin, or for good in permanent
    /// mode). Otherwise the rule only
    /// shows its findings in the results and waits for the user.
    pub silent: bool,
    /// The user confirmed that this rule may delete without asking. Without it a
    /// "delete automatically" rule behaves like "ask first".
    pub silent_confirmed: bool,
}

impl Default for RetentionRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            folder: PathBuf::new(),
            older_than: 3,
            unit: Unit::Days,
            patterns: Vec::new(),
            recursive: true,
            enabled: true,
            silent: false,
            silent_confirmed: false,
        }
    }
}

impl RetentionRule {
    pub fn older_than_minutes(&self) -> u64 {
        u64::from(self.older_than) * self.unit.minutes()
    }
}

/// "Every N minutes/hours/days".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub enabled: bool,
    pub every: u32,
    pub unit: Unit,
}

impl Schedule {
    pub fn total_minutes(&self) -> u64 {
        u64::from(self.every.max(1)) * self.unit.minutes()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub lang: Lang,
    /// Index into the accent palette.
    pub accent: usize,
    /// Never touch files modified within this many hours (protects files in use).
    pub min_age_hours: u32,
    /// Per-category on/off overrides (default is the category's own default).
    pub categories: BTreeMap<String, bool>,
    /// Register WinCleaner in Windows startup.
    pub run_at_startup: bool,
    /// Scan the system silently right after logging in.
    pub startup_scan: bool,
    /// Show a notification with the result of that scan.
    pub startup_notify: bool,
    /// Don't notify if less than this much junk was found.
    pub notify_threshold_mb: u32,
    /// Clean automatically in the background.
    pub auto_clean: Schedule,
    /// Remind me to clean.
    pub reminder: Schedule,
    pub last_clean_unix: u64,
    pub total_freed_bytes: u64,
    /// Deletion mode (Recycle Bin or permanent), for manual cleaning, rules and auto-clean.
    pub quarantine: QuarantinePolicy,
    /// Legacy: batches in WinCleaner's old quarantine are purged after this many days.
    pub quarantine_days: u32,
    pub rules: Vec<RetentionRule>,
    /// Use the knowledge bases (bundled rules, Microsoft Disk Cleanup, optional Winapp2).
    /// Everything is matched locally; nothing is sent anywhere.
    #[serde(alias = "cloud_enabled")]
    pub intel_enabled: bool,
    pub theme: ThemeMode,
    /// The first-run walkthrough has been completed (or skipped).
    pub onboarded: bool,
    /// Folders the scanner never enters ("always ignore").
    pub exclusions: Vec<String>,
    pub history: Vec<HistoryItem>,
    /// Result of the last scan, shown on the start screen.
    pub last_scan_unix: u64,
    pub last_found_bytes: u64,
    pub last_freed_bytes: u64,
    /// Bytes found per group (`System`, `Browsers`…) in the last scan.
    pub group_sizes: BTreeMap<String, u64>,
    /// Look for a newer release on GitHub when the app starts.
    pub update_check: bool,
    pub last_update_check_unix: u64,
    /// The first-run guided tour over the real UI has been seen (or skipped).
    pub tour_done: bool,
    /// The "how to read the levels" hint above the first results has been dismissed.
    pub legend_seen: bool,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            enabled: false,
            every: 1,
            unit: Unit::Days,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: crate::sys::system_language(),
            accent: 0,
            min_age_hours: 1,
            categories: BTreeMap::new(),
            run_at_startup: false,
            startup_scan: true,
            startup_notify: true,
            notify_threshold_mb: 100,
            auto_clean: Schedule {
                enabled: false,
                every: 6,
                unit: Unit::Hours,
            },
            reminder: Schedule {
                enabled: false,
                every: 3,
                unit: Unit::Days,
            },
            last_clean_unix: 0,
            total_freed_bytes: 0,
            quarantine: QuarantinePolicy::MediumAndRules,
            quarantine_days: 7,
            rules: Vec::new(),
            intel_enabled: true,
            theme: ThemeMode::Dark,
            onboarded: false,
            exclusions: Vec::new(),
            history: Vec::new(),
            last_scan_unix: 0,
            last_found_bytes: 0,
            last_freed_bytes: 0,
            group_sizes: BTreeMap::new(),
            update_check: true,
            last_update_check_unix: 0,
            tour_done: false,
            legend_seen: false,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("WinCleaner")
            .join("config.json")
    }

    /// Loads the config; a missing or broken file silently yields defaults.
    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    pub fn is_enabled(&self, cat: &crate::rules::Category) -> bool {
        self.categories
            .get(&cat.id)
            .copied()
            .unwrap_or_else(|| cat.default_enabled())
    }

    /// Adds a journal line without per-category detail (keeps the last 100).
    pub fn record(&mut self, source: &str, unix: u64, s: &crate::scanner::CleanStats) {
        self.record_detailed(source, unix, s, HistDetail::default());
    }

    /// Adds a journal line with drive, duration and the per-category breakdown.
    pub fn record_detailed(
        &mut self,
        source: &str,
        unix: u64,
        s: &crate::scanner::CleanStats,
        mut detail: HistDetail,
    ) {
        if s.deleted == 0 {
            return;
        }
        detail.cats.retain(|c| c.files > 0 || c.bytes > 0);
        detail.cats.sort_by_key(|c| std::cmp::Reverse(c.bytes));
        detail.cats.truncate(MAX_HIST_CATS);
        let mode = if s.quarantined == 0 {
            "permanent"
        } else if s.quarantined >= s.deleted {
            "recycle"
        } else {
            "mixed"
        };
        self.history.push(HistoryItem {
            unix,
            source: source.to_owned(),
            freed: s.freed,
            files: s.deleted,
            quarantined: s.quarantined,
            mode: mode.to_owned(),
            drive: detail.drive,
            duration_ms: detail.duration_ms,
            cats: detail.cats,
            errors: s.failed,
            batch_id: String::new(),
        });
        let n = self.history.len();
        if n > 100 {
            self.history.drain(..n - 100);
        }
    }

    pub fn now_unix() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}
