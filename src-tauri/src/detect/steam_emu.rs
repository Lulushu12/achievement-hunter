//! Open-source Steam-API emulators (Goldberg, gbe_fork): `<saves>/<appid>/achievements.json`.
use super::runners::{self, expand_home, home, path_str, steam, Runner};
use super::{Ctx, Detector, Request, WatchSpec};
use crate::models::{DiscoveredGame, UnlockTarget};
use crate::settings::Settings;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

const SAVE_DIRS: &[&str] = &["Goldberg SteamEmu Saves", "GSE Saves"];

#[derive(Debug, Clone, PartialEq)]
pub struct EmuRoot {
    pub path: PathBuf,
    /// Generic achievements.ini is only trusted in user-configured dirs.
    pub ini: bool,
}

fn prefix_roots(prefix: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut users = runners::wine_user_dirs(prefix);
    if users.is_empty() {
        users.push(prefix.join("drive_c/users/steamuser"));
    }
    for u in users {
        for d in SAVE_DIRS {
            out.push(u.join("AppData/Roaming").join(d));
        }
    }
    out
}

/// Candidate save roots (existing or not — callers watch the nearest existing ancestor).
pub fn roots(s: &Settings, prefixes: &[PathBuf]) -> Vec<EmuRoot> {
    let mut out: Vec<EmuRoot> = vec![];
    let data = std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".local/share"));
    for d in SAVE_DIRS {
        out.push(EmuRoot { path: data.join(d), ini: false });
    }
    for p in prefixes {
        out.extend(prefix_roots(p).into_iter().map(|path| EmuRoot { path, ini: false }));
    }
    for d in &s.detection.extra_emu_dirs {
        out.push(EmuRoot { path: runners::canon(&expand_home(d)), ini: true });
    }
    let mut seen = HashSet::new();
    out.retain(|r| seen.insert(r.path.clone()));
    out
}

fn is_appid_dir(name: &str) -> Option<u32> {
    name.parse::<u32>().ok().filter(|&a| a > 0)
}

fn data_files(dir: &Path, ini: bool) -> Vec<PathBuf> {
    let mut out = vec![];
    let j = dir.join("achievements.json");
    if j.is_file() {
        out.push(j);
    }
    if ini {
        let i = dir.join("achievements.ini");
        if i.is_file() {
            out.push(i);
        }
    }
    out
}

/// appid -> achievement files under one root.
pub fn scan_root(root: &EmuRoot) -> BTreeMap<u32, Vec<PathBuf>> {
    let mut out = BTreeMap::new();
    if let Some(a) = root.path.file_name().and_then(|n| is_appid_dir(&n.to_string_lossy())) {
        let files = data_files(&root.path, root.ini);
        if !files.is_empty() {
            out.insert(a, files);
        }
    }
    let Ok(rd) = std::fs::read_dir(&root.path) else { return out };
    for e in rd.flatten() {
        let Some(a) = is_appid_dir(&e.file_name().to_string_lossy()) else { continue };
        let files = data_files(&e.path(), root.ini);
        if !files.is_empty() {
            out.entry(a).or_insert_with(Vec::new).extend(files);
        }
    }
    out
}

pub fn prefix_has_app(prefix: &Path, appid: u32) -> bool {
    prefix_roots(prefix).iter().any(|r| !data_files(&r.join(appid.to_string()), false).is_empty())
}

fn as_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
        _ => false,
    }
}

fn as_time(v: Option<&Value>) -> Option<i64> {
    let t = match v? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }?;
    (t > 0).then_some(t)
}

/// Earned achievements (API name -> unlock time) from an emulator file.
pub fn read_file(path: &Path) -> HashMap<String, Option<i64>> {
    let Ok(txt) = std::fs::read_to_string(path) else { return HashMap::new() };
    if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("ini")) {
        parse_ini(&txt)
    } else {
        parse_json(&txt)
    }
}

