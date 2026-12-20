//! The selection model of the results screen, kept free of any drawing so it can be
//! tested: what is ticked, what the headline says, what the presets do.
//!
//! One rule governs everything: the headline number and the Clean button are always
//! exactly [`Totals::sel_bytes`] — what will be deleted when the button is pressed.

use super::Row;
use crate::rules::{Special, Trust};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    /// Only what is certainly safe.
    Safe,
    /// Safe + categories that need a look.
    Plus,
    /// Everything that can be selected, including the shown big files.
    All,
    None,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Totals {
    /// Everything that could be selected (Safe + Review), review-only categories in full.
    pub found_bytes: u64,
    pub found_files: u64,
    pub found_cats: usize,
    pub safe_bytes: u64,
    pub review_bytes: u64,
    /// Part of `review_bytes` that sits in review-only categories (big files…).
    pub listed_bytes: u64,
    pub protected_bytes: u64,
    pub safe_sel: u64,
    pub review_sel: u64,
    pub sel_bytes: u64,
    pub sel_files: u64,
    pub sel_cats: usize,
    /// Whether anything of the Review level is ticked (drives the quarantine hint).
    pub review_on: bool,
}

pub fn is_listed(r: &Row) -> bool {
    r.cat.special == Special::ReviewOnly
}

/// Bytes/files ticked inside one review-only row (loaded files only).
pub fn file_selection(r: &Row) -> (u64, u64) {
    r.files.as_ref().map_or((0, 0), |fs| {
        fs.iter()
            .filter(|f| f.on && f.trust != Trust::Low)
            .fold((0, 0), |(b, n), f| (b + f.info.size, n + 1))
    })
}

pub fn totals(rows: &[Row]) -> Totals {
    let mut t = Totals::default();
    for r in rows.iter().filter(|r| r.stats.bytes > 0) {
        let b = r.stats.bytes;
        match r.cat.trust {
            Trust::Low => {
                t.protected_bytes += b;
                continue;
            }
            Trust::High => t.safe_bytes += b,
            Trust::Medium => t.review_bytes += b,
        }
        t.found_bytes += b;
        t.found_files += r.stats.files;
        t.found_cats += 1;
        if is_listed(r) {
            t.listed_bytes += b;
            let (sb, sn) = file_selection(r);
            if sn > 0 {
                t.sel_bytes += sb;
                t.sel_files += sn;
                t.sel_cats += 1;
                t.review_sel += sb;
                t.review_on = true;
            }
        } else if r.on {
            t.sel_bytes += b;
            t.sel_files += r.stats.files;
            t.sel_cats += 1;
            match r.cat.trust {
                Trust::High => t.safe_sel += b,
                _ => {
                    t.review_sel += b;
                    t.review_on = true;
                }
            }
        }
    }
    t
}

/// The Recycle Bin is emptied for good: it is only ticked by "All" or by hand.
fn wants(r: &Row, preset: Preset) -> bool {
    let plain = r.cat.special == Special::None;
    match preset {
        Preset::Safe => r.cat.trust == Trust::High && plain,
        Preset::Plus => plain,
        Preset::All => true,
        Preset::None => false,
    }
}

/// Ticks whole categories and (for `All`) the files of review-only categories.
/// Files that are not loaded yet are marked with `want_all`; they are ticked on arrival.
pub fn apply(rows: &mut [Row], preset: Preset) {
    for r in rows.iter_mut() {
        let selectable = r.cat.trust != Trust::Low;
        if is_listed(r) {
            let all = preset == Preset::All && selectable && r.stats.bytes > 0;
            r.want_all = all;
            if let Some(fs) = r.files.as_mut() {
                for f in fs.iter_mut() {
                    f.on = all && f.trust != Trust::Low;
                }
            }
            continue;
        }
        r.on = selectable && wants(r, preset);
    }
}

/// Which preset the current ticks equal (`None` = a custom selection).
pub fn detect(rows: &[Row]) -> Option<Preset> {
    let t = totals(rows);
    if t.sel_bytes == 0 && !rows.iter().any(|r| r.want_all) {
        return Some(Preset::None);
    }
    let cats_match = |want: &dyn Fn(&Row) -> bool| {
        rows.iter()
            .filter(|r| !is_listed(r) && r.stats.bytes > 0 && r.cat.trust != Trust::Low)
            .all(|r| r.on == want(r))
    };
    let no_files = rows
        .iter()
        .filter(|r| is_listed(r))
        .all(|r| !r.want_all && file_selection(r).1 == 0);
    if no_files && cats_match(&|r| wants(r, Preset::Safe)) {
        return Some(Preset::Safe);
    }
    if no_files && cats_match(&|r| wants(r, Preset::Plus)) {
        return Some(Preset::Plus);
    }
    let all_files = rows
        .iter()
        .filter(|r| is_listed(r) && r.stats.bytes > 0 && r.cat.trust != Trust::Low)
        .all(|r| {
            r.want_all
                || r.files
                    .as_ref()
                    .is_some_and(|fs| fs.iter().all(|f| f.on || f.trust == Trust::Low))
        });
    if all_files && cats_match(&|_| true) {
        return Some(Preset::All);
    }
    None
}

