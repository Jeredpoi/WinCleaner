//! Local knowledge bases: what is known to be safe (or never safe) to delete.
//!
//! Everything here is matched **on this machine**. No file name, path or hash is
//! ever sent anywhere, and the databases are indexed once into a compact structure,
//! so a lookup is a handful of hash probes — fast and tiny in memory.
//!
//! Sources:
//! * `WinCleaner rules` — `data/intel.txt`, reviewed through pull requests and compiled in.
//! * `WinCleaner catalog` — `data/catalog.txt`, the big repository-hosted list (see `catalog.rs`).
//! * `Microsoft Disk Cleanup` — the cleanup handlers Windows itself registers.
//! * `Winapp2 community database` — optional `winapp2.ini` placed by the user
//!   (CC BY-SA, so it is read from the user's copy and never redistributed here).

use crate::util::{glob_match, norm_path};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    Safe,
    Unsafe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vote {
    pub source: &'static str,
    /// Authoritative sources (the OS vendor, our reviewed rules) can approve alone;
    /// community sources need a second opinion.
    pub authoritative: bool,
    pub advice: Advice,
}

#[derive(Clone, Debug)]
struct Rule {
    /// Normalised directory glob (`/` separators, lower case, env vars expanded).
    dir: String,
    files: Vec<String>,
    recurse: bool,
    advice: Advice,
}

impl Rule {
    fn any_file(&self) -> bool {
        self.files.iter().any(|f| f == "*" || f == "*.*")
    }
}

/// Rules indexed by the literal directory prefix before the first wildcard.
#[derive(Default)]
pub struct PatternIndex {
    rules: Vec<Rule>,
    by_prefix: HashMap<String, Vec<u32>>,
}

fn literal_prefix(dir: &str) -> &str {
    match dir.find(['*', '?']) {
        None => dir,
        Some(i) => dir[..i].rfind('/').map_or("", |j| &dir[..j]),
    }
}

impl PatternIndex {
    fn push(&mut self, r: Rule) {
        let id = self.rules.len() as u32;
        self.by_prefix
            .entry(literal_prefix(&r.dir).to_string())
            .or_default()
            .push(id);
        self.rules.push(r);
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Verdicts of every rule matching `path` (already normalised).
    fn lookup(&self, path: &str) -> Vec<Advice> {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut out = Vec::new();
        // Every ancestor directory is a possible literal prefix.
        let mut anc = Some(parent);
        let mut keys = vec![""];
        while let Some(a) = anc {
            keys.push(a);
            anc = a.rsplit_once('/').map(|(p, _)| p);
        }
        for key in keys {
            let Some(ids) = self.by_prefix.get(key) else {
                continue;
            };
            for &i in ids {
                let r = &self.rules[i as usize];
                if !(r.any_file() || r.files.iter().any(|f| glob_match(f, name))) {
                    continue;
                }
                let dir_ok = if r.recurse {
                    let mut d = Some(parent);
                    let mut hit = false;
                    while let Some(x) = d {
                        if glob_match(&r.dir, x) {
                            hit = true;
                            break;
                        }
                        d = x.rsplit_once('/').map(|(p, _)| p);
                    }
                    hit
                } else {
                    glob_match(&r.dir, parent)
                };
                if dir_ok {
                    out.push(r.advice);
                }
            }
        }
        out
    }
}

pub struct Source {
    pub name: &'static str,
    pub authoritative: bool,
    pub index: PatternIndex,
}

/// All loaded databases.
#[derive(Default)]
pub struct Db {
    pub sources: Vec<Source>,
}

/// Resolves `%NAME%` for rule paths. `None` drops the rule (unknown variable).
pub type Expand<'a> = &'a dyn Fn(&str) -> Option<String>;

pub fn system_env(name: &str) -> Option<String> {
    let var = match name.to_lowercase().as_str() {
        "appdata" => "APPDATA",
        "localappdata" => "LOCALAPPDATA",
        "programdata" | "commonappdata" => "PROGRAMDATA",
        "programfiles" => "PROGRAMFILES",
        "userprofile" => "USERPROFILE",
        "windir" | "systemroot" => "SYSTEMROOT",
        "temp" => "TEMP",
        "systemdrive" => "SYSTEMDRIVE",
        "public" => "PUBLIC",
        _ => return None,
    };
    std::env::var(var).ok().filter(|v| !v.is_empty())
}

/// Expands every `%VAR%`; `None` if one can't be resolved.
pub fn expand_vars(s: &str, env: Expand) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let j = tail.find('%')?;
        out.push_str(&env(&tail[..j])?);
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn compile(advice: Advice, dir: &str, files: &str, recurse: bool, env: Expand) -> Option<Rule> {
    let dir = expand_vars(dir.trim(), env)?;
    let dir = norm_path(Path::new(&dir));
    if dir.is_empty() {
        return None;
    }
    let files: Vec<String> = files
        .split(';')
        .map(|f| f.trim().to_lowercase())
        .filter(|f| !f.is_empty())
        .collect();
    Some(Rule {
        dir,
        files: if files.is_empty() {
            vec!["*".into()]
        } else {
            files
        },
        recurse,
        advice,
    })
}

/// Parses the reviewed `intel.txt` format.
pub fn parse_rules(text: &str, env: Expand) -> PatternIndex {
    let mut idx = PatternIndex::default();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let p: Vec<&str> = line.split('|').collect();
        if p.len() < 3 {
            continue;
        }
        let advice = match p[0].trim() {
            "safe" => Advice::Safe,
            "unsafe" => Advice::Unsafe,
            _ => continue,
        };
        let recurse = p
            .get(3)
            .is_some_and(|f| f.trim().eq_ignore_ascii_case("RECURSE"));
        if let Some(r) = compile(advice, p[1], p[2], recurse, env) {
            idx.push(r);
        }
    }
    idx
}

