//! Catalog of everything WinCleaner knows how to clean.
//!
//! A [`Category`] is a group of [`Target`]s (folders + a file matcher). Only
//! categories whose folders really exist on this machine are returned.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    System,
    Browsers,
    Apps,
    Dev,
    Drive,
    /// User-defined folder retention rules.
    Rules,
}

/// How sure WinCleaner is that deleting something is fine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Trust {
    /// Verified cleanup rule: may be deleted automatically, even in the background.
    High,
    /// Needs a look: deleted only with the user's consent.
    Medium,
    /// Protected or unknown: the app recommends keeping it and never deletes it on its own.
    Low,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Builtin,
    /// Created by the user (folder retention rule).
    Rule,
}

/// Which files inside a target root count as junk.
#[derive(Clone, Debug)]
pub enum Matcher {
    /// Every file.
    Any,
    /// File name starts with the prefix (case-insensitive).
    Prefix(&'static str),
    /// File extension is one of these (lowercase, no dot).
    Ext(&'static [&'static str]),
    /// Drive-wide junk: stray temp / dump files and thumbnail databases.
    Junk,
    /// File name matches one of the masks (`*` and `?` wildcards, case-insensitive).
    Glob(Vec<String>),
    /// Unusually big files (review-only; see [`Special::ReviewOnly`]).
    Large(u64),
}