/// Ticks `on` for the files of one review-only row; `safe_only` limits it to Safe files.
pub fn set_files(r: &mut Row, on: bool, safe_only: bool) {
    r.want_all = false;
    if let Some(fs) = r.files.as_mut() {
        for f in fs.iter_mut().filter(|f| f.trust != Trust::Low) {
            f.on = on && (!safe_only || f.trust == Trust::High);
        }
    }
}

/// Called when the file list of a review-only row arrives.
pub fn files_arrived(r: &mut Row) {
    if r.want_all {
        set_files(r, true, false);
        r.want_all = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::FileRow;
    use crate::rules::{Category, Group, Source};
    use crate::scanner::{FileInfo, Stats};
    use std::path::PathBuf;

    fn row(id: &str, trust: Trust, special: Special, bytes: u64) -> Row {
        let on = trust == Trust::High && matches!(special, Special::None);
        Row {
            cat: Category {
                id: id.into(),
                group: Group::System,
                trust,
                source: Source::Builtin,
                needs_admin: false,
                special,
                targets: vec![],
            },
            stats: Stats { bytes, files: 2 },
            on,
            open: false,
            scanned: true,
            places: None,
            files: None,
            loading: false,
            cleaned: None,
            appeared: 0.0,
            file_limit: 60,
            want_all: false,
        }
    }

    fn file(name: &str, size: u64, trust: Trust, on: bool) -> FileRow {
        FileRow {
            info: FileInfo {
                path: PathBuf::from(name),
                size,
            },
            trust,
            on,
            reason: None,
        }
    }

    fn sample() -> Vec<Row> {
        let mut big = row("large_files", Trust::Medium, Special::ReviewOnly, 1000);
        big.files = Some(vec![
            file("a.iso", 600, Trust::Medium, false),
            file("b.dmp", 300, Trust::High, false),
            file("c.sys", 100, Trust::Low, false),
        ]);
        vec![
            row("cache", Trust::High, Special::None, 100),
            row("temp", Trust::Medium, Special::None, 50),
            row("locked", Trust::Low, Special::None, 7),
            big,
        ]
    }

    #[test]
    fn headline_is_what_will_be_deleted() {
        let mut rows = sample();
        apply(&mut rows, Preset::Safe);
        let t = totals(&rows);
        assert_eq!(t.sel_bytes, 100);
        assert_eq!(t.found_bytes, 1150);
        assert_eq!(t.protected_bytes, 7);
        assert_eq!(detect(&rows), Some(Preset::Safe));
        apply(&mut rows, Preset::Plus);
        assert_eq!(totals(&rows).sel_bytes, 150);
        assert_eq!(detect(&rows), Some(Preset::Plus));
    }

    #[test]
    fn all_ticks_every_visible_file_but_never_protected_ones() {
        let mut rows = sample();
        apply(&mut rows, Preset::All);
        let t = totals(&rows);
        // 100 + 50 + 600 + 300; the protected file (100) and the protected row (7) never count.
        assert_eq!(t.sel_bytes, 1050);
        assert_eq!(detect(&rows), Some(Preset::All));
        apply(&mut rows, Preset::None);
        assert_eq!(totals(&rows).sel_bytes, 0);
        assert_eq!(detect(&rows), Some(Preset::None));
    }

    #[test]
    fn every_visible_file_is_selectable_regardless_of_level() {
        let mut rows = sample();
        set_files(&mut rows[3], true, true);
        assert_eq!(totals(&rows).sel_bytes, 100 + 300);
        assert_eq!(detect(&rows), None);
        set_files(&mut rows[3], true, false);
        assert_eq!(file_selection(&rows[3]), (900, 2));
    }

    #[test]
    fn pending_selection_lands_when_files_arrive() {
        let mut rows = sample();
        let mut big = row("large_files", Trust::Medium, Special::ReviewOnly, 1000);
        big.want_all = true;
        assert_eq!(detect(&[big]), Some(Preset::All));
        let mut r = rows.remove(3);
        r.want_all = true;
        files_arrived(&mut r);
        assert_eq!(file_selection(&r).0, 900);
    }
}
