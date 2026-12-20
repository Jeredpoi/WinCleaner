//! Parallel scanner and cleaner.
//!
//! Scanning and cleaning share one directory walk ([`walk`]) so that what the
//! user sees in the scan is exactly what gets deleted.

use crate::config::QuarantinePolicy;
use crate::quarantine::{Batch, Quarantine};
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
}

impl Shared {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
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

/// Decides between erasing and quarantining, and owns the open quarantine batch.
pub struct Disposer {
    policy: QuarantinePolicy,
    batch: Option<Batch>,
}

impl Disposer {
    pub fn new(policy: QuarantinePolicy) -> Self {
        Self::with_quarantine(policy, &Quarantine::default_location())
    }

    pub fn with_quarantine(policy: QuarantinePolicy, q: &Quarantine) -> Self {
        let batch = if policy == QuarantinePolicy::Off {
            None
        } else {
            q.begin()
        };
        Self { policy, batch }
    }

    /// Should files of this category be restorable?
    pub fn wants_quarantine(&self, trust: Trust, source: Source) -> bool {
        match self.policy {
            QuarantinePolicy::Off => false,
            QuarantinePolicy::All => true,
            QuarantinePolicy::MediumAndRules => trust != Trust::High || source == Source::Rule,
        }
    }

    /// `Some(true)` = quarantined, `Some(false)` = erased, `None` = failed.
    /// A failed quarantine never falls back to permanent deletion.
    fn dispose(&self, path: &Path, size: u64, quarantine: bool) -> Option<bool> {
        if quarantine {
            return self.batch.as_ref()?.store(path, size).then_some(true);
        }
        remove_file(path).then_some(false)
    }

    pub fn finish(self) {
        if let Some(b) = self.batch {
            b.finish();
        }
    }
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
const SKIP_ANY: &[&str] = &[".git", "node_modules", ".svn"];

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
        Matcher::Junk => {
            JUNK_NAMES.contains(&name.as_str())
                || path
                    .extension()
                    .is_some_and(|e| JUNK_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
        }
        Matcher::Glob(patterns) => patterns.iter().any(|p| glob_match(p, &name)),
        Matcher::Large(min) => len >= *min,
    }
}

fn old_enough(meta: &fs::Metadata, min_age: Duration) -> bool {
    if min_age.is_zero() {
        return true;
    }
    match meta
        .modified()
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
    {
        Some(age) => age >= min_age,
        None => true, // timestamp in the future / unknown: not "recent use"
    }
}

/// Calls `f` for every matching, old-enough regular file of `target`.
/// Symlinks and junctions are never followed.
fn walk(target: &Target, opts: &Options, sh: &Shared, mut f: impl FnMut(&Path, &fs::Metadata)) {
    let mut wd = WalkDir::new(&target.root).follow_links(false);
    if !target.recursive {
        wd = wd.max_depth(1);
    }
    let drive_wide = matches!(target.matcher, Matcher::Junk | Matcher::Large(_));
    let min_age = target.min_age.unwrap_or(opts.min_age);
    let iter = wd.into_iter().filter_entry(|e| {
        if !drive_wide || !e.file_type().is_dir() || e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        !(SKIP_ANY.contains(&name.as_str())
            || (e.depth() == 1 && SKIP_TOP.contains(&name.as_str())))
    });
    for (i, entry) in iter.flatten().enumerate() {
        if i % 256 == 0 && sh.cancelled() {
            return;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(entry.path()) {
            if matches(&target.matcher, entry.path(), meta.len()) && old_enough(&meta, min_age) {
                f(entry.path(), &meta);
            }
        }
    }
}

pub fn scan_target(t: &Target, opts: &Options, sh: &Shared) -> Stats {
    let mut s = Stats::default();
    walk(t, opts, sh, |_, m| {
        s.bytes += m.len();
        s.files += 1;
        sh.bytes.fetch_add(m.len(), Relaxed);
        sh.files.fetch_add(1, Relaxed);
    });
    s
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
    walk(t, opts, sh, |p, m| {
        match disp.dispose(p, m.len(), quarantine) {
            Some(q) => {
                s.freed += m.len();
                s.deleted += 1;
                s.quarantined += u64::from(q);
                sh.bytes.fetch_add(m.len(), Relaxed);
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

/// Scans categories in parallel, reporting each one as soon as it finishes.
pub fn scan_all(cats: &[Category], opts: &Options, sh: &Shared, tx: &Sender<Event>) {
    cats.par_iter().for_each_with(tx.clone(), |tx, c| {
        if sh.cancelled() {
            return;
        }
        let stats = scan_category(c, opts, sh);
        let _ = tx.send(Event::Scanned {
            id: c.id.clone(),
            stats,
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
        walk(t, opts, sh, |p, m| {
            all.push(FileInfo {
                path: p.to_path_buf(),
                size: m.len(),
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
) -> CleanStats {
    let mut s = CleanStats::default();
    for f in files {
        if crate::intel::classify(&f.path, f.size, learned, None).trust == Trust::Low {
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

        // rule files are quarantined by default policy → restorable
        let q = Quarantine::at(d.join("q"));
        let disp = Disposer::with_quarantine(QuarantinePolicy::MediumAndRules, &q);
        let st = clean_category(&cats[0], &opts, &sh, &disp);
        disp.finish();
        assert_eq!((st.deleted, st.quarantined), (1, 1));
        assert!(!old.exists() && new.exists() && other.exists());
        let id = q.list()[0].id.clone();
        assert_eq!(q.restore(&id).restored, 1);
        assert!(old.exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn high_trust_cache_is_erased_not_quarantined_by_default() {
        let d = tmpdir("hi");
        fs::write(d.join("a.bin"), b"x").unwrap();
        let q = Quarantine::at(d.join("q"));
        let disp = Disposer::with_quarantine(QuarantinePolicy::MediumAndRules, &q);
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
        );
        assert_eq!(st.deleted, 1);
        fs::write(d.join("tool.exe"), b"x").unwrap();
        let exe = [FileInfo {
            path: d.join("tool.exe"),
            size: 1,
        }];
        assert_eq!(delete_files(&exe, &off(), false, None).failed, 1);
        assert!(d.join("tool.exe").exists());
        let _ = fs::remove_dir_all(&d);
    }
}
