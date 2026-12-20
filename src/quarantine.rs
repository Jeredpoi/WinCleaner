//! Restorable "deletion": files are moved into a quarantine folder with a manifest,
//! and purged automatically after a number of days.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub stored: String,
    pub original: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct BatchInfo {
    pub id: String,
    pub created_unix: u64,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub restored: usize,
    /// Original path already taken, or the move failed.
    pub skipped: usize,
}

pub struct Quarantine {
    root: PathBuf,
    /// Restores teach the classifier: a restored file is never auto-deleted again.
    learned: Option<crate::intel::Learned>,
}

/// An open batch; files are added concurrently, then [`Batch::finish`] writes the manifest.
pub struct Batch {
    dir: PathBuf,
    counter: AtomicU32,
    /// Append-only journal: one JSON line per file, written *before* the file moves,
    /// so a crash or power loss can never leave an unrecorded file in quarantine.
    journal: Mutex<fs::File>,
}

const JOURNAL: &str = "journal.jsonl";

fn created_of(id: &str) -> u64 {
    id.split('-')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

fn now() -> u64 {
    crate::config::Config::now_unix()
}

/// Rename, or copy + delete across volumes. On failure the source is untouched.
fn move_file(src: &Path, dst: &Path) -> bool {
    if fs::rename(src, dst).is_ok() {
        return true;
    }
    if fs::copy(src, dst).is_ok() {
        if fs::remove_file(src).is_ok() {
            return true;
        }
        let _ = fs::remove_file(dst);
    }
    false
}

impl Quarantine {
    pub fn at(root: PathBuf) -> Self {
        Self {
            root,
            learned: None,
        }
    }

    pub fn default_location() -> Self {
        let base = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
        let mut q = Self::at(base.join("WinCleaner").join("Quarantine"));
        q.learned = Some(crate::intel::Learned::open());
        q
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn begin(&self) -> Option<Batch> {
        let created = now();
        let mut id = created.to_string();
        let mut n = 0;
        while self.root.join(&id).exists() {
            n += 1;
            id = format!("{created}-{n}");
        }
        let dir = self.root.join(&id);
        fs::create_dir_all(&dir).ok()?;
        let journal = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(JOURNAL))
            .ok()?;
        Some(Batch {
            dir,
            counter: AtomicU32::new(0),
            journal: Mutex::new(journal),
        })
    }

    /// Entries whose file is really present (a failed move leaves a dangling line).
    fn read(&self, id: &str) -> Vec<Entry> {
        let dir = self.root.join(id);
        let Ok(text) = fs::read_to_string(dir.join(JOURNAL)) else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|l| serde_json::from_str::<Entry>(l).ok()) // a torn last line is ignored
            .filter(|e| dir.join(&e.stored).is_file())
            .collect()
    }

    pub fn list(&self) -> Vec<BatchInfo> {
        let Ok(rd) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<BatchInfo> = rd
            .flatten()
            .filter(|e| e.path().join(JOURNAL).exists())
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().to_string();
                let entries = self.read(&id);
                (!entries.is_empty()).then(|| BatchInfo {
                    files: entries.len(),
                    bytes: entries.iter().map(|x| x.size).sum(),
                    created_unix: created_of(&id),
                    id,
                })
            })
            .collect();
        out.sort_by_key(|b| std::cmp::Reverse(b.created_unix));
        out
    }

    pub fn total_bytes(&self) -> u64 {
        self.list().iter().map(|b| b.bytes).sum()
    }

    /// Moves every file of the batch back. Existing files are never overwritten.
    pub fn restore(&self, id: &str) -> RestoreReport {
        let mut rep = RestoreReport::default();
        let dir = self.root.join(id);
        let mut left = Vec::new();
        for e in self.read(id) {
            let src = dir.join(&e.stored);
            let ok = !e.original.exists()
                && e.original
                    .parent()
                    .is_none_or(|p| fs::create_dir_all(p).is_ok())
                && move_file(&src, &e.original);
            if ok {
                rep.restored += 1;
                if let Some(l) = &self.learned {
                    l.record_restore(&e.original, e.size);
                }
            } else {
                rep.skipped += 1;
                left.push(e);
            }
        }
        if left.is_empty() {
            let _ = fs::remove_dir_all(&dir);
        } else {
            let text: String = left
                .iter()
                .filter_map(|e| serde_json::to_string(e).ok())
                .map(|l| l + "\n")
                .collect();
            let _ = fs::write(dir.join(JOURNAL), text);
        }
        rep
    }

    /// Permanently removes batches older than `days`. Returns freed bytes.
    pub fn purge_older_than(&self, days: u32) -> u64 {
        let limit = now().saturating_sub(u64::from(days) * 86_400);
        let mut freed = 0;
        for b in self.list().into_iter().filter(|b| b.created_unix <= limit) {
            freed += b.bytes;
            let _ = fs::remove_dir_all(self.root.join(&b.id));
        }
        freed
    }
}

