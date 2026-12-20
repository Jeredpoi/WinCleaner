//! Parallel scanner and cleaner.
//!
//! Scanning and cleaning share one directory walk ([`walk`]) so that what the
//! user sees in the scan is exactly what gets deleted.

use crate::config::QuarantinePolicy;
use crate::quarantine::Quarantine;
use crate::rules::{Category, Matcher, Source, Special, Target, Trust};
use crate::util::glob_match;
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub bytes: u64,
    pub files: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CleanStats {
    pub freed: u64,
    pub deleted: u64,
    /// Files that could not be removed (in use, no permission…).
    pub failed: u64,
    /// Of `deleted`, how many went to quarantine instead of being erased.
    pub quarantined: u64,
}

impl CleanStats {
    pub fn merge(self, o: CleanStats) -> CleanStats {
        CleanStats {
            freed: self.freed + o.freed,
            deleted: self.deleted + o.deleted,
            failed: self.failed + o.failed,
            quarantined: self.quarantined + o.quarantined,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Files modified more recently than this are left alone.
    pub min_age: Duration,
}

impl Options {
    pub fn from_hours(h: u32) -> Self {
        Self {
            min_age: Duration::from_secs(u64::from(h) * 3600),
        }
    }
}

/// Live counters shared with the UI.
#[derive(Default)]
pub struct Shared {
    pub bytes: AtomicU64,
    pub files: AtomicU64,
    pub cancel: AtomicBool,
    /// The folder being read right now (sampled by the UI; updated every few dozen entries).
    pub current: std::sync::Mutex<String>,
}

impl Shared {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    /// The folder the walkers touched last (empty before the first sample).
    pub fn current_dir(&self) -> String {
        self.current.lock().map(|c| c.clone()).unwrap_or_default()
    }
    fn set_current(&self, p: &Path) {
        if let Ok(mut c) = self.current.try_lock() {
            c.clear();
            c.push_str(&p.display().to_string());
        }
    }
    pub fn totals(&self) -> Stats {
        Stats {
            bytes: self.bytes.load(Relaxed),
            files: self.files.load(Relaxed),
        }
    }
}

#[derive(Debug)]
pub enum Event {
    Scanned { id: String, stats: Stats },
    Cleaned { id: String, stats: CleanStats },
}

/// Moves one file to the Recycle Bin; `false` leaves it untouched.
type Recycler = Box<dyn Fn(&Path) -> bool + Send + Sync>;

/// Decides between erasing a file and sending it to the Recycle Bin.
pub struct Disposer {
    policy: QuarantinePolicy,
    recycler: Recycler,
}

impl Disposer {
    pub fn new(policy: QuarantinePolicy) -> Self {
        Self {
            policy,
            recycler: Box::new(crate::sys::recycle),
        }
    }

    /// Same as [`Disposer::new`]. The quarantine argument is kept for older call sites:
    /// the own quarantine is gone, restorable deletions go to the Recycle Bin now.
    pub fn with_quarantine(policy: QuarantinePolicy, _q: &Quarantine) -> Self {
        Self::new(policy)
    }

    /// A disposer with its own "recycle" action (tests use a temp folder).
    pub fn with_recycler(
        policy: QuarantinePolicy,
        recycler: impl Fn(&Path) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            policy,
            recycler: Box::new(recycler),
        }
    }

    /// Should files of this category go to the Recycle Bin (instead of being erased)?
    /// Regenerable built-in caches never do: they would only fill the Bin.
    pub fn wants_recycle(&self, trust: Trust, source: Source) -> bool {
        self.policy.is_recycle() && (trust != Trust::High || source == Source::Rule)
    }

    /// Old name of [`Disposer::wants_recycle`].
    pub fn wants_quarantine(&self, trust: Trust, source: Source) -> bool {
        self.wants_recycle(trust, source)
    }

    /// `Some(true)` = sent to the Recycle Bin, `Some(false)` = erased, `None` = failed.
    /// A failed Recycle Bin move never falls back to permanent deletion.
    fn dispose(&self, path: &Path, _size: u64, recycle: bool) -> Option<bool> {
        if recycle {
            if !self.policy.is_recycle() {
                return None;
            }
            return (self.recycler)(path).then_some(true);
        }
        remove_file(path).then_some(false)
    }

    pub fn finish(self) {}
}

const JUNK_EXT: &[&str] = &["tmp", "temp", "chk", "dmp", "gid"];
const JUNK_NAMES: &[&str] = &["thumbs.db", "ehthumbs.db"];
/// Top-level folders a drive-wide scan never enters.
const SKIP_TOP: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "windowsapps",
    "recovery",
    "$windows.~bt",
];
/// Folders skipped at any depth: version control, dependencies, game libraries and
/// cloud-sync folders (deleting there would also delete the cloud copy).
const SKIP_ANY: &[&str] = &[
    ".git",
    "node_modules",
    ".svn",
    "steamapps",
    "epic games",
    "mega",
];
const SKIP_PREFIX: &[&str] = &[
    "onedrive",
    "dropbox",
    "google drive",
    "icloud",
    "yandex.disk",
    "mega",
];

