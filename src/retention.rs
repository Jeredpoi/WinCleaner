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
    /// The folder is (or resolves through) a symlink / junction.
    Link,
    /// A cloud-sync folder: deleting here would delete the cloud copy too.
    SyncFolder,
    /// Retention shorter than one hour would wipe files that are still in use.
    TooShort,
    /// A rule that deletes without asking must be confirmed by the user once.
    NotConfirmed,
    /// Personal folders (Documents, Desktop, Pictures, Videos, Music, Downloads) need a
    /// file-type mask or an age of at least one day before they may be cleaned silently.
    PersonalTooBroad,
}

fn norm(p: &Path) -> String {
    crate::util::norm_path(p)
}

/// `true` for drive roots, `C:\Users`, a user profile root, or the top of a system
/// folder. Unlike [`is_protected`] it allows *sub*folders (`C:\Windows\Temp`), so it
/// is the check for built-in targets that come from environment variables: a broken
/// `%TEMP%` such as `C:\` must never turn into "delete everything".
pub fn is_root_like(path: &Path) -> bool {
    let n = norm(path);
    let b = n.as_bytes();
    if n.is_empty() || (n.len() == 2 && b[1] == b':') {
        return true;
    }
    let has_drive = n.len() >= 3 && b[1] == b':' && b[2] == b'/';
    let rest = if has_drive {
        &n[3..]
    } else {
        n.trim_start_matches('/')
    };
    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match parts.as_slice() {
        [] => true,
        [first] => {
            has_drive
                && [
                    "windows",
                    "program files",
                    "program files (x86)",
                    "programdata",
                    "users",
                ]
                .contains(first)
        }
        [first, _] => *first == if has_drive { "users" } else { "home" },
        _ => false,
    }
}

fn is_sync_folder(path: &Path) -> bool {
    norm(path).split('/').any(|c| {
        [
            "onedrive",
            "dropbox",
            "google drive",
            "icloud",
            "yandex.disk",
            "mega",
        ]
        .iter()
        .any(|p| c.starts_with(p))
    })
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
    } else if is_sync_folder(path) {
        Err(RuleError::SyncFolder)
    } else {
        Ok(())
    }
}

/// `true` for folders inside a user's Documents, Desktop, Pictures, Videos, Music or
/// Downloads (the folders themselves are already [`is_protected`]).
pub fn is_personal_subtree(path: &Path) -> bool {
    let n = norm(path);
    let b = n.as_bytes();
    let has_drive = n.len() >= 3 && b[1] == b':' && b[2] == b'/';
    let rest = if has_drive {
        &n[3..]
    } else {
        n.trim_start_matches('/')
    };
    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    let home = if has_drive { "users" } else { "home" };
    parts.len() >= 3
        && parts[0] == home
        && [
            "documents",
            "desktop",
            "pictures",
            "videos",
            "music",
            "downloads",
        ]
        .contains(&parts[2])
}

/// Extra checks for a rule that deletes in the background without asking.
pub fn validate_silent(rule: &crate::config::RetentionRule) -> Result<(), RuleError> {
    if !rule.silent_confirmed {
        return Err(RuleError::NotConfirmed);
    }
    let canon = std::fs::canonicalize(&rule.folder).unwrap_or_else(|_| rule.folder.clone());
    let personal = is_personal_subtree(&rule.folder) || is_personal_subtree(&canon);
    if personal && rule.patterns.is_empty() && rule.older_than_minutes() < 24 * 60 {
        return Err(RuleError::PersonalTooBroad);
    }
    Ok(())
}

/// Full check of a user rule; returns the canonical folder the rule will really use.
/// Both the path as typed and the resolved path must pass, so a junction pointing at
/// `C:\Windows` is caught, and the rule can't change meaning later via `..`.
pub fn validate_rule(rule: &crate::config::RetentionRule) -> Result<std::path::PathBuf, RuleError> {
    if rule.older_than_minutes() < 60 {
        return Err(RuleError::TooShort);
    }
    validate_folder(&rule.folder)?;
    let meta = std::fs::symlink_metadata(&rule.folder).map_err(|_| RuleError::NotAFolder)?;
    if meta.file_type().is_symlink() {
        return Err(RuleError::Link);
    }
    if !meta.is_dir() {
        return Err(RuleError::NotAFolder);
    }
    let canon = std::fs::canonicalize(&rule.folder).map_err(|_| RuleError::NotAFolder)?;
    validate_folder(&canon)?;
    Ok(canon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> bool {
        is_protected(Path::new(s))
    }

    #[test]
    fn silent_rules_need_confirmation_and_care_in_personal_folders() {
        use crate::config::RetentionRule;
        let mut r = RetentionRule {
            folder: "C:\\Users\\Ann\\Documents\\Work".into(),
            older_than: 3,
            unit: crate::config::Unit::Hours,
            silent: true,
            ..RetentionRule::default()
        };
        assert!(is_personal_subtree(&r.folder));
        assert!(!is_personal_subtree(Path::new("D:\\Recordings")));
        assert_eq!(validate_silent(&r), Err(RuleError::NotConfirmed));
        r.silent_confirmed = true;
        assert_eq!(validate_silent(&r), Err(RuleError::PersonalTooBroad));
        r.patterns = vec!["*.tmp".into()];
        assert_eq!(validate_silent(&r), Ok(()));
        r.patterns.clear();
        r.older_than = 2;
        r.unit = crate::config::Unit::Days;
        assert_eq!(validate_silent(&r), Ok(()));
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
    fn root_like_only_blocks_roots() {
        for s in [
            "C:\\",
            "/",
            "C:\\Users",
            "C:\\Users\\Ann",
            "C:\\Windows",
            "\\\\?\\C:\\",
        ] {
            assert!(is_root_like(Path::new(s)), "{s}");
        }
        for s in [
            "C:\\Windows\\Temp",
            "C:\\Users\\Ann\\AppData\\Local\\Temp",
            "D:\\cache",
        ] {
            assert!(!is_root_like(Path::new(s)), "{s}");
        }
    }

    #[test]
    fn rejects_sync_folders_and_short_retention() {
        assert_eq!(
            validate_folder(Path::new("C:\\Users\\Ann\\OneDrive\\Videos")),
            Err(RuleError::SyncFolder)
        );
        let d = std::env::temp_dir().join(format!("wc-rule-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut r = crate::config::RetentionRule {
            id: "x".into(),
            folder: d.clone(),
            ..Default::default()
        };
        assert!(validate_rule(&r).is_ok());
        r.older_than = 0;
        assert_eq!(validate_rule(&r), Err(RuleError::TooShort));
        r.older_than = 30;
        r.unit = crate::config::Unit::Minutes;
        assert_eq!(validate_rule(&r), Err(RuleError::TooShort));
        #[cfg(unix)]
        {
            let link = d.with_extension("lnk");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&d, &link).unwrap();
            r.older_than = 3;
            r.unit = crate::config::Unit::Days;
            r.folder = link.clone();
            assert_eq!(validate_rule(&r), Err(RuleError::Link));
            let _ = std::fs::remove_file(link);
        }
        let _ = std::fs::remove_dir_all(&d);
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
