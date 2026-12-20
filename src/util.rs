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