#[derive(Clone, Debug)]
pub struct Target {
    pub root: PathBuf,
    pub matcher: Matcher,
    pub recursive: bool,
    /// Remove sub-folders left empty after cleaning (built-in caches only).
    pub prune: bool,
    /// Overrides the global "protect recent files" age for this target.
    pub min_age: Option<std::time::Duration>,
    /// Folders (normalised with `util::norm_path`) this target must not enter.
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Special {
    None,
    /// Scan and list only; individual files are deleted through the review dialog.
    ReviewOnly,
    /// The Recycle Bin of the given drive root (e.g. `C:\`).
    RecycleBin(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Category {
    pub id: String,
    pub group: Group,
    pub trust: Trust,
    pub source: Source,
    pub needs_admin: bool,
    pub special: Special,
    pub targets: Vec<Target>,
}

impl Category {
    pub fn default_enabled(&self) -> bool {
        self.trust == Trust::High && self.special != Special::ReviewOnly
    }
}

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn any(root: PathBuf) -> Target {
    Target {
        root,
        matcher: Matcher::Any,
        recursive: true,
        prune: false,
        min_age: None,
        exclude: Vec::new(),
    }
}

fn dirs_named(parent: &Path, pred: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter(|e| pred(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect()
}

/// Chromium-style profile folders (`Default`, `Profile 1`, …) under `user_data`.
fn chromium_targets(user_data: &Path) -> Vec<Target> {
    const SUB: [&str; 5] = [
        "Cache",
        "Code Cache",
        "GPUCache",
        "Service Worker\\CacheStorage",
        "DawnCache",
    ];
    let mut profiles = dirs_named(user_data, |n| n == "Default" || n.starts_with("Profile "));
    if profiles.is_empty() && user_data.join("Cache").exists() {
        profiles.push(user_data.to_path_buf()); // Opera keeps its cache right in the data dir
    }
    profiles
        .iter()
        .flat_map(|p| {
            SUB.iter()
                .map(move |s| any(p.join(s.replace('\\', std::path::MAIN_SEPARATOR_STR))))
        })
        .collect()
}

fn electron_targets(base: PathBuf) -> Vec<Target> {
    [
        "Cache",
        "Code Cache",
        "GPUCache",
        "Service Worker\\CacheStorage",
        "CachedData",
        "DawnCache",
    ]
    .iter()
    .map(|s| any(base.join(s.replace('\\', std::path::MAIN_SEPARATOR_STR))))
    .collect()
}

struct Builder(Vec<Category>);

impl Builder {
    fn add(
        &mut self,
        id: &str,
        group: Group,
        trust: Trust,
        needs_admin: bool,
        targets: Vec<Target>,
    ) {
        let mut seen = Vec::<PathBuf>::new();
        let targets: Vec<Target> = targets
            .into_iter()
            .filter(|t| t.root.exists() && !crate::retention::is_root_like(&t.root))
            .filter(|t| {
                // Several env vars (TEMP / LOCALAPPDATA\Temp) often point to one folder.
                let key = t.root.to_string_lossy().to_lowercase();
                let key = PathBuf::from(key);
                if seen.contains(&key) {
                    false
                } else {
                    seen.push(key);
                    true
                }
            })
            .collect();
        if !targets.is_empty() {
            self.0.push(Category {
                id: id.to_string(),
                group,
                trust,
                source: Source::Builtin,
                needs_admin,
                special: Special::None,
                targets,
            });
        }
    }
}

/// Parent drive of a path, e.g. `C:\` — `None` for relative or non-Windows paths.
pub fn drive_of(path: &Path) -> Option<PathBuf> {
    use std::path::Component;
    match path.components().next() {
        Some(Component::Prefix(p)) => {
            let mut s = p.as_os_str().to_os_string();
            s.push("\\");
            Some(PathBuf::from(s))
        }
        _ => None,
    }
}

/// The catalog for one drive. `drive` is a root such as `C:\`; `None` means
/// "no drive filtering" (used by tests and non-Windows hosts).
pub fn catalog(drive: Option<&Path>) -> Vec<Category> {
    use Group::*;
    use Trust::*;
    let local = env("LOCALAPPDATA");
    let roaming = env("APPDATA");
    let pdata = env("ProgramData");
    let win = env("SystemRoot").or_else(|| env("windir"));
    let sysdrive = env("SystemDrive").map(|d| PathBuf::from(format!("{}\\", d.display())));
    let home = env("USERPROFILE").or_else(dirs::home_dir);
    let l = |p: &str| local.as_ref().map(|b| b.join(p));
    let r = |p: &str| roaming.as_ref().map(|b| b.join(p));
    let w = |p: &str| win.as_ref().map(|b| b.join(p));

    let mut b = Builder(Vec::new());

    // ── System ──────────────────────────────────────────────────────────────
    let mut temps: Vec<Target> = Vec::new();
    temps.extend(env("TEMP").map(any));
    temps.extend(env("TMP").map(any));
    temps.extend(l("Temp").map(any));
    #[cfg(not(windows))]
    temps.push(any(std::env::temp_dir()));
    b.add("user_temp", System, High, false, temps);
    b.add(
        "win_temp",
        System,
        High,
        true,
        w("Temp").map(any).into_iter().collect(),
    );
    b.add(
        "wu_cache",
        System,
        High,
        true,
        w("SoftwareDistribution\\Download")
            .map(any)
            .into_iter()
            .collect(),
    );
    b.add(
        "delivery_opt",
        System,
        High,
        true,
        w("ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache")
            .map(any)
            .into_iter()
            .collect(),
    );
    let mut thumbs = Vec::new();
    if let Some(p) = l("Microsoft\\Windows\\Explorer") {
        for prefix in ["thumbcache_", "iconcache_"] {
            thumbs.push(Target {
                root: p.clone(),
                matcher: Matcher::Prefix(prefix),
                recursive: false,
                prune: false,
                min_age: None,
                exclude: Vec::new(),
            });
        }
    }
    b.add("thumbnails", System, High, false, thumbs);
    let mut wer: Vec<Target> = Vec::new();
    wer.extend(l("Microsoft\\Windows\\WER").map(any));
    wer.extend(l("CrashDumps").map(any));
    wer.extend(
        pdata
            .as_ref()
            .map(|p| any(p.join("Microsoft\\Windows\\WER"))),
    );
    b.add("error_reports", System, High, false, wer);
    let mut dumps: Vec<Target> = Vec::new();
    dumps.extend(w("Minidump").map(any));
    dumps.extend(w("LiveKernelReports").map(|p| Target {
        root: p,
        matcher: Matcher::Ext(&["dmp"]),
        recursive: true,
        prune: false,
        min_age: None,
        exclude: Vec::new(),
    }));
    dumps.extend(win.as_ref().map(|p| Target {
        root: p.clone(),
        matcher: Matcher::Prefix("MEMORY.DMP"),
        recursive: false,
        prune: false,
        min_age: None,
        exclude: Vec::new(),
    }));
    b.add("memory_dumps", System, High, true, dumps);
    let mut logs = Vec::new();
    for p in ["Logs\\CBS", "Logs\\DISM", "Panther"] {
        logs.extend(w(p).map(|p| Target {
            root: p,
            matcher: Matcher::Ext(&["log", "cab", "etl"]),
            recursive: true,
            prune: false,
            min_age: None,
            exclude: Vec::new(),
        }));
    }
    b.add("win_logs", System, High, true, logs);
    let mut shaders: Vec<Target> = Vec::new();
    for p in [
        "D3DSCache",
        "NVIDIA\\DXCache",
        "NVIDIA\\GLCache",
        "AMD\\DxCache",
        "AMD\\GLCache",
        "Intel\\ShaderCache",
    ] {
        shaders.extend(l(p).map(any));
    }
    b.add("shader_cache", System, High, false, shaders);
    b.add(
        "prefetch",
        System,
        Medium,
        true,
        w("Prefetch").map(any).into_iter().collect(),
    );
    let mut old_win = Vec::new();
    if let Some(sd) = &sysdrive {
        old_win.push(any(sd.join("Windows.old")));
        old_win.push(any(sd.join("$WINDOWS.~BT")));
    }
    b.add("windows_old", System, Medium, true, old_win);

    // ── Browsers ────────────────────────────────────────────────────────────
    for (id, rel) in [
        ("br_chrome", "Google\\Chrome\\User Data"),
        ("br_edge", "Microsoft\\Edge\\User Data"),
        ("br_brave", "BraveSoftware\\Brave-Browser\\User Data"),
        ("br_vivaldi", "Vivaldi\\User Data"),
    ] {
        let t = l(rel).map(|p| chromium_targets(&p)).unwrap_or_default();
        b.add(id, Browsers, High, false, t);
    }
    b.add(
        "br_opera",
        Browsers,
        High,
        false,
        [
            "Opera Software\\Opera Stable",
            "Opera Software\\Opera GX Stable",
        ]
        .iter()
        .filter_map(|p| l(p))
        .flat_map(|p| chromium_targets(&p))
        .collect(),
    );
    let ff = l("Mozilla\\Firefox\\Profiles")
        .map(|p| {
            dirs_named(&p, |_| true)
                .into_iter()
                .map(|d| any(d.join("cache2")))
                .collect()
        })
        .unwrap_or_default();
    b.add("br_firefox", Browsers, High, false, ff);

    // ── Apps ────────────────────────────────────────────────────────────────
    b.add(
        "app_discord",
        Apps,
        High,
        false,
        r("discord").map(electron_targets).unwrap_or_default(),
    );
    b.add(
        "app_slack",
        Apps,
        High,
        false,
        r("Slack").map(electron_targets).unwrap_or_default(),
    );
    b.add(
        "app_vscode",
        Apps,
        High,
        false,
        r("Code")
            .map(|p| {
                let mut t = electron_targets(p.clone());
                t.push(any(p.join("CachedExtensionVSIXs")));
                t
            })
            .unwrap_or_default(),
    );
    b.add(
        "app_teams",
        Apps,
        High,
        false,
        l("Packages\\MSTeams_8wekyb3d8bbwe\\LocalCache")
            .map(any)
            .into_iter()
            .collect(),
    );
    b.add(
        "app_spotify",
        Apps,
        High,
        false,
        ["Spotify\\Data", "Spotify\\Storage"]
            .iter()
            .filter_map(|p| l(p))
            .map(any)
            .collect(),
    );
    b.add(
        "app_steam",
        Apps,
        High,
        false,
        l("Steam\\htmlcache").map(any).into_iter().collect(),
    );

    // ── Developer caches ────────────────────────────────────────────────────
    let mut dev: Vec<Target> = Vec::new();
    for p in [
        "npm-cache",
        "pip\\Cache",
        "NuGet\\v3-cache",
        "Yarn\\Cache",
        "pnpm-store",
    ] {
        dev.extend(l(p).map(any));
    }
    dev.extend(
        home.as_ref()
            .map(|h| any(h.join(".cargo").join("registry").join("cache"))),
    );
    b.add("dev_caches", Dev, Medium, false, dev);

    // ── Drive-specific ──────────────────────────────────────────────────────
    let mut out = b.0;
    if let Some(d) = drive {
        out.retain(|c| {
            c.targets
                .iter()
                .any(|t| drive_of(&t.root).as_deref() == Some(d))
        });
        for c in &mut out {
            c.targets
                .retain(|t| drive_of(&t.root).as_deref() == Some(d));
        }
        let mk = |id: &str, trust, special, targets| Category {
            id: id.to_string(),
            group: Drive,
            trust,
            source: Source::Builtin,
            needs_admin: false,
            special,
            targets,
        };
        out.push(mk(
            "recycle_bin",
            High,
            Special::RecycleBin(d.to_path_buf()),
            Vec::new(),
        ));
        // Drive-wide walks must not re-count what other categories already own,
        // nor offer the quarantine's own contents for deletion.
        let mut exclude: Vec<String> = out
            .iter()
            .flat_map(|c| c.targets.iter().map(|t| crate::util::norm_path(&t.root)))
            .collect();
        exclude.push(crate::util::norm_path(
            crate::quarantine::Quarantine::default_location().root(),
        ));
        let whole = |matcher| Target {
            root: d.to_path_buf(),
            matcher,
            recursive: true,
            prune: false,
            min_age: None,
            exclude: exclude.clone(),
        };
        // Stray junk anywhere on the drive: a verified pattern, but not a verified *location*.
        out.push(mk(
            "junk_files",
            Medium,
            Special::None,
            vec![whole(Matcher::Junk)],
        ));
        out.push(mk(
            "large_files",
            Medium,
            Special::ReviewOnly,
            vec![whole(Matcher::Large(LARGE_FILE_BYTES))],
        ));
    }
    out
}

/// Files at least this big are offered for review in the drive-wide scan.
pub const LARGE_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Turns the user's retention rules into categories. Rules pointing at missing or
/// protected folders are skipped.
/// Adds the user's "always ignore" folders to every target, so they are never entered.
pub fn apply_exclusions(cats: &mut [Category], exclusions: &[String]) {
    let norm: Vec<String> = exclusions
        .iter()
        .filter(|e| !e.trim().is_empty())
        .map(|e| crate::util::norm_path(std::path::Path::new(e.trim())))
        .collect();
    if norm.is_empty() {
        return;
    }
    for c in cats {
        for t in &mut c.targets {
            t.exclude.extend(norm.iter().cloned());
        }
    }
}

pub fn rule_categories(rules: &[crate::config::RetentionRule]) -> Vec<Category> {
    rules
        .iter()
        .filter(|r| r.enabled && !r.id.is_empty())
        .filter_map(|r| {
            crate::retention::validate_rule(r)
                .ok()
                .map(|folder| (r, folder))
        })
        .map(|(r, folder)| Category {
            id: format!("rule:{}", r.id),
            group: Group::Rules,
            trust: Trust::High,
            source: Source::Rule,
            needs_admin: false,
            special: Special::None,
            targets: vec![Target {
                root: folder,
                matcher: if r.patterns.is_empty() {
                    Matcher::Any
                } else {
                    Matcher::Glob(r.patterns.clone())
                },
                recursive: r.recursive,
                prune: false,
                min_age: Some(std::time::Duration::from_secs(r.older_than_minutes() * 60)),
                exclude: Vec::new(),
            }],
        })
        .collect()
}