impl Batch {
    /// Moves one file into the batch. `false` leaves the file where it was.
    pub fn store(&self, path: &Path, size: u64) -> bool {
        use std::io::Write;
        let stored = format!("{:06}", self.counter.fetch_add(1, Relaxed));
        let entry = Entry {
            stored: stored.clone(),
            original: path.to_path_buf(),
            size,
        };
        let Ok(mut line) = serde_json::to_string(&entry) else {
            return false;
        };
        line.push('\n');
        // Journal first, move second: the worst case is a harmless dangling line.
        let logged = self
            .journal
            .lock()
            .is_ok_and(|mut j| j.write_all(line.as_bytes()).is_ok());
        logged && move_file(path, &self.dir.join(&stored))
    }

    /// Drops the batch folder if nothing was stored.
    pub fn finish(self) {
        drop(self.journal);
        let empty = fs::read_dir(&self.dir)
            .map(|rd| rd.flatten().all(|e| e.file_name() == JOURNAL))
            .unwrap_or(true);
        if empty {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wc-q-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn store_list_restore_roundtrip() {
        let d = tmp("rt");
        let q = Quarantine::at(d.join("q"));
        let f = d.join("sub").join("video.mp4");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, b"important").unwrap();

        let b = q.begin().unwrap();
        assert!(b.store(&f, 9));
        b.finish();
        assert!(!f.exists());
        let l = q.list();
        assert_eq!((l.len(), l[0].files, l[0].bytes), (1, 1, 9));

        let rep = q.restore(&l[0].id);
        assert_eq!((rep.restored, rep.skipped), (1, 0));
        assert_eq!(fs::read(&f).unwrap(), b"important");
        assert!(q.list().is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn restore_never_overwrites() {
        let d = tmp("ow");
        let q = Quarantine::at(d.join("q"));
        let f = d.join("a.txt");
        fs::write(&f, b"old").unwrap();
        let b = q.begin().unwrap();
        b.store(&f, 3);
        b.finish();
        fs::write(&f, b"new").unwrap();
        let rep = q.restore(&q.list()[0].id);
        assert_eq!((rep.restored, rep.skipped), (0, 1));
        assert_eq!(fs::read(&f).unwrap(), b"new");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_batch_leaves_nothing_and_purge_works() {
        let d = tmp("purge");
        let q = Quarantine::at(d.join("q"));
        q.begin().unwrap().finish();
        assert!(q.list().is_empty());
        let f = d.join("x");
        fs::write(&f, b"123").unwrap();
        let b = q.begin().unwrap();
        b.store(&f, 3);
        b.finish();
        assert_eq!(q.purge_older_than(7), 0, "fresh batch survives");
        assert_eq!(q.purge_older_than(0), 3, "zero days purges everything");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn journal_survives_crashes_and_dangling_lines() {
        let d = tmp("crash");
        let q = Quarantine::at(d.join("q"));
        let f = d.join("keep.bin");
        fs::write(&f, b"abc").unwrap();
        let b = q.begin().unwrap();
        assert!(b.store(&f, 3));
        // simulate: process killed here (no finish), plus a failed move and a torn last line
        assert!(!b.store(&d.join("missing.bin"), 7));
        {
            use std::io::Write;
            b.journal
                .lock()
                .unwrap()
                .write_all(b"{\"stored\":\"0009\",\"orig")
                .unwrap();
        }
        std::mem::forget(b);
        let l = q.list();
        assert_eq!(
            (l.len(), l[0].files, l[0].bytes),
            (1, 1, 3),
            "dangling and torn lines are ignored"
        );
        assert_eq!(q.restore(&l[0].id).restored, 1);
        assert_eq!(fs::read(&f).unwrap(), b"abc");
        let _ = fs::remove_dir_all(&d);
    }
}