/// Parses `winapp2.ini`. Deliberately conservative: only `Default=True` sections,
/// and sections with `Warning`/`ExcludeKey` entries are skipped.
pub fn parse_winapp2(text: &str, env: Expand) -> PatternIndex {
    let mut idx = PatternIndex::default();
    let mut keys: Vec<(String, String, bool)> = Vec::new();
    let (mut default_true, mut risky) = (false, false);
    let flush = |idx: &mut PatternIndex,
                 keys: &mut Vec<(String, String, bool)>,
                 default_true: &mut bool,
                 risky: &mut bool| {
        if *default_true && !*risky {
            for (d, f, rec) in keys.iter() {
                if let Some(r) = compile(Advice::Safe, d, f, *rec, env) {
                    idx.push(r);
                }
            }
        }
        keys.clear();
        *default_true = false;
        *risky = false;
    };
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            flush(&mut idx, &mut keys, &mut default_true, &mut risky);
        } else if let Some((k, v)) = line.split_once('=') {
            let k = k.trim().to_lowercase();
            if k == "default" {
                default_true = v.trim().eq_ignore_ascii_case("true");
            } else if k.starts_with("warning") || k.starts_with("excludekey") {
                risky = true;
            } else if k.starts_with("filekey") {
                let p: Vec<&str> = v.split('|').collect();
                let flags = p.get(2..).unwrap_or(&[]).join("|").to_uppercase();
                let files = p.get(1).copied().unwrap_or("*.*");
                // REMOVESELF would delete the folder itself — not supported, skip such keys.
                if !flags.contains("REMOVESELF") {
                    keys.push((
                        p[0].to_string(),
                        files.to_string(),
                        flags.contains("RECURSE"),
                    ));
                }
            }
        }
    }
    flush(&mut idx, &mut keys, &mut default_true, &mut risky);
    idx
}

