//! Everything that talks to Windows: drives, Recycle Bin, elevation,
//! notifications, autostart and Task Scheduler. Non-Windows builds get
//! harmless stubs so the engine can be developed and tested anywhere.

use crate::config::{Config, Lang, Schedule};
use crate::scanner::Stats;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: PathBuf,
    pub total: u64,
    pub free: u64,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
    pub fn letter(&self) -> String {
        self.root
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_string()
    }
}

pub const TASK_AUTOCLEAN: &str = "WinCleaner\\AutoClean";
pub const TASK_REMINDER: &str = "WinCleaner\\Reminder";
#[cfg(windows)]
const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// Translates "every N minutes" into the closest `schtasks` (`/SC`, `/MO`) pair.
pub fn schtasks_interval(total_minutes: u64) -> (&'static str, u64) {
    let m = total_minutes.max(1);
    if m < 60 {
        ("MINUTE", m)
    } else if m < 24 * 60 {
        ("HOURLY", ((m + 30) / 60).clamp(1, 23))
    } else {
        ("DAILY", ((m + 720) / 1440).clamp(1, 365))
    }
}

/// Registers / removes everything the config asks for (startup entry + scheduled tasks).
pub fn apply_system_settings(cfg: &Config) {
    set_autostart(cfg.run_at_startup && (cfg.startup_scan || cfg.startup_notify));
    apply_task(TASK_AUTOCLEAN, "--auto-clean", &cfg.auto_clean);
    apply_task(TASK_REMINDER, "--remind", &cfg.reminder);
}

