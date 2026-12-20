//! Small shared helpers.

pub fn fmt_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    match i {
        0 => format!("{b} B"),
        1 | 2 => format!("{v:.0} {}", U[i]),
        _ => format!("{v:.2} {}", U[i]),
    }
}

/// Lower-cased, `/`-separated path without the `\\?\` prefix or trailing slash.
pub fn norm_path(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").to_lowercase();
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    s.trim_end_matches('/').to_string()
}

/// Case-insensitive wildcard match supporting `*` and `?`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob_match("*.mp4", "Video.MP4"));
        assert!(glob_match("rec_??.mkv", "rec_01.mkv"));
        assert!(glob_match("*", "anything"));
        assert!(!glob_match("*.mp4", "video.mp4.txt"));
        assert!(!glob_match("a?c", "ac"));
        assert!(glob_match("cam*2024*", "cam_front_2024-05.avi"));
    }

    #[test]
    fn bytes() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1536 * 1024 * 1024), "1.50 GB");
    }
}

/// Civil date (year, month, day) of a day count since 1970-01-01.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// `dd.mm` of a unix time shifted by `offset` seconds (local time).
pub fn fmt_day(unix: u64, offset: i64) -> String {
    let (_, m, d) = civil((unix as i64 + offset).div_euclid(86_400));
    format!("{d:02}.{m:02}")
}

/// `dd.mm.yyyy`.
pub fn fmt_date(unix: u64, offset: i64) -> String {
    let (y, m, d) = civil((unix as i64 + offset).div_euclid(86_400));
    format!("{d:02}.{m:02}.{y}")
}

/// `HH:MM`.
pub fn fmt_hm(unix: u64, offset: i64) -> String {
    let s = (unix as i64 + offset).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

#[cfg(test)]
mod date_tests {
    use super::*;

    #[test]
    fn dates() {
        // 2026-12-20 09:42:00 UTC
        let t = 1_797_759_720;
        assert_eq!(fmt_date(t, 0), "20.12.2026");
        assert_eq!(fmt_day(t, 0), "20.12");
        assert_eq!(fmt_hm(t, 0), "09:42");
        assert_eq!(fmt_hm(t, 3 * 3600), "12:42");
        assert_eq!(fmt_date(0, 0), "01.01.1970");
    }
}

/// Localised size: `19,4 ГБ` / `19.4 GB` (one decimal from GB up, none below).
pub fn fmt_size(ru: bool, b: u64) -> String {
    const RU: [&str; 5] = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    const EN: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    let unit = if ru { RU[i] } else { EN[i] };
    if i >= 3 {
        let s = format!("{v:.1}");
        format!("{} {unit}", if ru { s.replace('.', ",") } else { s })
    } else {
        format!("{v:.0} {unit}")
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(fmt_size(true, 0), "0 Б");
        assert_eq!(fmt_size(true, 612 * 1024 * 1024), "612 МБ");
        assert_eq!(
            fmt_size(true, 5 * 1024 * 1024 * 1024 + 900 * 1024 * 1024),
            "5,9 ГБ"
        );
        assert_eq!(fmt_size(false, 1536 * 1024 * 1024), "1.5 GB");
    }
}