pub fn parse_json(txt: &str) -> HashMap<String, Option<i64>> {
    let mut out = HashMap::new();
    let Ok(v) = serde_json::from_str::<Value>(txt.trim_start_matches('\u{feff}')) else { return out };
    let mut take = |name: &str, o: &serde_json::Map<String, Value>| {
        if as_bool(o.get("earned").or_else(|| o.get("achieved")).or_else(|| o.get("unlocked"))) {
            let t = as_time(o.get("earned_time").or_else(|| o.get("unlock_time")).or_else(|| o.get("time")));
            out.insert(name.to_string(), t);
        }
    };
    match &v {
        Value::Object(m) => {
            for (k, x) in m {
                if let Value::Object(o) = x {
                    take(k, o);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                if let (Some(o), Some(n)) = (x.as_object(), x.get("name").and_then(Value::as_str)) {
                    take(n, o);
                }
            }
        }
        _ => {}
    }
    out
}

pub fn parse_ini(txt: &str) -> HashMap<String, Option<i64>> {
    let mut out = HashMap::new();
    let mut section: Option<String> = None;
    let mut achieved = false;
    let mut time = None;
    let mut flush = |s: &Option<String>, a: bool, t: Option<i64>| {
        if let (Some(s), true) = (s, a) {
            out.insert(s.clone(), t);
        }
    };
    for line in txt.lines() {
        let l = line.trim();
        if l.starts_with('[') && l.ends_with(']') {
            flush(&section, achieved, time);
            section = Some(l[1..l.len() - 1].trim().to_string());
            achieved = false;
            time = None;
        } else if let Some((k, v)) = l.split_once('=') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            match k.as_str() {
                "achieved" | "earned" | "unlocked" | "state" => achieved = matches!(v, "1" | "true" | "True"),
                "unlocktime" | "earned_time" | "time" => time = v.parse::<i64>().ok().filter(|t| *t > 0),
                _ => {}
            }
        }
    }
    flush(&section, achieved, time);
    out.remove("SteamAchievements");
    out
}

// ------------------------------------------------------------------ discovery

pub struct EmuRunner;

impl Runner for EmuRunner {
    fn id(&self) -> &'static str {
        "steam_emu"
    }
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.steam_emu
    }
    fn scan(&self, s: &Settings) -> Vec<DiscoveredGame> {
        let prefixes = runners::all_prefixes(s);
        let mut apps: BTreeMap<u32, Option<PathBuf>> = BTreeMap::new();
        for r in roots(s, &prefixes) {
            let pfx = prefixes.iter().find(|p| r.path.starts_with(p)).cloned();
            for a in scan_root(&r).into_keys() {
                let e = apps.entry(a).or_insert(None);
                if e.is_none() {
                    *e = pfx.clone();
                }
            }
        }
        apps.into_iter()
            .map(|(a, pfx)| DiscoveredGame {
                key: format!("steam_emu:{a}"),
                runner: "steam_emu".into(),
                external_id: a.to_string(),
                name: steam::manifest_name(s, a).unwrap_or_else(|| format!("Steam app {a}")),
                steam_appid: Some(a),
                exe_names: vec![],
                install_path: None,
                prefix_path: pfx.map(|p| path_str(&p)),
                game_id: None,
                dismissed: false,
                has_local_achievements: true,
            })
            .collect()
    }
}

// ------------------------------------------------------------------ detector

#[derive(Default)]
pub struct SteamEmu {
    roots: Vec<EmuRoot>,
    known: HashMap<u32, HashSet<String>>,
    seen_apps: HashSet<u32>,
    tracked: usize,
    request: Request,
}

impl SteamEmu {
    fn files_for(&self, appid: u32) -> Vec<PathBuf> {
        let name = appid.to_string();
        let mut out = vec![];
        for r in &self.roots {
            if r.path.file_name().is_some_and(|n| n.to_string_lossy() == name) {
                out.extend(data_files(&r.path, r.ini));
            }
            out.extend(data_files(&r.path.join(&name), r.ini));
        }
        out
    }

    fn check_app(&mut self, ctx: &Ctx, appid: u32, silent: bool) {
        let mut now: HashMap<String, Option<i64>> = HashMap::new();
        for f in self.files_for(appid) {
            for (k, t) in read_file(&f) {
                let e = now.entry(k).or_insert(t);
                if e.is_none() {
                    *e = t;
                }
            }
        }
        let first_look = !self.known.contains_key(&appid);
        let known = self.known.entry(appid).or_default();
        let mut fresh: Vec<(String, Option<i64>)> =
            now.iter().filter(|(k, _)| silent || !known.contains(*k)).map(|(k, t)| (k.clone(), *t)).collect();
        fresh.sort_by_key(|(_, t)| t.unwrap_or(i64::MAX));
        known.extend(now.into_keys());
        for (api, at) in fresh {
            ctx.report(UnlockTarget::Steam { appid, api_name: api }, at, "steam_emu", silent || first_look);
        }
    }

