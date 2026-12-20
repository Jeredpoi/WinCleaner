//! "Clean Intelligence": decides how much a file can be trusted for deletion.
//!
//! 1. **Local verdict** — rules about location, file type and known junk.
//! 2. **Learning** — repeated accepted deletions promote a file pattern; a restore
//!    from quarantine demotes it to "keep" for good.
//! 3. **Cloud hint (opt-in)** — a provider may say "safe" / "unsafe". The hint is
//!    only advice: it can lower trust, and can never lift a file to High or past
//!    the local protections. The app always has the last word.

use crate::rules::Trust;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    ProtectedLocation,
    ProtectedType,
    KnownJunk,
    Unknown,
    LearnedSafe,
    LearnedRestored,
    CloudUnsafe,
    CloudSafe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub trust: Trust,
    pub reason: Reason,
}

const PROTECTED_TYPES: &[&str] = &[
    "exe", "dll", "sys", "msi", "drv", "bat", "cmd", "ps1", "reg", "ini", "cfg", "lnk", "docx",
    "doc", "xlsx", "xls", "pptx", "pdf", "kdbx", "key", "pem", "pfx", "db", "sqlite", "wallet",
    "dat", "psd", "dwg", "sln", "rs", "py", "js", "ts", "cs", "cpp", "h",
];
const JUNK_TYPES: &[&str] = &[
    "tmp", "temp", "dmp", "chk", "gid", "etl", "cab", "log", "old",
];
const SYSTEM_TOP: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "system volume information",
    "$recycle.bin",
    "recovery",
    "boot",
    "efi",
];

/// `true` when the file lives inside an operating-system or installed-programs tree.
pub fn in_system_tree(path: &Path) -> bool {
    let n = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let b = n.as_bytes();
    let rest = if n.len() >= 3 && b[1] == b':' && b[2] == b'/' {
        &n[3..]
    } else {
        return false;
    };
    rest.split('/')
        .next()
        .is_some_and(|f| SYSTEM_TOP.contains(&f))
}

pub fn local_verdict(path: &Path) -> Verdict {
    if in_system_tree(path) {
        return Verdict {
            trust: Trust::Low,
            reason: Reason::ProtectedLocation,
        };
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if PROTECTED_TYPES.contains(&ext.as_str()) {
        return Verdict {
            trust: Trust::Low,
            reason: Reason::ProtectedType,
        };
    }
    if JUNK_TYPES.contains(&ext.as_str()) {
        return Verdict {
            trust: Trust::High,
            reason: Reason::KnownJunk,
        };
    }
    Verdict {
        trust: Trust::Medium,
        reason: Reason::Unknown,
    }
}

// ── learning ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stat {
    pub accepted: u32,
    pub restored: u32,
}

/// Accepted deletions of the same pattern needed to promote it to High.
pub const PROMOTE_AFTER: u32 = 3;

/// File fingerprint without any path: hash of the lower-cased name + size class.
pub fn fingerprint(path: &Path, size: u64) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}-{}", 64 - size.leading_zeros())
}

pub struct Learned {
    path: Option<PathBuf>,
    map: Mutex<HashMap<String, Stat>>,
}

impl Learned {
    pub fn at(path: PathBuf) -> Self {
        let map = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            map: Mutex::new(map),
        }
    }

    pub fn open() -> Self {
        Self::at(
            dirs::config_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("WinCleaner")
                .join("learned.json"),
        )
    }

    pub fn in_memory() -> Self {
        Self {
            path: None,
            map: Mutex::new(HashMap::new()),
        }
    }

    fn bump(&self, path: &Path, size: u64, f: impl FnOnce(&mut Stat)) {
        let Ok(mut m) = self.map.lock() else { return };
        f(m.entry(fingerprint(path, size)).or_default());
        if let (Some(p), Ok(j)) = (&self.path, serde_json::to_vec(&*m)) {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, j);
        }
    }

    pub fn record_accept(&self, path: &Path, size: u64) {
        self.bump(path, size, |s| s.accepted += 1);
    }

    pub fn record_restore(&self, path: &Path, size: u64) {
        self.bump(path, size, |s| s.restored += 1);
    }

    pub fn stat(&self, path: &Path, size: u64) -> Stat {
        self.map
            .lock()
            .ok()
            .and_then(|m| m.get(&fingerprint(path, size)).copied())
            .unwrap_or_default()
    }

    /// Applies what was learned to a local verdict. Protections can't be learned away.
    pub fn adjust(&self, path: &Path, size: u64, v: Verdict) -> Verdict {
        if v.reason == Reason::ProtectedLocation || v.reason == Reason::ProtectedType {
            return v;
        }
        let s = self.stat(path, size);
        if s.restored > 0 {
            Verdict {
                trust: Trust::Low,
                reason: Reason::LearnedRestored,
            }
        } else if s.accepted >= PROMOTE_AFTER && v.trust == Trust::Medium {
            Verdict {
                trust: Trust::High,
                reason: Reason::LearnedSafe,
            }
        } else {
            v
        }
    }
}

