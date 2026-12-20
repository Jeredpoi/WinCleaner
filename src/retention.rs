//! Safety checks for user-defined folder rules.
//!
//! A retention rule deletes files automatically, so it must never be able to
//! point at the system, a drive root or a whole user profile.

use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum RuleError {
    /// Drive root, Windows, Program Files, user profile root…
    Protected,
    NotAFolder,
}

fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").to_lowercase();
    s.trim_end_matches('/').to_string()
}

/// `true` for locations a rule may never target.
pub fn is_protected(path: &Path) -> bool {
    let n = norm(path);
    let b = n.as_bytes();
    if n.is_empty() || (n.len() == 2 && b[1] == b':') {
        return true; // "/" or a drive root
    }
    let has_drive = n.len() >= 3 && b[1] == b':' && b[2] == b'/';
    let rest = if has_drive {
        &n[3..]
    } else {
        n.trim_start_matches('/')
    };
    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    let Some(first) = parts.first() else {
        return true;
    };
    const WIN: &[&str] = &[
        "windows",
        "program files",
        "program files (x86)",
        "programdata",
        "$recycle.bin",
        "system volume information",
        "recovery",
        "boot",
        "efi",
        "perflogs",
    ];
    const UNIX: &[&str] = &[
        "usr", "etc", "bin", "sbin", "lib", "lib64", "boot", "proc", "sys", "dev", "var", "opt",
        "root",
    ];
    if has_drive && WIN.contains(first) {
        return true;
    }
    if !has_drive && UNIX.contains(first) {
        return true;
    }
    // C:\Users, C:\Users\<name>, C:\Users\<name>\AppData — and the Unix equivalents.
    let home_dir = if has_drive { "users" } else { "home" };
    if *first == home_dir && parts.len() <= 2 {
        return true;
    }
    if has_drive
        && *first == "users"
        && parts.len() == 3
        && matches!(parts[2], "appdata" | "desktop" | "documents" | "downloads")
    {
        return true;
    }
    for var in [
        "USERPROFILE",
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "APPDATA",
        "LOCALAPPDATA",
    ] {
        if let Some(v) = std::env::var_os(var) {
            let v = norm(Path::new(&v));
            if !v.is_empty() && (n == v || (var == "SystemRoot" && n.starts_with(&format!("{v}/"))))
            {
                return true;
            }
        }
    }
    false
}

pub fn validate_folder(path: &Path) -> Result<(), RuleError> {
    if is_protected(path) {
        Err(RuleError::Protected)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> bool {
        is_protected(Path::new(s))
    }

    #[test]
    fn protects_system_locations() {
        for s in [
            "C:\\",
            "c:",
            "/",
            "C:\\Windows",
            "C:\\Windows\\System32",
            "C:\\Program Files",
            "C:\\Program Files (x86)\\Steam",
            "C:\\Users",
            "C:\\Users\\Ann",
            "C:\\Users\\Ann\\",
            "C:\\Users\\Ann\\AppData",
            "C:\\Users\\Ann\\Documents",
            "D:\\",
            "/etc",
            "/home/ann",
            "/usr/lib",
        ] {
            assert!(p(s), "{s} must be protected");
        }
    }

    #[test]
    fn allows_normal_folders() {
        for s in [
            "C:\\Users\\Ann\\Videos\\cams",
            "D:\\Recordings",
            "D:\\Evidence\\2024",
            "C:\\Users\\Ann\\Downloads\\old",
            "/home/ann/videos",
            "/tmp/x",
        ] {
            assert!(!p(s), "{s} must be allowed");
        }
    }
}