    fn appid_of(&self, p: &Path) -> Option<Option<u32>> {
        for r in &self.roots {
            if let Ok(rel) = p.strip_prefix(&r.path) {
                let first = rel.components().next();
                return Some(match first {
                    Some(Component::Normal(n)) => is_appid_dir(&n.to_string_lossy()),
                    _ => r.path.file_name().and_then(|n| is_appid_dir(&n.to_string_lossy())),
                });
            }
        }
        None
    }
}

impl Detector for SteamEmu {
    fn id(&self) -> &'static str {
        "steam_emu"
    }
    fn label(&self) -> &'static str {
        "Steam emulator saves"
    }
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.steam_emu
    }

    fn watches(&mut self, ctx: &Ctx) -> Vec<WatchSpec> {
        self.roots = roots(&ctx.settings, &ctx.prefixes);
        self.roots.iter().map(|r| WatchSpec { path: r.path.clone(), recursive: true }).collect()
    }

    fn sync(&mut self, ctx: &Ctx, silent: bool) {
        if self.roots.is_empty() {
            self.roots = roots(&ctx.settings, &ctx.prefixes);
        }
        let mut apps = BTreeMap::new();
        for r in &self.roots {
            apps.extend(scan_root(r));
        }
        self.seen_apps.extend(apps.keys().copied());
        let lib: Vec<u32> = apps.keys().copied().filter(|a| ctx.steam_appids.contains(a)).collect();
        self.tracked = lib.len();
        // Library games without data yet still count as "seen", so their first unlock pops.
        for a in &ctx.steam_appids {
            self.known.entry(*a).or_default();
        }
        for a in lib {
            self.check_app(ctx, a, silent);
        }
    }

    fn changed(&mut self, ctx: &Ctx, paths: &[PathBuf]) {
        let mut apps = HashSet::new();
        let mut whole_roots = vec![];
        for p in paths {
            match self.appid_of(p) {
                Some(Some(a)) => {
                    apps.insert(a);
                }
                Some(None) => whole_roots.push(p.clone()),
                None => {}
            }
        }
        for r in self.roots.clone() {
            if whole_roots.iter().any(|w| r.path.starts_with(w) || w.starts_with(&r.path)) {
                apps.extend(scan_root(&r).into_keys());
            }
        }
        for a in apps {
            if ctx.steam_appids.contains(&a) {
                self.check_app(ctx, a, false);
            } else if self.seen_apps.insert(a) && !self.files_for(a).is_empty() {
                self.request = Request::Rescan;
            }
        }
    }

    fn state(&self) -> (&'static str, String) {
        let existing = self.roots.iter().filter(|r| r.path.is_dir()).count();
        if existing == 0 {
            ("idle", "No emulator save folders yet (watching for them)".into())
        } else {
            ("ok", format!("{existing} save folder(s), {} library game(s) with data", self.tracked))
        }
    }

    fn take_request(&mut self) -> Request {
        std::mem::take(&mut self.request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emu_formats() {
        let j = parse_json(
            r#"{"ACH_A":{"earned":true,"earned_time":1690000000},"ACH_B":{"earned":false,"earned_time":0},
                "ACH_C":{"earned":1},"ACH_D":{"earned":"true","earned_time":"1700000000"}}"#,
        );
        assert_eq!(j.get("ACH_A"), Some(&Some(1690000000)));
        assert!(!j.contains_key("ACH_B"));
        assert_eq!(j.get("ACH_C"), Some(&None));
        assert_eq!(j.get("ACH_D"), Some(&Some(1700000000)));
        let i = parse_ini("[SteamAchievements]\nCount=2\n[ACH_A]\nAchieved=1\nUnlockTime=1690000000\n[ACH_B]\nAchieved=0\n");
        assert_eq!(i.len(), 1);
        assert_eq!(i.get("ACH_A"), Some(&Some(1690000000)));
    }

    #[test]
    fn emu_scan_dir() {
        let tmp = std::env::temp_dir().join(format!("ah-emu-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("480")).unwrap();
        std::fs::write(tmp.join("480/achievements.json"), r#"{"X":{"earned":true}}"#).unwrap();
        std::fs::create_dir_all(tmp.join("notanapp")).unwrap();
        let r = EmuRoot { path: tmp.clone(), ini: true };
        let m = scan_root(&r);
        assert_eq!(m.keys().copied().collect::<Vec<_>>(), vec![480]);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