/// Disk Cleanup handlers whose folders are safe to offer. An allow-list on purpose:
/// the registry also holds `DownloadsFolder` (the user's Downloads!) and
/// `Previous Installations`, which must never be picked up automatically.
const MS_HANDLERS: &[&str] = &[
    "temporary files",
    "temporary setup files",
    "thumbnail cache",
    "downloaded program files",
    "internet cache files",
    "offline pages files",
    "memory dump files",
    "system error memory dump files",
    "system error minidump files",
    "windows error reporting files",
    "delivery optimization files",
    "old chkdsk files",
    "d3d shader cache",
    "setup log files",
    "windows upgrade log files",
];

/// Parses the output of `reg query …\VolumeCaches /s /v Folder`.
pub fn parse_volume_caches(text: &str, env: Expand) -> PatternIndex {
    let mut idx = PatternIndex::default();
    let mut allowed = false;
    for line in text.lines().map(str::trim_end) {
        if line.starts_with("HKEY_") {
            let name = line.rsplit('\\').next().unwrap_or("").to_lowercase();
            allowed = MS_HANDLERS.contains(&name.as_str());
        } else if allowed {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("Folder") {
                let rest = rest.trim_start();
                let value = rest
                    .strip_prefix("REG_EXPAND_SZ")
                    .or_else(|| rest.strip_prefix("REG_SZ"))
                    .map(str::trim);
                // handlers may list several folders separated by `|`
                for f in value.into_iter().flat_map(|v| v.split('|')) {
                    if let Some(r) = compile(Advice::Safe, f, "*", true, env) {
                        idx.push(r);
                    }
                }
            }
        }
    }
    idx
}

fn config_feed_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("WinCleaner")
        .join("feeds")
}

impl Db {
    /// Loads every available source.
    pub fn load() -> Self {
        let mut db = Db::default();
        db.sources.push(Source {
            name: "WinCleaner rules",
            authoritative: true,
            index: parse_rules(include_str!("../data/intel.txt"), &system_env),
        });
        db.sources.push(Source {
            name: "WinCleaner catalog",
            authoritative: false,
            index: parse_rules(
                &crate::catalog::sanitize(&crate::catalog::load().text),
                &system_env,
            ),
        });
        #[cfg(windows)]
        if let Some(text) = read_volume_caches() {
            db.sources.push(Source {
                name: "Microsoft Disk Cleanup",
                authoritative: true,
                index: parse_volume_caches(&text, &system_env),
            });
        }
        if let Ok(text) = std::fs::read_to_string(config_feed_dir().join("winapp2.ini")) {
            db.sources.push(Source {
                name: "Winapp2 community",
                authoritative: false,
                index: parse_winapp2(&text, &system_env),
            });
        }
        db
    }

    pub fn rule_count(&self) -> usize {
        self.sources.iter().map(|s| s.index.len()).sum()
    }

    /// Every source's opinion about `path`. A source with conflicting rules counts as `Unsafe`.
    pub fn votes(&self, path: &Path) -> Vec<Vote> {
        let p = norm_path(path);
        self.sources
            .iter()
            .filter_map(|s| {
                let hits = s.index.lookup(&p);
                let advice = if hits.contains(&Advice::Unsafe) {
                    Advice::Unsafe
                } else if hits.contains(&Advice::Safe) {
                    Advice::Safe
                } else {
                    return None;
                };
                Some(Vote {
                    source: s.name,
                    authoritative: s.authoritative,
                    advice,
                })
            })
            .collect()
    }
}