/// `true` for folder names a drive-wide walk must never enter.
pub fn is_skipped_dir(name: &str) -> bool {
    let n = name.to_lowercase();
    SKIP_ANY.contains(&n.as_str()) || SKIP_PREFIX.iter().any(|p| n.starts_with(p))
}

fn is_junk(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    JUNK_NAMES.contains(&name.as_str())
        || path
            .extension()
            .is_some_and(|e| JUNK_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn matches(m: &Matcher, path: &Path, len: u64) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match m {
        Matcher::Any => true,
        Matcher::Prefix(p) => name.starts_with(&p.to_lowercase()),
        Matcher::Ext(exts) => path
            .extension()
            .is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x))),
        Matcher::Junk => is_junk(path),
        Matcher::Glob(patterns) => patterns.iter().any(|p| glob_match(p, &name)),
        Matcher::Large(min) => len >= *min,
    }
}

/// `true` for files whose data lives in the cloud (offline / recall-on-access attributes).
#[cfg(windows)]
fn is_cloud_placeholder(meta: &walkdir::Metadata) -> bool {
    use walkdir::os::windows::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn is_cloud_placeholder(_: &walkdir::Metadata) -> bool {
    false
}

/// Windows: the newer of modified/created. Elsewhere (development builds) just modified.
#[cfg(windows)]
fn newest_stamp(meta: &walkdir::Metadata) -> Option<SystemTime> {
    match (meta.modified().ok(), meta.created().ok()) {
        (Some(m), Some(c)) => Some(m.max(c)),
        (m, c) => m.or(c),
    }
}

#[cfg(not(windows))]
fn newest_stamp(meta: &walkdir::Metadata) -> Option<SystemTime> {
    meta.modified().ok()
}

fn age_ok(modified: Option<SystemTime>, min_age: Duration) -> bool {
    if min_age.is_zero() {
        return true;
    }
    match modified.and_then(|m| SystemTime::now().duration_since(m).ok()) {
        Some(age) => age >= min_age,
        None => true, // timestamp in the future / unknown: not "recent use"
    }
}

/// The single directory walker. Calls `visit(path, len, old_enough)` for every regular
/// file. Symlinks and junctions are never followed (not even the root), and the
/// target's `exclude` folders (covered by other categories, quarantine…) are skipped.
fn walk_raw(
    t: &Target,
    min_age: Duration,
    sh: &Shared,
    modified_only: bool,
    mut visit: impl FnMut(&Path, u64, bool),
) {
    // A root that is itself excluded, or sits inside an excluded folder, is not walked at all.
    if !t.exclude.is_empty() {
        let root = crate::util::norm_path(&t.root);
        if t.exclude
            .iter()
            .any(|x| root == *x || root.starts_with(&format!("{x}/")))
        {
            return;
        }
    }
    let mut wd = WalkDir::new(&t.root)
        .follow_links(false)
        .follow_root_links(false);
    if !t.recursive {
        wd = wd.max_depth(1);
    }
    let drive_wide = matches!(t.matcher, Matcher::Junk | Matcher::Large(_));
    let iter = wd.into_iter().filter_entry(|e| {
        if !e.file_type().is_dir() || e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if drive_wide
            && (is_skipped_dir(&name) || (e.depth() == 1 && SKIP_TOP.contains(&name.as_str())))
        {
            return false;
        }
        if t.exclude.is_empty() {
            return true;
        }
        let p = crate::util::norm_path(e.path());
        !t.exclude
            .iter()
            .any(|x| p == *x || p.starts_with(&format!("{x}/")))
    });
    for (i, entry) in iter.flatten().enumerate() {
        if i % 256 == 0 && sh.cancelled() {
            return;
        }
        if i % 48 == 0 {
            sh.set_current(entry.path().parent().unwrap_or(entry.path()));
        }
        if !entry.file_type().is_file() {
            continue;
        }
        // "Always ignore" can name a single file.
        if !t.exclude.is_empty() {
            let n = crate::util::norm_path(entry.path());
            if t.exclude.contains(&n) {
                continue;
            }
        }
        if let Ok(meta) = entry.metadata() {
            // Cloud placeholders (OneDrive "files on demand") are not on this disk, and
            // touching them would download or delete the cloud copy.
            if is_cloud_placeholder(&meta) {
                continue;
            }
            // Explicit retention rules are about the file's modification age. Using the
            // creation time here would make a copied/renamed old file look newly created
            // on Windows and prevent the rule from matching it.
            let stamp = if modified_only {
                meta.modified().ok()
            } else {
                // A copied or moved file keeps its old modification time, so the newer of
                // modified/created decides how "old" it really is for global protection.
                newest_stamp(&meta)
            };
            visit(entry.path(), meta.len(), age_ok(stamp, min_age));
        }
    }
}

/// Calls `f` for every file of `target` that matches its matcher and is old enough.
fn walk(target: &Target, opts: &Options, sh: &Shared, mut f: impl FnMut(&Path, u64)) {
    let min_age = target.min_age.unwrap_or(opts.min_age);
    walk_raw(
        target,
        min_age,
        sh,
        target.min_age.is_some(),
        |p, len, old| {
            if old && matches(&target.matcher, p, len) {
                f(p, len);
            }
        },
    );
}

pub fn scan_target(t: &Target, opts: &Options, sh: &Shared) -> Stats {
    let mut s = Stats::default();
    walk(t, opts, sh, |_, len| {
        s.bytes += len;
        s.files += 1;
        sh.bytes.fetch_add(len, Relaxed);
        sh.files.fetch_add(1, Relaxed);
    });
    s
}

/// One walk of a whole drive that answers both "stray junk" and "large files".
/// Walking a big drive twice would double the time spent on the slowest step.
pub fn scan_sweep(junk: &Target, large: &Target, opts: &Options, sh: &Shared) -> (Stats, Stats) {
    let (mut j, mut l) = (Stats::default(), Stats::default());
    let min = if let Matcher::Large(m) = large.matcher {
        m
    } else {
        u64::MAX
    };
    let min_age = junk.min_age.unwrap_or(opts.min_age);
    // The union of both exclusion lists is applied: files skipped by either are skipped.
    let mut merged = junk.clone();
    merged.exclude.extend(large.exclude.iter().cloned());
    walk_raw(&merged, min_age, sh, false, |p, len, old| {
        if !old {
            return;
        }
        // The live counters tick while the walk runs, not only when it ends.
        if is_junk(p) {
            j.bytes += len;
            j.files += 1;
            sh.bytes.fetch_add(len, Relaxed);
            sh.files.fetch_add(1, Relaxed);
        } else if len >= min {
            l.bytes += len;
            l.files += 1;
            sh.bytes.fetch_add(len, Relaxed);
            sh.files.fetch_add(1, Relaxed);
        }
    });
    (j, l)
}

fn remove_file(path: &Path) -> bool {
    if fs::remove_file(path).is_ok() {
        return true;
    }
    // Read-only files: drop the attribute and retry.
    if let Ok(meta) = fs::metadata(path) {
        let mut perm = meta.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            if fs::set_permissions(path, perm).is_ok() {
                return fs::remove_file(path).is_ok();
            }
        }
    }
    false
}