// ── cloud hints ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    Safe,
    Unsafe,
    Unknown,
}

/// What a provider is allowed to see: never a path, never a user name.
#[derive(Clone, Debug)]
pub struct Query {
    pub name_hash: String,
    pub ext: String,
    pub size: u64,
}

impl Query {
    pub fn for_file(path: &Path, size: u64) -> Self {
        Self {
            name_hash: fingerprint(path, size),
            ext: path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default(),
            size,
        }
    }
}

pub trait Provider: Send + Sync {
    fn name(&self) -> &str;
    fn advise(&self, q: &Query) -> Advice;
}

/// Combines the local verdict with an optional cloud hint. The hint is advice only.
pub fn decide(local: Verdict, hint: Option<Advice>) -> Verdict {
    if matches!(
        local.reason,
        Reason::ProtectedLocation | Reason::ProtectedType | Reason::LearnedRestored
    ) {
        return local;
    }
    match hint {
        Some(Advice::Unsafe) => Verdict {
            trust: Trust::Low,
            reason: Reason::CloudUnsafe,
        },
        // "Safe" never lifts a file to High: the user (or learned history) still decides.
        Some(Advice::Safe) if local.trust == Trust::Medium => Verdict {
            trust: Trust::Medium,
            reason: Reason::CloudSafe,
        },
        _ => local,
    }
}

/// Full pipeline for one file.
pub fn classify(
    path: &Path,
    size: u64,
    learned: Option<&Learned>,
    cloud: Option<&dyn Provider>,
) -> Verdict {
    let mut v = local_verdict(path);
    if let Some(l) = learned {
        v = l.adjust(path, size, v);
    }
    let hint = cloud
        .filter(|_| v.trust == Trust::Medium)
        .map(|p| p.advise(&Query::for_file(path, size)));
    decide(v, hint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    struct Fixed(Advice);
    impl Provider for Fixed {
        fn name(&self) -> &str {
            "fixed"
        }
        fn advise(&self, _: &Query) -> Advice {
            self.0
        }
    }

    #[test]
    fn local_rules() {
        assert_eq!(local_verdict(&p("C:\\Windows\\foo.tmp")).trust, Trust::Low);
        assert_eq!(local_verdict(&p("C:\\Tools\\app.exe")).trust, Trust::Low);
        assert_eq!(local_verdict(&p("C:\\Data\\crash.dmp")).trust, Trust::High);
        assert_eq!(
            local_verdict(&p("D:\\Videos\\movie.mkv")).trust,
            Trust::Medium
        );
    }

    #[test]
    fn cloud_is_advice_only() {
        let medium = local_verdict(&p("D:\\x\\big.iso"));
        let safe = Fixed(Advice::Safe);
        let v = classify(&p("D:\\x\\big.iso"), 1 << 30, None, Some(&safe));
        assert_eq!(
            v,
            Verdict {
                trust: Trust::Medium,
                reason: Reason::CloudSafe
            },
            "safe hint must not auto-approve"
        );
        let bad = Fixed(Advice::Unsafe);
        assert_eq!(
            classify(&p("D:\\x\\big.iso"), 1 << 30, None, Some(&bad)).trust,
            Trust::Low
        );
        // a protected file stays protected whatever the cloud says
        let v = classify(&p("C:\\Windows\\a.dll"), 10, None, Some(&safe));
        assert_eq!(v.trust, Trust::Low);
        assert_eq!(medium.trust, Trust::Medium);
    }

    #[test]
    fn learning_promotes_and_restore_demotes() {
        let l = Learned::in_memory();
        let f = p("D:\\cache\\blob.bin");
        let base = local_verdict(&f);
        assert_eq!(l.adjust(&f, 5000, base).trust, Trust::Medium);
        for _ in 0..PROMOTE_AFTER {
            l.record_accept(&f, 5000);
        }
        assert_eq!(l.adjust(&f, 5000, base).trust, Trust::High);
        l.record_restore(&f, 5000);
        assert_eq!(
            l.adjust(&f, 5000, base),
            Verdict {
                trust: Trust::Low,
                reason: Reason::LearnedRestored
            }
        );
        // protections can't be learned away
        let prot = local_verdict(&p("C:\\Windows\\x.dll"));
        for _ in 0..5 {
            l.record_accept(&p("C:\\Windows\\x.dll"), 1);
        }
        assert_eq!(
            l.adjust(&p("C:\\Windows\\x.dll"), 1, prot).trust,
            Trust::Low
        );
    }

    #[test]
    fn query_has_no_path() {
        let q = Query::for_file(&p("C:\\Users\\Ann\\secret\\file.bin"), 10);
        let dbg = format!("{q:?}");
        assert!(!dbg.contains("Ann") && !dbg.contains("secret"));
    }
}