/// Resolves a normalised directory glob to the real folders that exist (wildcard
/// segments are expanded one level at a time; bounded so a greedy rule can't explode).
fn expand_dirs(glob: &str, cap: usize) -> Vec<PathBuf> {
    let mut parts = glob.split('/');
    let mut cur: Vec<PathBuf> = match parts.next() {
        Some("") => vec![PathBuf::from("/")],
        Some(d) if d.ends_with(':') => vec![PathBuf::from(format!("{d}/"))],
        Some(d) => vec![PathBuf::from(d)],
        None => return Vec::new(),
    };
    for seg in parts.filter(|s| !s.is_empty()) {
        let mut next = Vec::new();
        for base in &cur {
            if seg.contains(['*', '?']) {
                let Ok(rd) = std::fs::read_dir(base) else {
                    continue;
                };
                for e in rd.flatten() {
                    if e.file_type().is_ok_and(|t| t.is_dir())
                        && glob_match(seg, &e.file_name().to_string_lossy())
                    {
                        next.push(e.path());
                        if next.len() >= cap {
                            break;
                        }
                    }
                }
            } else {
                next.push(base.join(seg));
            }
        }
        cur = next;
    }
    cur.into_iter().filter(|p| p.is_dir()).collect()
}

/// Turns the "safe" rules of the OS and community databases into scan categories, so
/// WinCleaner also cleans caches of apps it has no built-in rule for.
/// `db_ms` is High trust (the OS vendor's own list); `db_community` needs consent.
pub fn categories(db: &Db, existing: &[crate::rules::Category]) -> Vec<crate::rules::Category> {
    use crate::rules::{Category, Group, Matcher, Source as Src, Special, Target, Trust};
    let owned: Vec<String> = existing
        .iter()
        .flat_map(|c| c.targets.iter().map(|t| norm_path(&t.root)))
        .collect();
    let mut taken: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (name, id, trust, admin) in [
        ("Microsoft Disk Cleanup", "db_ms", Trust::High, true),
        ("WinCleaner catalog", "db_catalog", Trust::Medium, false),
        ("Winapp2 community", "db_community", Trust::Medium, false),
    ] {
        let Some(src) = db.sources.iter().find(|s| s.name == name) else {
            continue;
        };
        let mut targets = Vec::new();
        for r in src.index.rules.iter().filter(|r| r.advice == Advice::Safe) {
            for root in expand_dirs(&r.dir, 64) {
                let n = norm_path(&root);
                let covered = |list: &[String]| {
                    list.iter()
                        .any(|o| n == *o || n.starts_with(&format!("{o}/")))
                };
                if crate::retention::is_root_like(&root) || covered(&owned) || covered(&taken) {
                    continue;
                }
                if id != "db_ms" && crate::intel::in_system_tree(&root) {
                    continue; // community lists never reach into the OS
                }
                taken.push(n);
                targets.push(Target {
                    root,
                    matcher: if r.any_file() {
                        Matcher::Any
                    } else {
                        Matcher::Glob(r.files.clone())
                    },
                    recursive: r.recurse,
                    prune: false,
                    min_age: None,
                    exclude: Vec::new(),
                });
            }
        }
        if !targets.is_empty() {
            out.push(Category {
                id: id.into(),
                group: Group::System,
                trust,
                source: Src::Builtin,
                needs_admin: admin,
                special: Special::None,
                targets,
            });
        }
    }
    out
}