pub fn clean_target(
    t: &Target,
    opts: &Options,
    sh: &Shared,
    disp: &Disposer,
    quarantine: bool,
) -> CleanStats {
    let mut s = CleanStats::default();
    walk(t, opts, sh, |p, len| {
        match disp.dispose(p, len, quarantine) {
            Some(q) => {
                s.freed += len;
                s.deleted += 1;
                s.quarantined += u64::from(q);
                sh.bytes.fetch_add(len, Relaxed);
                sh.files.fetch_add(1, Relaxed);
            }
            None => s.failed += 1,
        }
    });
    // Tidy up folders that became empty (never the root itself).
    if t.prune && matches!(t.matcher, Matcher::Any) && t.recursive && !sh.cancelled() {
        for e in WalkDir::new(&t.root)
            .contents_first(true)
            .min_depth(1)
            .into_iter()
            .flatten()
        {
            if e.file_type().is_dir() {
                let _ = fs::remove_dir(e.path()); // fails harmlessly if not empty
            }
        }
    }
    s
}

pub fn scan_category(c: &Category, opts: &Options, sh: &Shared) -> Stats {
    if let Special::RecycleBin(root) = &c.special {
        let b = crate::sys::recycle_bin_size(root);
        sh.bytes.fetch_add(b.bytes, Relaxed);
        sh.files.fetch_add(b.files, Relaxed);
        return b;
    }
    c.targets
        .par_iter()
        .map(|t| scan_target(t, opts, sh))
        .reduce(Stats::default, |a, b| Stats {
            bytes: a.bytes + b.bytes,
            files: a.files + b.files,
        })
}