fn apply_task(name: &str, arg: &str, s: &Schedule) {
    if s.enabled {
        let (sc, mo) = schtasks_interval(s.total_minutes());
        create_task(name, arg, sc, mo);
    } else {
        delete_task(name);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        SHEmptyRecycleBinW, SHFILEOPSTRUCTW, SHFileOperationW, SHQUERYRBINFO, SHQueryRecycleBinW,
        ShellExecuteW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const DRIVE_FIXED: u32 = 3;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn run_hidden(cmd: &str, args: &[&str]) -> bool {
        Command::new(cmd)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn system_language() -> Lang {
        // SAFETY: plain query without arguments.
        let id = unsafe { GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x19 {
            Lang::Ru
        } else {
            Lang::En
        }
    }

    pub fn fixed_drives() -> Vec<Drive> {
        // SAFETY: plain query without arguments.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let root = PathBuf::from(format!("{}:\\", (b'A' + i) as char));
                let w = wide(&root);
                // SAFETY: `w` is a valid NUL-terminated UTF-16 string.
                if unsafe { GetDriveTypeW(w.as_ptr()) } != DRIVE_FIXED {
                    return None;
                }
                let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
                // SAFETY: pointers reference live locals.
                let ok =
                    unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
                (ok != 0).then_some(Drive { root, total, free })
            })
            .collect()
    }

    pub fn recycle_bin_size(root: &Path) -> Stats {
        let w = wide(root);
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        // SAFETY: `w` is NUL-terminated and `info` is a correctly sized, live struct.
        let hr = unsafe { SHQueryRecycleBinW(w.as_ptr(), &mut info) };
        if hr == 0 {
            Stats {
                bytes: info.i64Size.max(0) as u64,
                files: info.i64NumItems.max(0) as u64,
            }
        } else {
            Stats::default()
        }
    }

    pub fn empty_recycle_bin(root: &Path) -> bool {
        const FLAGS: u32 = 0x1 | 0x2 | 0x4; // no confirmation, no progress UI, no sound
        let w = wide(root);
        // SAFETY: `w` is NUL-terminated; a null window handle is allowed.
        unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), w.as_ptr(), FLAGS) == 0 }
    }

    /// Moves one file to the Recycle Bin (never deletes it for good: when Windows cannot
    /// recycle it, the file stays where it is and `false` is returned).
    pub fn recycle(path: &Path) -> bool {
        use std::sync::Mutex;
        // One shell operation at a time: the shell is not built for parallel callers.
        static LOCK: Mutex<()> = Mutex::new(());
        if !path.is_absolute() {
            return false;
        }
        // pFrom is a list of paths, each NUL-terminated, ended by an extra NUL.
        let mut from = wide(path);
        from.push(0);
        let mut op = SHFILEOPSTRUCTW {
            hwnd: std::ptr::null_mut(),
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            pTo: std::ptr::null(),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as _,
            fAnyOperationsAborted: 0,
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: std::ptr::null(),
        };
        let _guard = LOCK.lock();
        // SAFETY: `op` points at a live, fully initialised struct and `from` is a
        // double-NUL-terminated UTF-16 list that outlives the call.
        let rc = unsafe { SHFileOperationW(&mut op) };
        rc == 0 && op.fAnyOperationsAborted == 0 && !path.exists()
    }

    /// Opens the Recycle Bin in Explorer.
    pub fn open_recycle_bin() {
        let _ = std::process::Command::new("explorer.exe")
            .arg("shell:RecycleBinFolder")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    /// Native "choose a folder" dialog. Blocks until the user answers: call from a thread.
    pub fn pick_folder(title: &str, start: Option<&Path>) -> Option<PathBuf> {
        let mut d = rfd::FileDialog::new().set_title(title);
        if let Some(s) = start.filter(|s| s.is_dir()) {
            d = d.set_directory(s);
        }
        d.pick_folder()
    }

    /// `true` when Windows has "animation effects" switched off.
    pub fn reduce_motion() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW;
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut on: i32 = 1;
        // SAFETY: the pointer is a valid, writable BOOL for the duration of the call.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut on as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && on == 0
    }

    /// Seconds to add to UTC to get local wall-clock time (DST included).
    pub fn local_offset_secs() -> i64 {
        use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        // SAFETY: a zeroed TIME_ZONE_INFORMATION is a valid out-parameter.
        let mut tz: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
        let kind = unsafe { GetTimeZoneInformation(&mut tz) };
        let extra = if kind == 2 {
            tz.DaylightBias
        } else {
            tz.StandardBias
        };
        -i64::from(tz.Bias + extra) * 60
    }

    pub fn is_elevated() -> bool {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: out-pointers reference live locals; the handle is closed below.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                (&mut e as *mut TOKEN_ELEVATION).cast(),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            );
            CloseHandle(token);
            ok != 0 && e.TokenIsElevated != 0
        }
    }

    /// Starts a fresh elevated copy of this program. Returns `true` if the user accepted the UAC prompt.
    pub fn relaunch_as_admin() -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let (verb, file) = (wide("runas"), wide(exe));
        // SAFETY: all strings are NUL-terminated and outlive the call.
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        (r as usize) > 32
    }

    pub fn notify(title: &str, body: &str) {
        use tauri_winrt_notification::{Duration, Toast};
        let _ = Toast::new(Toast::POWERSHELL_APP_ID)
            .title(title)
            .text1(body)
            .duration(Duration::Long)
            .show();
    }

    pub fn set_autostart(on: bool) {
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --startup", exe.display());
                run_hidden(
                    "reg",
                    &[
                        "add",
                        RUN_KEY,
                        "/v",
                        "WinCleaner",
                        "/t",
                        "REG_SZ",
                        "/d",
                        &cmd,
                        "/f",
                    ],
                );
            }
        } else {
            run_hidden("reg", &["delete", RUN_KEY, "/v", "WinCleaner", "/f"]);
        }
    }

    pub fn create_task(name: &str, arg: &str, sc: &str, mo: u64) -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let tr = format!("\"{}\" {arg}", exe.display());
        let mo = mo.to_string();
        let mut args = vec![
            "/Create", "/TN", name, "/TR", &tr, "/SC", sc, "/MO", &mo, "/F",
        ];
        if is_elevated() {
            args.extend(["/RL", "HIGHEST"]);
        }
        run_hidden("schtasks", &args)
    }

    pub fn delete_task(name: &str) {
        run_hidden("schtasks", &["/Delete", "/TN", name, "/F"]);
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn system_language() -> Lang {
        match std::env::var("LANG") {
            Ok(l) if l.starts_with("ru") => Lang::Ru,
            _ => Lang::En,
        }
    }
    /// Development stand-in: one fake drive so the interface can be tried on Linux.
    pub fn fixed_drives() -> Vec<Drive> {
        const GB: u64 = 1 << 30;
        vec![Drive {
            root: PathBuf::from("/"),
            total: 476 * GB,
            free: 64 * GB,
        }]
    }
    pub fn recycle_bin_size(_: &Path) -> Stats {
        Stats::default()
    }
    pub fn empty_recycle_bin(_: &Path) -> bool {
        true
    }
    /// Development stand-in for the Recycle Bin: the freedesktop trash folder. Never
    /// deletes for good.
    pub fn recycle(path: &Path) -> bool {
        let root = std::env::var_os("WINCLEANER_TRASH")
            .map(PathBuf::from)
            .or_else(|| dirs::data_dir().map(|d| d.join("Trash")));
        root.is_some_and(|r| trash_into(&r, path))
    }
    pub fn open_recycle_bin() {}
    /// No native dialog on development builds.
    pub fn pick_folder(_title: &str, _start: Option<&Path>) -> Option<PathBuf> {
        None
    }
    pub fn reduce_motion() -> bool {
        false
    }

    pub fn local_offset_secs() -> i64 {
        0
    }

    pub fn is_elevated() -> bool {
        false
    }
    pub fn relaunch_as_admin() -> bool {
        false
    }
    pub fn notify(title: &str, body: &str) {
        eprintln!("[notification] {title}: {body}");
    }
    pub fn set_autostart(_: bool) {}
    pub fn create_task(_: &str, _: &str, _: &str, _: u64) -> bool {
        false
    }
    pub fn delete_task(_: &str) {}
}

