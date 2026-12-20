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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
    /// Always safe: pure caches / temp data. Selected by default.
    Safe,
    /// Safe but has a side effect (slower first launch, lost history…). Off by default.
    Careful,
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
}

#[derive(Clone, Debug)]
pub struct Target {
    pub root: PathBuf,
    pub matcher: Matcher,
    pub recursive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Special {
    None,
    /// The Recycle Bin of the given drive root (e.g. `C:\`).
    RecycleBin(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Category {
    pub id: &'static str,
    pub group: Group,
    pub safety: Safety,
    pub needs_admin: bool,
    pub special: Special,
    pub targets: Vec<Target>,
}

impl Category {
    pub fn default_enabled(&self) -> bool {
        self.safety == Safety::Safe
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
        id: &'static str,
        group: Group,
        safety: Safety,
        needs_admin: bool,
        targets: Vec<Target>,
    ) {
        let mut seen = Vec::<PathBuf>::new();
        let targets: Vec<Target> = targets
            .into_iter()
            .filter(|t| t.root.exists())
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
                id,
                group,
                safety,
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
    use Safety::*;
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
    b.add("user_temp", System, Safe, false, temps);
    b.add(
        "win_temp",
        System,
        Safe,
        true,
        w("Temp").map(any).into_iter().collect(),
    );
    b.add(
        "wu_cache",
        System,
        Safe,
        true,
        w("SoftwareDistribution\\Download")
            .map(any)
            .into_iter()
            .collect(),
    );
    b.add(
        "delivery_opt",
        System,
        Safe,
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
            });
        }
    }
    b.add("thumbnails", System, Safe, false, thumbs);
    let mut wer: Vec<Target> = Vec::new();
    wer.extend(l("Microsoft\\Windows\\WER").map(any));
    wer.extend(l("CrashDumps").map(any));
    wer.extend(
        pdata
            .as_ref()
            .map(|p| any(p.join("Microsoft\\Windows\\WER"))),
    );
    b.add("error_reports", System, Safe, false, wer);
    let mut dumps: Vec<Target> = Vec::new();
    dumps.extend(w("Minidump").map(any));
    dumps.extend(w("LiveKernelReports").map(|p| Target {
        root: p,
        matcher: Matcher::Ext(&["dmp"]),
        recursive: true,
    }));
    dumps.extend(win.as_ref().map(|p| Target {
        root: p.clone(),
        matcher: Matcher::Prefix("MEMORY.DMP"),
        recursive: false,
    }));
    b.add("memory_dumps", System, Safe, true, dumps);
    let mut logs = Vec::new();
    for p in ["Logs\\CBS", "Logs\\DISM", "Panther"] {
        logs.extend(w(p).map(|p| Target {
            root: p,
            matcher: Matcher::Ext(&["log", "cab", "etl"]),
            recursive: true,
        }));
    }
    b.add("win_logs", System, Safe, true, logs);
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
    b.add("shader_cache", System, Safe, false, shaders);
    b.add(
        "prefetch",
        System,
        Careful,
        true,
        w("Prefetch").map(any).into_iter().collect(),
    );
    let mut old_win = Vec::new();
    if let Some(sd) = &sysdrive {
        old_win.push(any(sd.join("Windows.old")));
        old_win.push(any(sd.join("$WINDOWS.~BT")));
    }
    b.add("windows_old", System, Careful, true, old_win);

    // ── Browsers ────────────────────────────────────────────────────────────
    for (id, rel) in [
        ("br_chrome", "Google\\Chrome\\User Data"),
        ("br_edge", "Microsoft\\Edge\\User Data"),
        ("br_brave", "BraveSoftware\\Brave-Browser\\User Data"),
        ("br_vivaldi", "Vivaldi\\User Data"),
    ] {
        let t = l(rel).map(|p| chromium_targets(&p)).unwrap_or_default();
        b.add(id, Browsers, Safe, false, t);
    }
    b.add(
        "br_opera",
        Browsers,
        Safe,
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
    b.add("br_firefox", Browsers, Safe, false, ff);

    // ── Apps ────────────────────────────────────────────────────────────────
    b.add(
        "app_discord",
        Apps,
        Safe,
        false,
        r("discord").map(electron_targets).unwrap_or_default(),
    );
    b.add(
        "app_slack",
        Apps,
        Safe,
        false,
        r("Slack").map(electron_targets).unwrap_or_default(),
    );
    b.add(
        "app_vscode",
        Apps,
        Safe,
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
        Safe,
        false,
        l("Packages\\MSTeams_8wekyb3d8bbwe\\LocalCache")
            .map(any)
            .into_iter()
            .collect(),
    );
    b.add(
        "app_spotify",
        Apps,
        Safe,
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
        Safe,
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
    b.add("dev_caches", Dev, Careful, false, dev);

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
        out.push(Category {
            id: "recycle_bin",
            group: Drive,
            safety: Safe,
            needs_admin: false,
            special: Special::RecycleBin(d.to_path_buf()),
            targets: Vec::new(),
        });
        out.push(Category {
            id: "junk_files",
            group: Drive,
            safety: Safe,
            needs_admin: false,
            special: Special::None,
            targets: vec![Target {
                root: d.to_path_buf(),
                matcher: Matcher::Junk,
                recursive: true,
            }],
        });
    }
    out
}