/// Cleans one category. Review-only categories are never cleaned wholesale.
pub fn clean_category(c: &Category, opts: &Options, sh: &Shared, disp: &Disposer) -> CleanStats {
    match &c.special {
        Special::ReviewOnly => return CleanStats::default(),
        Special::RecycleBin(root) => {
            let before = crate::sys::recycle_bin_size(root);
            let ok = crate::sys::empty_recycle_bin(root);
            let freed = if ok { before.bytes } else { 0 };
            sh.bytes.fetch_add(freed, Relaxed);
            return CleanStats {
                freed,
                deleted: if ok { before.files } else { 0 },
                failed: u64::from(!ok && before.files > 0),
                quarantined: 0,
            };
        }
        Special::None => {}
    }
    let q = disp.wants_quarantine(c.trust, c.source);
    c.targets
        .par_iter()
        .map(|t| clean_target(t, opts, sh, disp, q))
        .reduce(CleanStats::default, CleanStats::merge)
}

/// A drive-wide "junk" + "large files" pair that can share a single walk.
fn sweep_pair(cats: &[Category]) -> Option<(usize, usize)> {
    let j = cats
        .iter()
        .position(|c| matches!(c.targets.first().map(|t| &t.matcher), Some(Matcher::Junk)))?;
    let l = cats.iter().position(|c| {
        matches!(
            c.targets.first().map(|t| &t.matcher),
            Some(Matcher::Large(_))
        )
    })?;
    (cats[j].targets.len() == 1
        && cats[l].targets.len() == 1
        && cats[j].targets[0].root == cats[l].targets[0].root)
        .then_some((j, l))
}

