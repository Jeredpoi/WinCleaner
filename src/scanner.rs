//! Parallel scanner and cleaner.
//!
//! Scanning and cleaning share one directory walk ([`walk`]) so that what the
//! user sees in the scan is exactly what gets deleted.

use crate::rules::{Category, Matcher, Special, Target};
use rayon::prelude::*;
use std::fs;
use std::path::Path;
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
    Scanned { id: &'static str, stats: Stats },
    Cleaned { id: &'static str, stats: CleanStats },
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

fn matches(m: &Matcher, path: &Path) -> bool {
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
    }
}

fn old_enough(meta: &fs::Metadata, opts: &Options) -> bool {
    if opts.min_age.is_zero() {
        return true;
    }
    match meta
        .modified()
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
    {
        Some(age) => age >= opts.min_age,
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
    let is_junk = matches!(target.matcher, Matcher::Junk);
    let iter = wd.into_iter().filter_entry(|e| {
        if !is_junk || !e.file_type().is_dir() || e.depth() == 0 {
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
        if !entry.file_type().is_file() || !matches(&target.matcher, entry.path()) {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(entry.path()) {
            if old_enough(&meta, opts) {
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

pub fn clean_target(t: &Target, opts: &Options, sh: &Shared) -> CleanStats {
    let mut s = CleanStats::default();
    walk(t, opts, sh, |p, m| {
        if remove_file(p) {
            s.freed += m.len();
            s.deleted += 1;
            sh.bytes.fetch_add(m.len(), Relaxed);
            sh.files.fetch_add(1, Relaxed);
        } else {
            s.failed += 1;
        }
    });
    // Tidy up folders that became empty (never the root itself, never for filtered cleans).
    if matches!(t.matcher, Matcher::Any) && t.recursive && !sh.cancelled() {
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

pub fn clean_category(c: &Category, opts: &Options, sh: &Shared) -> CleanStats {
    if let Special::RecycleBin(root) = &c.special {
        let before = crate::sys::recycle_bin_size(root);
        let ok = crate::sys::empty_recycle_bin(root);
        let freed = if ok { before.bytes } else { 0 };
        sh.bytes.fetch_add(freed, Relaxed);
        return CleanStats {
            freed,
            deleted: if ok { before.files } else { 0 },
            failed: u64::from(!ok && before.files > 0),
        };
    }
    c.targets
        .par_iter()
        .map(|t| clean_target(t, opts, sh))
        .reduce(CleanStats::default, |a, b| CleanStats {
            freed: a.freed + b.freed,
            deleted: a.deleted + b.deleted,
            failed: a.failed + b.failed,
        })
}

/// Scans categories in parallel, reporting each one as soon as it finishes.
pub fn scan_all(cats: &[Category], opts: &Options, sh: &Shared, tx: &Sender<Event>) {
    cats.par_iter().for_each_with(tx.clone(), |tx, c| {
        if sh.cancelled() {
            return;
        }
        let stats = scan_category(c, opts, sh);
        let _ = tx.send(Event::Scanned { id: c.id, stats });
    });
}

/// Cleans categories in parallel.
pub fn clean_all(cats: &[Category], opts: &Options, sh: &Shared, tx: &Sender<Event>) {
    cats.par_iter().for_each_with(tx.clone(), |tx, c| {
        if sh.cancelled() {
            return;
        }
        let stats = clean_category(c, opts, sh);
        let _ = tx.send(Event::Cleaned { id: c.id, stats });
    });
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

    fn target(root: &Path, matcher: Matcher) -> Target {
        Target {
            root: root.to_path_buf(),
            matcher,
            recursive: true,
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
        let c = clean_target(&t, &opts, &sh);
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
        assert_eq!(clean_target(&t, &opts, &sh).deleted, 0);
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
        clean_target(&t, &opts, &sh);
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
        let mut ids: Vec<_> = c.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(n, ids.len());
    }
}