#[cfg(windows)]
fn read_volume_caches() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches",
            "/s",
            "/v",
            "Folder",
        ])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(name: &str) -> Option<String> {
        match name.to_lowercase().as_str() {
            "localappdata" => Some("C:\\Users\\Ann\\AppData\\Local".into()),
            "appdata" => Some("C:\\Users\\Ann\\AppData\\Roaming".into()),
            "userprofile" => Some("C:\\Users\\Ann".into()),
            "windir" => Some("C:\\Windows".into()),
            _ => None,
        }
    }

    fn votes_of(idx: PatternIndex, path: &str) -> Vec<Advice> {
        idx.lookup(&norm_path(Path::new(path)))
    }

    #[test]
    fn rules_match_with_wildcard_dirs_and_recursion() {
        let idx = parse_rules(include_str!("../data/intel.txt"), &env);
        assert!(idx.len() > 30);
        let chrome = "C:\\Users\\Ann\\AppData\\Local\\Google\\Chrome\\User Data\\Profile 2\\Cache\\Cache_Data\\f_000a1";
        assert_eq!(
            idx.lookup(&norm_path(Path::new(chrome))),
            vec![Advice::Safe]
        );
        let login =
            "C:\\Users\\Ann\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Login Data";
        assert_eq!(
            idx.lookup(&norm_path(Path::new(login))),
            vec![Advice::Unsafe]
        );
        assert_eq!(
            idx.lookup(&norm_path(Path::new("C:\\Users\\Ann\\.ssh\\id_rsa"))),
            vec![Advice::Unsafe, Advice::Unsafe]
        );
        assert!(
            idx.lookup(&norm_path(Path::new("D:\\Videos\\holiday.mp4")))
                .is_empty()
        );
    }

    #[test]
    fn winapp2_is_conservative() {
        let ini = "\
[Good App Cache *]
LangSecRef=3025
Default=True
FileKey1=%LocalAppData%\\GoodApp\\Cache|*.*|RECURSE
FileKey2=%AppData%\\GoodApp\\logs|*.log;*.txt

[Not Default *]
Default=False
FileKey1=%LocalAppData%\\Nope|*.*|RECURSE

[Warned *]
Default=True
Warning=This will log you out
FileKey1=%LocalAppData%\\Warned|*.*|RECURSE

[Removes Self *]
Default=True
FileKey1=%LocalAppData%\\Gone|*.*|RECURSE|REMOVESELF

[Unknown Var *]
Default=True
FileKey1=%Documents%\\Mine|*.*|RECURSE
";
        let idx = parse_winapp2(ini, &env);
        assert_eq!(
            idx.len(),
            2,
            "only the two keys of the good section survive"
        );
        assert_eq!(
            votes_of(
                parse_winapp2(ini, &env),
                "C:\\Users\\Ann\\AppData\\Local\\GoodApp\\Cache\\x\\y.bin"
            ),
            vec![Advice::Safe]
        );
        assert_eq!(
            votes_of(
                parse_winapp2(ini, &env),
                "C:\\Users\\Ann\\AppData\\Roaming\\GoodApp\\logs\\a.log"
            ),
            vec![Advice::Safe]
        );
        // non-recursive key: sub-folders are not covered, other extensions neither
        assert!(
            votes_of(
                parse_winapp2(ini, &env),
                "C:\\Users\\Ann\\AppData\\Roaming\\GoodApp\\logs\\sub\\a.log"
            )
            .is_empty()
        );
        assert!(
            votes_of(
                parse_winapp2(ini, &env),
                "C:\\Users\\Ann\\AppData\\Roaming\\GoodApp\\logs\\a.dat"
            )
            .is_empty()
        );
        assert!(
            votes_of(
                parse_winapp2(ini, &env),
                "C:\\Users\\Ann\\AppData\\Local\\Nope\\a"
            )
            .is_empty()
        );
    }

    #[test]
    fn volume_caches_use_an_allow_list() {
        let out = "\
HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VolumeCaches\\Temporary Files
    Folder    REG_SZ    C:\\Windows\\Temp

HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VolumeCaches\\DownloadsFolder
    Folder    REG_SZ    C:\\Users\\Ann\\Downloads

HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VolumeCaches\\Previous Installations
    Folder    REG_SZ    C:\\Windows.old

HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VolumeCaches\\Setup Log Files
    Folder    REG_EXPAND_SZ    %windir%\\Panther|%windir%\\Logs
";
        let idx = parse_volume_caches(out, &env);
        assert_eq!(idx.len(), 3);
        assert!(!votes_of(parse_volume_caches(out, &env), "C:\\Windows\\Temp\\x.tmp").is_empty());
        assert!(
            votes_of(
                parse_volume_caches(out, &env),
                "C:\\Users\\Ann\\Downloads\\passport.pdf"
            )
            .is_empty(),
            "Downloads is never offered"
        );
        assert!(
            votes_of(
                parse_volume_caches(out, &env),
                "C:\\Windows.old\\Windows\\a.dll"
            )
            .is_empty()
        );
    }

    #[test]
    fn lookup_is_fast_on_a_large_index() {
        let mut text = String::new();
        for i in 0..20_000 {
            text += &format!("safe|%LocalAppData%\\Vendor{i}\\App{i}\\Cache|*|RECURSE\n");
        }
        text += "safe|%LocalAppData%\\Google\\Chrome\\User Data\\*\\Cache|*|RECURSE\n";
        let t0 = std::time::Instant::now();
        let idx = parse_rules(&text, &env);
        let build = t0.elapsed();
        let t1 = std::time::Instant::now();
        for i in 0..20_000 {
            let p = format!(
                "C:\\Users\\Ann\\AppData\\Local\\Vendor{}\\App{}\\Cache\\a\\b.bin",
                i, i
            );
            assert_eq!(idx.lookup(&norm_path(Path::new(&p))).len(), 1);
        }
        let lookups = t1.elapsed();
        eprintln!("index 20k rules: build {build:?}, 20k lookups {lookups:?}");
        assert!(build.as_millis() < 2000 && lookups.as_millis() < 2000);
    }

    #[test]
    fn categories_come_from_existing_folders_and_skip_owned_ones() {
        use crate::rules::{Category, Group, Matcher, Source as Src, Special, Target, Trust};
        let base = std::env::temp_dir().join(format!("wc-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("appa/cache")).unwrap();
        std::fs::create_dir_all(base.join("own/cache")).unwrap();
        std::fs::create_dir_all(base.join("browser/p1/cache")).unwrap();
        std::fs::create_dir_all(base.join("browser/p2/cache")).unwrap();
        let b = base.to_string_lossy().replace('\\', "/");
        let ini = format!(
            "[A *]\nDefault=True\nFileKey1={b}/appa/cache|*.*|RECURSE\nFileKey2={b}/own/cache|*.*|RECURSE\nFileKey3={b}/browser/*/cache|*.*|RECURSE\nFileKey4={b}/missing|*.*|RECURSE\n"
        );
        let mut db = Db::default();
        db.sources.push(Source {
            name: "Winapp2 community",
            authoritative: false,
            index: parse_winapp2(&ini, &env),
        });
        let existing = vec![Category {
            id: "builtin".into(),
            group: Group::Apps,
            trust: Trust::High,
            source: Src::Builtin,
            needs_admin: false,
            special: Special::None,
            targets: vec![Target {
                root: base.join("own/cache"),
                matcher: Matcher::Any,
                recursive: true,
                prune: false,
                min_age: None,
                exclude: vec![],
            }],
        }];
        let cats = categories(&db, &existing);
        assert_eq!(cats.len(), 1);
        assert_eq!(
            (cats[0].id.as_str(), cats[0].trust),
            ("db_community", Trust::Medium)
        );
        let mut roots: Vec<String> = cats[0].targets.iter().map(|t| norm_path(&t.root)).collect();
        roots.sort();
        let want: Vec<String> = ["appa/cache", "browser/p1/cache", "browser/p2/cache"]
            .iter()
            .map(|r| format!("{}/{r}", norm_path(&base)))
            .collect();
        assert_eq!(
            roots, want,
            "missing and already-owned folders are skipped; wildcards expand"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn db_votes_name_their_source() {
        let mut db = Db::default();
        db.sources.push(Source {
            name: "A",
            authoritative: false,
            index: parse_rules("safe|%LocalAppData%\\X|*|RECURSE", &env),
        });
        let v = db.votes(Path::new("C:\\Users\\Ann\\AppData\\Local\\X\\f.bin"));
        assert_eq!(
            v,
            vec![Vote {
                source: "A",
                authoritative: false,
                advice: Advice::Safe
            }]
        );
    }
}