/// Scans categories in parallel, reporting each one as soon as it finishes.
pub fn scan_all(cats: &[Category], opts: &Options, sh: &Shared, tx: &Sender<Event>) {
    let pair = sweep_pair(cats);
    rayon::scope(|sc| {
        if let Some((j, l)) = pair {
            let tx = tx.clone();
            sc.spawn(move |_| {
                let (js, ls) = scan_sweep(&cats[j].targets[0], &cats[l].targets[0], opts, sh);
                let _ = tx.send(Event::Scanned {
                    id: cats[j].id.clone(),
                    stats: js,
                });
                let _ = tx.send(Event::Scanned {
                    id: cats[l].id.clone(),
                    stats: ls,
                });
            });
        }
        cats.par_iter()
            .enumerate()
            .for_each_with(tx.clone(), |tx, (i, c)| {
                if sh.cancelled() || pair.is_some_and(|(j, l)| i == j || i == l) {
                    return;
                }
                let stats = scan_category(c, opts, sh);
                let _ = tx.send(Event::Scanned {
                    id: c.id.clone(),
                    stats,
                });
            });
    });
}

/// Cleans categories in parallel.
pub fn clean_all(
    cats: &[Category],
    opts: &Options,
    sh: &Shared,
    disp: &Disposer,
    tx: &Sender<Event>,
) {
    cats.par_iter().for_each_with(tx.clone(), |tx, c| {
        if sh.cancelled() {
            return;
        }
        let stats = clean_category(c, opts, sh, disp);
        let _ = tx.send(Event::Cleaned {
            id: c.id.clone(),
            stats,
        });
    });
}

#[derive(Clone, Debug)]
pub struct FileInfo {
    pub path: PathBuf,
    pub size: u64,
}

/// The `limit` biggest files of a category (for the review dialog).
pub fn list_files(c: &Category, opts: &Options, sh: &Shared, limit: usize) -> Vec<FileInfo> {
    let mut all: Vec<FileInfo> = Vec::new();
    for t in &c.targets {
        walk(t, opts, sh, |p, len| {
            all.push(FileInfo {
                path: p.to_path_buf(),
                size: len,
            });
            // keep memory bounded on huge drives
            if all.len() >= limit * 8 {
                all.sort_by_key(|f| std::cmp::Reverse(f.size));
                all.truncate(limit);
            }
        });
    }
    all.sort_by_key(|f| std::cmp::Reverse(f.size));
    all.truncate(limit);
    all
}

