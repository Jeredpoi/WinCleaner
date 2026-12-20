//! The repository-hosted knowledge base (`data/catalog.txt`).
//!
//! The file ships inside the program as an offline snapshot. With Cloud Intelligence on, the
//! app also downloads newer versions of the very same file from the project repository,
//! checks them against `data/catalog.sha256` and caches them next to the config. Only the
//! catalog is downloaded: nothing about the user's files is ever uploaded, and the catalog is
//! matched locally like every other source.
//!
//! Trust model: the catalog is a *community-grade* source — it can suggest (Medium trust) and
//! agree with other sources, but never approves a deletion alone, and protected locations are
//! refused by the engine whatever the catalog says. The checksum guards against truncated or
//! corrupted downloads; authenticity comes from HTTPS to the repository.

use sha2::{Digest, Sha256};
use std::path::PathBuf;

pub const BUNDLED: &str = include_str!("../data/catalog.txt");
const BASE_URL: &str = "https://raw.githubusercontent.com/Jeredpoi/WinCleaner/main/data/";
const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_AGE_SECS: u64 = 24 * 3600;
const RETRY_SECS: u64 = 6 * 3600;

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `# catalog-version: N` from the file header.
pub fn version(text: &str) -> Option<u32> {
    text.lines()
        .take(40)
        .find_map(|l| l.trim().strip_prefix("# catalog-version:"))
        .and_then(|v| v.trim().parse().ok())
}

/// Keeps only well-formed lines and drops `safe` rules that could match too much: a safe rule
/// must start from an environment variable, so a catalog can never say "everything is safe".
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = t.split('|').collect();
        let ok = match p.first().map(|v| v.trim()) {
            Some("unsafe") => p.len() >= 3,
            Some("safe") => p.len() >= 3 && p[1].trim_start().starts_with('%'),
            _ => false,
        };
        if ok {
            out.push_str(t);
            out.push('\n');
        }
    }
    out
}

/// Checks a downloaded catalog: size, checksum, header and that it has real content.
pub fn verify(body: &str, expected_sha: &str, min_version: u32) -> Result<u32, &'static str> {
    if body.len() > MAX_BYTES {
        return Err("too large");
    }
    let want = expected_sha.split_whitespace().next().unwrap_or("");
    if want.len() != 64 || !sha256_hex(body.as_bytes()).eq_ignore_ascii_case(want) {
        return Err("checksum mismatch");
    }
    let v = version(body).ok_or("no version header")?;
    if v < min_version {
        return Err("older than the current catalog");
    }
    if sanitize(body).lines().count() < 50 {
        return Err("too few rules");
    }
    Ok(v)
}

fn dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("WinCleaner")
        .join("feeds")
}

pub struct Loaded {
    pub text: String,
    pub version: u32,
    pub updated: bool,
}

/// The newest valid catalog: the downloaded copy if it verifies and is not older than the
/// snapshot, otherwise the snapshot compiled into the program.
pub fn load() -> Loaded {
    let bundled_v = version(BUNDLED).unwrap_or(0);
    let cached = std::fs::read_to_string(dir().join("catalog.txt"))
        .ok()
        .zip(std::fs::read_to_string(dir().join("catalog.sha256")).ok())
        .and_then(|(body, sha)| verify(&body, &sha, bundled_v).ok().map(|v| (body, v)));
    match cached {
        Some((text, version)) if version > bundled_v => Loaded {
            text,
            version,
            updated: true,
        },
        _ => Loaded {
            text: BUNDLED.to_string(),
            version: bundled_v,
            updated: false,
        },
    }
}

fn fetch(name: &str) -> Option<String> {
    let out = crate::sys::curl_https(&format!("{BASE_URL}{name}"), MAX_BYTES as u64, 25)?;
    String::from_utf8(out).ok()
}

/// Downloads a newer catalog if one exists (at most once a day; a failed attempt is retried
/// after a few hours). Blocking — call it from a background thread. Returns the new version.
pub fn refresh(now: u64) -> Option<u32> {
    let d = dir();
    let stamp = d.join("catalog.checked");
    // The stamp holds the earliest time of the next attempt.
    let not_before: u64 = std::fs::read_to_string(&stamp)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    if now < not_before {
        return None;
    }
    let _ = std::fs::create_dir_all(&d);
    let current = load().version;
    let result = (|| {
        let sha = fetch("catalog.sha256")?;
        let body = fetch("catalog.txt")?;
        let v = verify(&body, &sha, current + 1).ok()?;
        // Write the body first, the checksum last: a half-written pair never verifies.
        let tmp = d.join("catalog.txt.tmp");
        std::fs::write(&tmp, &body).ok()?;
        std::fs::rename(&tmp, d.join("catalog.txt")).ok()?;
        std::fs::write(d.join("catalog.sha256"), sha.trim()).ok()?;
        Some(v)
    })();
    // A success is rechecked tomorrow, a failure sooner.
    let wait = if result.is_some() {
        MAX_AGE_SECS
    } else {
        RETRY_SECS
    };
    let _ = std::fs::write(&stamp, (now + wait).to_string());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_matches_its_checksum_file() {
        let sha = include_str!("../data/catalog.sha256");
        assert_eq!(verify(BUNDLED, sha, 1), Ok(version(BUNDLED).unwrap()));
    }

    #[test]
    fn rejects_tampered_old_or_tiny_catalogs() {
        let sha = include_str!("../data/catalog.sha256");
        let tampered = format!("{BUNDLED}safe|%AppData%\\Evil|*|RECURSE\n");
        assert_eq!(verify(&tampered, sha, 1), Err("checksum mismatch"));
        assert!(verify(BUNDLED, sha, 99).is_err());
        let tiny = "# catalog-version: 5\nsafe|%AppData%\\X|*|RECURSE\n";
        assert_eq!(
            verify(tiny, &sha256_hex(tiny.as_bytes()), 1),
            Err("too few rules")
        );
        assert_eq!(verify(BUNDLED, "zz", 1), Err("checksum mismatch"));
    }

    #[test]
    fn sanitize_drops_catch_all_safe_rules() {
        let t = "safe|*|*.tmp|RECURSE\nsafe|C:\\Users|*|RECURSE\nsafe|%AppData%\\X|*|RECURSE\nunsafe|*|wallet.dat\nbogus|x|y\n";
        let s = sanitize(t);
        assert_eq!(s.lines().count(), 2);
        assert!(s.contains("unsafe|*|wallet.dat"));
        assert!(!s.contains("*.tmp"));
    }

    #[test]
    fn bundled_catalog_is_substantial_and_clean() {
        assert!(sanitize(BUNDLED).lines().count() > 300);
        // every non-comment line survives sanitising: no dropped (malformed) lines in our own file
        let lines = BUNDLED
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .count();
        assert_eq!(sanitize(BUNDLED).lines().count(), lines);
    }
}
