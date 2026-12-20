//! Self-update from GitHub Releases.
//!
//! The app asks the GitHub API for the latest release, compares its version with its own,
//! and — only when the user agrees — downloads the installer, verifies its SHA-256 against the
//! checksum published next to it and runs it silently. The installer closes the running
//! program, replaces the files and starts WinCleaner again.
//!
//! Trust: the download comes over HTTPS from this repository's releases only (the URL is
//! checked before use). The checksum catches corrupted or truncated downloads; the installer
//! is not code-signed yet, so authenticity rests on GitHub's HTTPS and the repository account.

use crate::catalog::sha256_hex;
use serde::Deserialize;
use std::path::PathBuf;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST_API: &str = "https://api.github.com/repos/Jeredpoi/WinCleaner/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/Jeredpoi/WinCleaner/releases/download/";
const MAX_INSTALLER: u64 = 80 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub installer_url: String,
    pub sha_url: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// `"v1.2.3"` / `"1.2"` → `(1, 2, 3)`; `None` when it is not a plain dotted version.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let s = s.split(['-', '+']).next()?;
    let mut it = s.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().map_or(Some(0), |x| x.parse().ok())?;
    let c = it.next().map_or(Some(0), |x| x.parse().ok())?;
    it.next().is_none().then_some((a, b, c))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse_version(candidate), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// Picks the installer + checksum out of a GitHub release JSON; `None` if it is not an
/// installable newer release.
pub fn parse_release(json: &str, current: &str) -> Option<Release> {
    let r: ApiRelease = serde_json::from_str(json).ok()?;
    if r.draft || r.prerelease || !is_newer(&r.tag_name, current) {
        return None;
    }
    let setup = r
        .assets
        .iter()
        .find(|a| a.name.starts_with("WinCleaner-Setup") && a.name.ends_with(".exe"))?;
    let sha = r
        .assets
        .iter()
        .find(|a| a.name == format!("{}.sha256", setup.name))?;
    // Only this repository's release downloads are ever fetched.
    if !setup.browser_download_url.starts_with(DOWNLOAD_PREFIX)
        || !sha.browser_download_url.starts_with(DOWNLOAD_PREFIX)
    {
        return None;
    }
    Some(Release {
        version: r.tag_name.trim_start_matches(['v', 'V']).to_string(),
        notes: r.body,
        installer_url: setup.browser_download_url.clone(),
        sha_url: sha.browser_download_url.clone(),
        size: setup.size,
    })
}

/// Asks GitHub for a newer release. `Ok(None)` means "you are up to date".
pub fn check() -> Result<Option<Release>, String> {
    let body = crate::sys::curl_https(LATEST_API, 2 * 1024 * 1024, 20)
        .ok_or_else(|| "no connection to GitHub".to_string())?;
    let text = String::from_utf8(body).map_err(|_| "unreadable answer".to_string())?;
    Ok(parse_release(&text, CURRENT))
}

/// Downloads and verifies the installer; returns its path.
pub fn download(rel: &Release) -> Result<PathBuf, String> {
    if !rel.installer_url.starts_with(DOWNLOAD_PREFIX) || !rel.sha_url.starts_with(DOWNLOAD_PREFIX)
    {
        return Err("untrusted download address".into());
    }
    let sha = crate::sys::curl_https(&rel.sha_url, 4096, 20)
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(|| "checksum is unavailable".to_string())?;
    let want = sha.split_whitespace().next().unwrap_or("").to_lowercase();
    if want.len() != 64 {
        return Err("malformed checksum".into());
    }
    let bytes = crate::sys::curl_https(&rel.installer_url, MAX_INSTALLER, 600)
        .ok_or_else(|| "download failed".to_string())?;
    if sha256_hex(&bytes) != want {
        return Err("checksum mismatch — the download was discarded".into());
    }
    let dir = std::env::temp_dir().join("WinCleaner-update");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("WinCleaner-Setup-{}.exe", rel.version));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Starts the installer silently (it restarts WinCleaner when done). The caller must exit
/// right after so the installer can replace the program file.
pub fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new(path);
    cmd.args([
        "/SILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/CLOSEAPPLICATIONS",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008); // DETACHED_PROCESS
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "tag_name": "v0.3.0", "draft": false, "prerelease": false, "body": "Notes",
      "assets": [
        {"name":"WinCleaner-Setup-0.3.0.exe","browser_download_url":"https://github.com/Jeredpoi/WinCleaner/releases/download/v0.3.0/WinCleaner-Setup-0.3.0.exe","size":9000000},
        {"name":"WinCleaner-Setup-0.3.0.exe.sha256","browser_download_url":"https://github.com/Jeredpoi/WinCleaner/releases/download/v0.3.0/WinCleaner-Setup-0.3.0.exe.sha256","size":90}
      ]}"#;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.99"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
        assert_eq!(parse_version("v1.2.3-beta"), Some((1, 2, 3)));
    }

    #[test]
    fn newer_release_is_parsed() {
        let r = parse_release(SAMPLE, "0.2.0").unwrap();
        assert_eq!(r.version, "0.3.0");
        assert!(r.installer_url.ends_with("Setup-0.3.0.exe"));
        assert!(parse_release(SAMPLE, "0.3.0").is_none());
        assert!(parse_release(SAMPLE, "1.0.0").is_none());
    }

    #[test]
    fn foreign_or_incomplete_releases_are_refused() {
        let evil = SAMPLE.replace("github.com/Jeredpoi", "evil.example/Jeredpoi");
        assert!(parse_release(&evil, "0.2.0").is_none());
        let no_sha = SAMPLE.replace(".exe.sha256", ".exe.txt");
        assert!(parse_release(&no_sha, "0.2.0").is_none());
        let pre = SAMPLE.replace("\"prerelease\": false", "\"prerelease\": true");
        assert!(parse_release(&pre, "0.2.0").is_none());
        assert!(parse_release("not json", "0.2.0").is_none());
    }
}