/// Deletes files the user picked in the review dialog. Files the classifier marks
/// Low (protected) are refused no matter what was selected.
pub fn delete_files(
    files: &[FileInfo],
    disp: &Disposer,
    quarantine: bool,
    learned: Option<&crate::intel::Learned>,
    db: Option<&crate::db::Db>,
) -> CleanStats {
    let mut s = CleanStats::default();
    for f in files {
        if crate::intel::classify(&f.path, f.size, learned, db).trust == Trust::Low {
            s.failed += 1;
            continue;
        }
        match disp.dispose(&f.path, f.size, quarantine) {
            Some(q) => {
                s.freed += f.size;
                s.deleted += 1;
                s.quarantined += u64::from(q);
                if let Some(l) = learned {
                    l.record_accept(&f.path, f.size);
                }
            }
            None => s.failed += 1,
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Matcher;
    use std::path::PathBuf;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wincleaner-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn off() -> Disposer {
        Disposer::with_quarantine(
            QuarantinePolicy::Off,
            &Quarantine::at(std::env::temp_dir().join("wc-unused")),
        )
    }

    fn target(root: &Path, matcher: Matcher) -> Target {
        Target {
            root: root.to_path_buf(),
            matcher,
            recursive: true,
            prune: true,
            min_age: None,
            exclude: Vec::new(),
        }
    }

    #[test]
    fn scan_then_clean_any() {
        let d = tmpdir("any");
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::write(d.join("x.bin"), vec![0u8; 1000]).unwrap();
        fs::write(d.join("a/b/y.bin"), vec![0u8; 500]).unwrap();
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        let t = target(&d, Matcher::Any);
        assert_eq!(
            scan_target(&t, &opts, &sh),
            Stats {
                bytes: 1500,
                files: 2
            }
        );
        let c = clean_target(&t, &opts, &sh, &off(), false);
        assert_eq!((c.freed, c.deleted, c.failed), (1500, 2, 0));
        assert!(d.exists(), "root must survive");
        assert!(!d.join("a").exists(), "empty subfolders are pruned");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn min_age_protects_fresh_files() {
        let d = tmpdir("age");
        fs::write(d.join("fresh.tmp"), b"hello").unwrap();
        let (opts, sh) = (Options::from_hours(1), Shared::default());
        let t = target(&d, Matcher::Any);
        assert_eq!(scan_target(&t, &opts, &sh).files, 0);
        assert_eq!(clean_target(&t, &opts, &sh, &off(), false).deleted, 0);
        assert!(d.join("fresh.tmp").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn junk_matcher_only_takes_junk_and_skips_protected_dirs() {
        let d = tmpdir("junk");
        fs::create_dir_all(d.join("Windows")).unwrap();
        fs::create_dir_all(d.join("proj/.git")).unwrap();
        fs::create_dir_all(d.join("docs")).unwrap();
        fs::write(d.join("Windows/a.tmp"), b"keep").unwrap();
        fs::write(d.join("proj/.git/b.tmp"), b"keep").unwrap();
        fs::write(d.join("docs/report.docx"), b"keep").unwrap();
        fs::write(d.join("docs/c.TMP"), b"junk").unwrap();
        fs::write(d.join("docs/Thumbs.db"), b"junk").unwrap();
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        let t = target(&d, Matcher::Junk);
        assert_eq!(scan_target(&t, &opts, &sh).files, 2);
        clean_target(&t, &opts, &sh, &off(), false);
        assert!(d.join("Windows/a.tmp").exists());
        assert!(d.join("proj/.git/b.tmp").exists());
        assert!(d.join("docs/report.docx").exists());
        assert!(!d.join("docs/c.TMP").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn prefix_matcher_non_recursive() {
        let d = tmpdir("prefix");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join("thumbcache_32.db"), b"x").unwrap();
        fs::write(d.join("other.db"), b"x").unwrap();
        fs::write(d.join("sub/thumbcache_1.db"), b"x").unwrap();
        let t = Target {
            root: d.clone(),
            matcher: Matcher::Prefix("thumbcache_"),
            recursive: false,
            prune: false,
            min_age: None,
            exclude: Vec::new(),
        };
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        assert_eq!(scan_target(&t, &opts, &sh).files, 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn cancel_stops_scan() {
        let d = tmpdir("cancel");
        for i in 0..10 {
            fs::write(d.join(format!("{i}.tmp")), b"x").unwrap();
        }
        let sh = Shared::default();
        sh.cancel.store(true, Relaxed);
        let t = target(&d, Matcher::Any);
        assert_eq!(scan_target(&t, &Options::from_hours(0), &sh).files, 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn catalog_has_unique_ids() {
        let c = crate::rules::catalog(None);
        let mut ids: Vec<_> = c.iter().map(|c| c.id.clone()).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(n, ids.len());
    }

    #[test]
    fn retention_rule_deletes_only_old_matching_files() {
        let d = tmpdir("rule");
        let (old, new, other) = (d.join("old.mp4"), d.join("new.mp4"), d.join("old.txt"));
        for f in [&old, &new, &other] {
            fs::write(f, b"video").unwrap();
        }
        let four_days = SystemTime::now() - Duration::from_secs(4 * 86_400);
        for f in [&old, &other] {
            fs::File::options()
                .write(true)
                .open(f)
                .unwrap()
                .set_modified(four_days)
                .unwrap();
        }
        let rule = crate::config::RetentionRule {
            id: "cams".into(),
            folder: d.clone(),
            older_than: 3,
            unit: crate::config::Unit::Days,
            patterns: vec!["*.mp4".into()],
            ..Default::default()
        };
        // validate_folder blocks protected paths; a temp dir is fine
        let cats = crate::rules::rule_categories(&[rule]);
        assert_eq!(cats.len(), 1);
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        assert_eq!(
            scan_category(&cats[0], &opts, &sh),
            Stats { bytes: 5, files: 1 }
        );

        // rule files go to the Recycle Bin by default policy (a temp folder stands in)
        let bin = tmpdir("rule-bin"); // outside the walked folder
        fs::create_dir_all(&bin).unwrap();
        let bin2 = bin.clone();
        let disp = Disposer::with_recycler(QuarantinePolicy::MediumAndRules, move |p| {
            std::fs::rename(p, bin2.join(p.file_name().unwrap())).is_ok()
        });
        let st = clean_category(&cats[0], &opts, &sh, &disp);
        disp.finish();
        assert_eq!((st.deleted, st.quarantined), (1, 1));
        assert!(!old.exists() && new.exists() && other.exists());
        assert!(
            bin.join("old.mp4").exists(),
            "the file is in the bin, not gone"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn high_trust_cache_is_erased_not_quarantined_by_default() {
        let d = tmpdir("hi");
        fs::write(d.join("a.bin"), b"x").unwrap();
        let disp = Disposer::with_recycler(QuarantinePolicy::MediumAndRules, |_| false);
        assert!(!disp.wants_quarantine(Trust::High, Source::Builtin));
        assert!(disp.wants_quarantine(Trust::Medium, Source::Builtin));
        assert!(disp.wants_quarantine(Trust::High, Source::Rule));
        let st = clean_target(
            &target(&d.join(""), Matcher::Glob(vec!["*.bin".into()])),
            &Options::from_hours(0),
            &Shared::default(),
            &disp,
            false,
        );
        disp.finish();
        assert_eq!((st.deleted, st.quarantined), (1, 0));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn exclusions_protect_files_in_the_root_and_roots_inside_excluded_folders() {
        let d = tmpdir("excl-root");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join("top.bin"), b"x").unwrap();
        fs::write(d.join("sub").join("deep.bin"), b"x").unwrap();
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        let mut t = target(&d, Matcher::Glob(vec!["*.bin".into()]));
        assert_eq!(scan_target(&t, &opts, &sh).files, 2);
        // the root itself is excluded
        t.exclude = vec![crate::util::norm_path(&d)];
        assert_eq!(scan_target(&t, &opts, &sh).files, 0);
        // the root sits inside an excluded folder
        t.exclude = vec![crate::util::norm_path(d.parent().unwrap())];
        assert_eq!(scan_target(&t, &opts, &sh).files, 0);
        // a single excluded file in the root
        t.exclude = vec![crate::util::norm_path(&d.join("top.bin"))];
        assert_eq!(scan_target(&t, &opts, &sh).files, 1);
        let disp = off();
        t.exclude = vec![crate::util::norm_path(&d)];
        let st = clean_target(&t, &opts, &sh, &disp, false);
        assert_eq!(st.deleted, 0);
        assert!(d.join("top.bin").exists() && d.join("sub").join("deep.bin").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_recycle_never_falls_back_to_permanent_delete() {
        let d = tmpdir("norecycle");
        fs::write(d.join("a.bin"), b"x").unwrap();
        let disp = Disposer::with_recycler(QuarantinePolicy::MediumAndRules, |_| false);
        let st = clean_target(
            &target(&d, Matcher::Glob(vec!["*.bin".into()])),
            &Options::from_hours(0),
            &Shared::default(),
            &disp,
            true,
        );
        assert_eq!((st.deleted, st.failed), (0, 1));
        assert!(d.join("a.bin").exists(), "the file must survive");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn permanent_mode_never_calls_the_recycle_bin() {
        let disp = Disposer::with_recycler(QuarantinePolicy::Off, |_| panic!("recycled"));
        assert!(!disp.wants_recycle(Trust::Medium, Source::Rule));
        assert!(!disp.wants_recycle(Trust::High, Source::Builtin));
        // even a caller that insists on recycling cannot reach the bin in this mode
        assert_eq!(disp.dispose(Path::new("/nonexistent"), 0, true), None);
    }

    #[test]
    fn review_only_category_is_never_cleaned_wholesale() {
        let d = tmpdir("review");
        fs::write(d.join("huge.iso"), vec![0u8; 2048]).unwrap();
        let cat = Category {
            id: "large_files".into(),
            group: crate::rules::Group::Drive,
            trust: Trust::Medium,
            source: Source::Builtin,
            needs_admin: false,
            special: Special::ReviewOnly,
            targets: vec![target(&d, Matcher::Large(1024))],
        };
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        assert_eq!(scan_category(&cat, &opts, &sh).files, 1);
        assert_eq!(clean_category(&cat, &opts, &sh, &off()).deleted, 0);
        assert!(d.join("huge.iso").exists());
        let files = list_files(&cat, &opts, &sh, 10);
        assert_eq!(files.len(), 1);
        // user explicitly deletes it → allowed (Medium), but protected types are refused
        let st = delete_files(
            &files,
            &off(),
            false,
            Some(&crate::intel::Learned::in_memory()),
            None,
        );
        assert_eq!(st.deleted, 1);
        fs::write(d.join("tool.exe"), b"x").unwrap();
        let exe = [FileInfo {
            path: d.join("tool.exe"),
            size: 1,
        }];
        assert_eq!(delete_files(&exe, &off(), false, None, None).failed, 1);
        assert!(d.join("tool.exe").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn exclude_skips_folders_owned_by_other_categories() {
        let d = tmpdir("excl");
        fs::create_dir_all(d.join("cache")).unwrap();
        fs::write(d.join("cache/a.tmp"), b"x").unwrap();
        fs::write(d.join("b.tmp"), b"x").unwrap();
        let mut t = target(&d, Matcher::Junk);
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        assert_eq!(scan_target(&t, &opts, &sh).files, 2);
        t.exclude.push(crate::util::norm_path(&d.join("cache")));
        assert_eq!(scan_target(&t, &opts, &sh).files, 1, "no double counting");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn single_sweep_matches_two_separate_scans() {
        let d = tmpdir("sweep");
        fs::write(d.join("a.tmp"), vec![0u8; 10]).unwrap();
        fs::write(d.join("movie.mkv"), vec![0u8; 5000]).unwrap();
        fs::write(d.join("small.txt"), vec![0u8; 10]).unwrap();
        fs::create_dir_all(d.join("OneDrive - Work")).unwrap();
        fs::write(d.join("OneDrive - Work/big.iso"), vec![0u8; 9000]).unwrap();
        let (junk, large) = (target(&d, Matcher::Junk), target(&d, Matcher::Large(1000)));
        let (opts, sh) = (Options::from_hours(0), Shared::default());
        let (j, l) = scan_sweep(&junk, &large, &opts, &sh);
        assert_eq!(j, scan_target(&junk, &opts, &sh));
        assert_eq!(l, scan_target(&large, &opts, &sh));
        assert_eq!(
            (j.files, l.files),
            (1, 1),
            "cloud-sync folders are never offered"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn scan_all_emits_both_sweep_categories() {
        let d = tmpdir("sweepall");
        fs::write(d.join("a.tmp"), b"x").unwrap();
        fs::write(d.join("big.bin"), vec![0u8; 4096]).unwrap();
        let mk = |id: &str, m| Category {
            id: id.into(),
            group: crate::rules::Group::Drive,
            trust: Trust::Medium,
            source: Source::Builtin,
            needs_admin: false,
            special: Special::None,
            targets: vec![target(&d, m)],
        };
        let cats = vec![
            mk("junk_files", Matcher::Junk),
            mk("large_files", Matcher::Large(1024)),
        ];
        let (tx, rx) = std::sync::mpsc::channel();
        scan_all(&cats, &Options::from_hours(0), &Shared::default(), &tx);
        drop(tx);
        let mut got: Vec<(String, u64)> = rx
            .into_iter()
            .filter_map(|e| {
                if let Event::Scanned { id, stats } = e {
                    Some((id, stats.files))
                } else {
                    None
                }
            })
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![("junk_files".into(), 1), ("large_files".into(), 1)]
        );
        let _ = fs::remove_dir_all(&d);
    }
}
