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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub created_unix: u64,
    pub entries: Vec<Entry>,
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
    id: String,
    created: u64,
    counter: AtomicU32,
    entries: Mutex<Vec<Entry>>,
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
        Some(Batch {
            dir,
            id,
            created,
            counter: AtomicU32::new(0),
            entries: Mutex::new(Vec::new()),
        })
    }

    fn read(&self, id: &str) -> Option<Manifest> {
        serde_json::from_slice(&fs::read(self.root.join(id).join("manifest.json")).ok()?).ok()
    }

    pub fn list(&self) -> Vec<BatchInfo> {
        let Ok(rd) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<BatchInfo> = rd
            .flatten()
            .filter_map(|e| self.read(&e.file_name().to_string_lossy()))
            .map(|m| BatchInfo {
                files: m.entries.len(),
                bytes: m.entries.iter().map(|e| e.size).sum(),
                id: m.id,
                created_unix: m.created_unix,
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
        let Some(mut m) = self.read(id) else {
            return rep;
        };
        let dir = self.root.join(id);
        let mut left = Vec::new();
        for e in std::mem::take(&mut m.entries) {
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
            m.entries = left;
            if let Ok(j) = serde_json::to_vec_pretty(&m) {
                let _ = fs::write(dir.join("manifest.json"), j);
            }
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
        let stored = format!("{:06}", self.counter.fetch_add(1, Relaxed));
        if !move_file(path, &self.dir.join(&stored)) {
            return false;
        }
        if let Ok(mut e) = self.entries.lock() {
            e.push(Entry {
                stored,
                original: path.to_path_buf(),
                size,
            });
        }
        true
    }

    /// Writes the manifest (or drops the empty batch).
    pub fn finish(self) {
        let entries = self.entries.into_inner().unwrap_or_default();
        if entries.is_empty() {
            let _ = fs::remove_dir_all(&self.dir);
            return;
        }
        let m = Manifest {
            id: self.id,
            created_unix: self.created,
            entries,
        };
        if let Ok(j) = serde_json::to_vec_pretty(&m) {
            let _ = fs::write(self.dir.join("manifest.json"), j);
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
}