/// Moves `path` into a freedesktop-style trash folder (`files/` + `info/`). Used by the
/// non-Windows development build; the file is never deleted, only moved.
pub fn trash_into(trash: &Path, path: &Path) -> bool {
    use std::fs;
    let Ok(abs) = path.canonicalize() else {
        return false;
    };
    let (files, info) = (trash.join("files"), trash.join("info"));
    if fs::create_dir_all(&files).is_err() || fs::create_dir_all(&info).is_err() {
        return false;
    }
    let base = abs
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let mut name = base.clone();
    let mut n = 0;
    while files.join(&name).exists() || info.join(format!("{name}.trashinfo")).exists() {
        n += 1;
        name = format!("{base}.{n}");
    }
    let enc: String = abs
        .to_string_lossy()
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    let stamp = Config::now_unix();
    let meta = format!("[Trash Info]\nPath={enc}\nDeletionDate={stamp}\n");
    let info_file = info.join(format!("{name}.trashinfo"));
    if fs::write(&info_file, meta).is_err() {
        return false;
    }
    let dst = files.join(&name);
    let moved = fs::rename(&abs, &dst).is_ok()
        || (fs::copy(&abs, &dst).is_ok() && {
            let gone = fs::remove_file(&abs).is_ok();
            if !gone {
                let _ = fs::remove_file(&dst);
            }
            gone
        });
    if !moved {
        let _ = fs::remove_file(&info_file);
    }
    moved
}

pub use imp::*;

/// Downloads an HTTPS URL with the system `curl` (bundled with Windows 10+), capped in size
/// and time. No extra HTTP stack is linked into the program. `None` on any failure.
pub fn curl_https(url: &str, max_bytes: u64, max_secs: u32) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut cmd = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--max-time",
        &max_secs.to_string(),
        "--max-filesize",
        &max_bytes.to_string(),
        url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    out.status.success().then_some(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::schtasks_interval as iv;

    #[test]
    fn trash_moves_and_records_but_never_deletes() {
        let d = std::env::temp_dir().join(format!("wc-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (f, trash) = (d.join("a b.txt"), d.join("trash"));
        std::fs::write(&f, b"data").unwrap();
        assert!(super::trash_into(&trash, &f));
        assert!(!f.exists());
        assert_eq!(std::fs::read(trash.join("files/a b.txt")).unwrap(), b"data");
        let info = std::fs::read_to_string(trash.join("info/a b.txt.trashinfo")).unwrap();
        assert!(info.contains("a%20b.txt"));
        // same name again must not overwrite the first one
        std::fs::write(&f, b"two").unwrap();
        assert!(super::trash_into(&trash, &f));
        assert_eq!(
            std::fs::read(trash.join("files/a b.txt.1")).unwrap(),
            b"two"
        );
        // a missing file is a failure, not a panic
        assert!(!super::trash_into(&trash, &d.join("nope")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn interval_mapping() {
        assert_eq!(iv(30), ("MINUTE", 30));
        assert_eq!(iv(60), ("HOURLY", 1));
        assert_eq!(iv(6 * 60), ("HOURLY", 6));
        assert_eq!(iv(23 * 60), ("HOURLY", 23));
        assert_eq!(iv(24 * 60), ("DAILY", 1));
        assert_eq!(iv(3 * 24 * 60), ("DAILY", 3));
        assert_eq!(iv(0), ("MINUTE", 1));
    }
}
