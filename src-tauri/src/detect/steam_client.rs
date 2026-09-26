//! Steam client local stats cache (appcache/stats): achievement schema + per-user unlocks. Offline, no key.
use super::kv::{self, Kv};
use super::runners::steam;
use super::{Ctx, Detector, WatchSpec};
use crate::models::{FetchedAchievement, FetchedSet, UnlockTarget};
use crate::settings::Settings;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tauri::AppHandle;

/// Read an achievement list from Steam's local schema cache (appcache/stats/UserGameStatsSchema_{appid}.bin).
pub fn read_schema(app: &AppHandle, appid: u32) -> Option<FetchedSet> {
    read_schema_with(&crate::library::settings(app), appid)
}

pub fn read_schema_with(s: &Settings, appid: u32) -> Option<FetchedSet> {
    let file = steam::schema_file(&steam::stats_dirs(s), appid)?;
    let schema = parse_schema(&std::fs::read(file).ok()?, appid, &s.sources.language)?;
    let game_name = steam::manifest_name(s, appid)
        .or_else(|| schema.game_name.clone().filter(|n| !n.starts_with("ValveTestApp")))
        .unwrap_or_else(|| format!("Steam app {appid}"));
    Some(FetchedSet {
        platform: "steam".into(),
        source: "steam_local".into(),
        source_ref: appid.to_string(),
        name: "Steam".into(),
        game_name,
        cover_url: None,
        achievements: schema
            .achievements
            .into_iter()
            .map(|a| FetchedAchievement {
                id: a.api_name,
                name: a.name,
                description: a.description,
                icon_url: a.icon.map(|i| icon_url(appid, &i)),
                icon_locked_url: a.icon_gray.map(|i| icon_url(appid, &i)),
                points: None,
                rarity_pct: None,
                hidden: a.hidden,
            })
            .collect(),
    })
}

fn icon_url(appid: u32, icon: &str) -> String {
    if icon.starts_with("http") {
        return icon.to_string();
    }
    format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/{appid}/{icon}")
}

#[derive(Debug, Clone)]
pub struct SchemaAch {
    pub stat_id: String,
    pub bit: u32,
    pub api_name: String,
    pub name: String,
    pub description: String,
    pub hidden: bool,
    pub icon: Option<String>,
    pub icon_gray: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Schema {
    pub game_name: Option<String>,
    pub achievements: Vec<SchemaAch>,
}

impl Schema {
    fn lookup(&self) -> HashMap<(String, u32), String> {
        self.achievements.iter().map(|a| ((a.stat_id.clone(), a.bit), a.api_name.clone())).collect()
    }
}

fn localized(node: Option<&Kv>, lang: &str) -> Option<String> {
    let node = node?;
    if let Kv::Map(_) = node {
        node.str_at(lang)
            .or_else(|| node.str_at("english"))
            .or_else(|| node.entries().iter().find(|(k, _)| k != "token").and_then(|(_, v)| v.as_str()))
            .filter(|s| !s.is_empty())
    } else {
        node.as_str().filter(|s| !s.is_empty())
    }
}

fn truthy(v: Option<&Kv>) -> bool {
    v.and_then(Kv::as_i64).is_some_and(|i| i != 0)
}

pub fn parse_schema(data: &[u8], appid: u32, lang: &str) -> Option<Schema> {
    let top = kv::parse_binary(data)?;
    let root = top.get(&appid.to_string()).or_else(|| top.entries().first().map(|(_, v)| v))?;
    let lang = if lang.is_empty() { "english" } else { lang };
    let mut achievements = vec![];
    for (stat_id, stat) in root.get("stats").map(Kv::entries).unwrap_or_default() {
        let Some(bits) = stat.get("bits") else { continue };
        for (bit, b) in bits.entries() {
            let Ok(bit) = bit.parse::<u32>() else { continue };
            let Some(api) = b.str_at("name").filter(|s| !s.is_empty()) else { continue };
            let display = b.get("display");
            let d = |k: &str| display.and_then(|d| d.get(k));
            achievements.push(SchemaAch {
                stat_id: stat_id.clone(),
                bit,
                name: localized(d("name"), lang).unwrap_or_else(|| api.clone()),
                description: localized(d("desc"), lang).unwrap_or_default(),
                hidden: truthy(d("hidden")) || truthy(b.get("hidden")),
                icon: d("icon").and_then(Kv::as_str).filter(|s| !s.is_empty()),
                icon_gray: d("icon_gray").and_then(Kv::as_str).filter(|s| !s.is_empty()),
                api_name: api,
            });
        }
    }
    achievements.sort_by_key(|a| (a.stat_id.parse::<u64>().unwrap_or(u64::MAX), a.bit));
    Some(Schema { game_name: root.str_at("gamename").filter(|s| !s.is_empty()), achievements })
}

/// Unlocked (stat id, bit) -> unlock time from a UserGameStats_*.bin file.
pub fn parse_user_unlocks(data: &[u8]) -> HashMap<(String, u32), Option<i64>> {
    let mut out = HashMap::new();
    let Some(top) = kv::parse_binary(data) else { return out };
    let root = top.get("cache").or_else(|| top.entries().first().map(|(_, v)| v));
    for (stat_id, stat) in root.map(Kv::entries).unwrap_or_default() {
        if !matches!(stat, Kv::Map(_)) || !stat_id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let bits = stat.get("data").and_then(Kv::as_i64).unwrap_or(0) as u32;
        let times = stat.get("AchievementTimes");
        for bit in 0..32u32 {
            if bits & (1 << bit) != 0 {
                let t = times.and_then(|t| t.get(&bit.to_string())).and_then(Kv::as_i64).filter(|&t| t > 0);
                out.insert((stat_id.clone(), bit), t);
            }
        }
    }
    out
}

/// API names unlocked according to the user stats files, with unlock times.
pub fn unlocked_api_names(schema: &Schema, files: &[PathBuf]) -> HashMap<String, Option<i64>> {
    let lookup = schema.lookup();
    let mut out: HashMap<String, Option<i64>> = HashMap::new();
    for f in files {
        let Ok(data) = std::fs::read(f) else { continue };
        for (k, t) in parse_user_unlocks(&data) {
            if let Some(api) = lookup.get(&k) {
                let e = out.entry(api.clone()).or_insert(t);
                if e.is_none() {
                    *e = t;
                }
            }
        }
    }
    out
}

// ------------------------------------------------------------------ detector

#[derive(Default)]
pub struct SteamClient {
    schemas: HashMap<u32, (Option<SystemTime>, Schema)>,
    known: HashMap<u32, HashSet<String>>,
    tracked: usize,
    error: Option<String>,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn parse_stats_name(name: &str) -> Option<u32> {
    if let Some(a) = name.strip_prefix("UserGameStatsSchema_") {
        return a.strip_suffix(".bin")?.parse().ok();
    }
    let rest = name.strip_prefix("UserGameStats_")?.strip_suffix(".bin")?;
    rest.rsplit('_').next()?.parse().ok()
}

impl SteamClient {
    fn schema(&mut self, ctx: &Ctx, appid: u32) -> Option<Schema> {
        let file = steam::schema_file(&ctx.stats_dirs, appid)?;
        let mt = mtime(&file);
        if let Some((m, s)) = self.schemas.get(&appid) {
            if *m == mt {
                return Some(s.clone());
            }
        }
        let s = parse_schema(&std::fs::read(&file).ok()?, appid, &ctx.settings.sources.language)?;
        self.schemas.insert(appid, (mt, s.clone()));
        Some(s)
    }

    fn check_app(&mut self, ctx: &Ctx, appid: u32, silent: bool) {
        let files = steam::user_stats_files(&ctx.stats_dirs, appid);
        if files.is_empty() {
            return;
        }
        let Some(schema) = self.schema(ctx, appid) else { return };
        let now = unlocked_api_names(&schema, &files);
        let first_look = !self.known.contains_key(&appid);
        let known = self.known.entry(appid).or_default();
        let mut fresh: Vec<(String, Option<i64>)> =
            now.iter().filter(|(k, _)| silent || !known.contains(*k)).map(|(k, t)| (k.clone(), *t)).collect();
        fresh.sort_by_key(|(_, t)| t.unwrap_or(i64::MAX));
        known.extend(now.into_keys());
        for (api, at) in fresh {
            ctx.report(UnlockTarget::Steam { appid, api_name: api }, at, "steam_client", silent || first_look);
        }
    }
}

impl Detector for SteamClient {
    fn id(&self) -> &'static str {
        "steam_client"
    }
    fn label(&self) -> &'static str {
        "Steam client cache"
    }
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.steam_client
    }

    fn watches(&mut self, ctx: &Ctx) -> Vec<WatchSpec> {
        ctx.stats_dirs.iter().map(|d| WatchSpec { path: d.clone(), recursive: false }).collect()
    }

    fn sync(&mut self, ctx: &Ctx, silent: bool) {
        self.error = if ctx.stats_dirs.is_empty() { Some("No Steam installation found".into()) } else { None };
        let appids: Vec<u32> = ctx.steam_appids.iter().copied().collect();
        self.tracked = appids.iter().filter(|a| steam::has_user_stats(&ctx.stats_dirs, **a)).count();
        for a in appids {
            self.known.entry(a).or_default();
            self.check_app(ctx, a, silent);
        }
    }

    fn changed(&mut self, ctx: &Ctx, paths: &[PathBuf]) {
        let mut apps = HashSet::new();
        for p in paths {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(a) = parse_stats_name(&name) {
                if name.starts_with("UserGameStatsSchema_") {
                    self.schemas.remove(&a);
                }
                if ctx.steam_appids.contains(&a) {
                    apps.insert(a);
                }
            }
        }
        for a in apps {
            self.check_app(ctx, a, false);
        }
    }

    fn state(&self) -> (&'static str, String) {
        match &self.error {
            Some(e) => ("idle", e.clone()),
            None => ("ok", format!("{} library game(s) with Steam stats", self.tracked)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_local_schemas_parse() {
        let dir = crate::detect::runners::home().join(".local/share/Steam/appcache/stats");
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        let (mut files, mut achs, mut with_unlocks) = (0, 0, 0);
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let Some(appid) = n.strip_prefix("UserGameStatsSchema_").and_then(|x| x.strip_suffix(".bin")).and_then(|x| x.parse::<u32>().ok()) else { continue };
            let schema = parse_schema(&std::fs::read(e.path()).unwrap(), appid, "english").unwrap_or_else(|| panic!("{n} failed to parse"));
            files += 1;
            achs += schema.achievements.len();
            let user = crate::detect::runners::steam::user_stats_files(&[dir.clone()], appid);
            let u = unlocked_api_names(&schema, &user);
            if !u.is_empty() {
                with_unlocks += 1;
                if with_unlocks <= 5 {
                    println!("{appid} {:?}: {}/{} unlocked", schema.game_name, u.len(), schema.achievements.len());
                }
            }
        }
        println!("{files} schema files, {achs} achievements, {with_unlocks} apps with unlocks");
    }

    #[test]
    fn stats_names() {
        assert_eq!(parse_stats_name("UserGameStats_102519652_730.bin"), Some(730));
        assert_eq!(parse_stats_name("UserGameStatsSchema_730.bin"), Some(730));
        assert_eq!(parse_stats_name("foo.bin"), None);
    }

    /// Parses the real CS:GO (730) cache files when present on this machine.
    #[test]
    fn real_csgo_cache() {
        let dir = crate::detect::runners::home().join(".local/share/Steam/appcache/stats");
        let (schema_f, user_f) = (dir.join("UserGameStatsSchema_730.bin"), dir.join("UserGameStats_102519652_730.bin"));
        if !schema_f.is_file() || !user_f.is_file() {
            eprintln!("skipping: no Steam cache for 730");
            return;
        }
        let schema = parse_schema(&std::fs::read(&schema_f).unwrap(), 730, "english").unwrap();
        assert!(!schema.achievements.is_empty());
        for a in schema.achievements.iter().take(3) {
            println!("{a:?}");
        }
        let unlocked = unlocked_api_names(&schema, &[user_f]);
        let mut v: Vec<_> = unlocked.iter().collect();
        v.sort_by_key(|(_, t)| **t);
        println!("game={:?} total={} unlocked={}", schema.game_name, schema.achievements.len(), v.len());
        for (k, t) in v.iter().take(5) {
            println!("  {k} at {:?}", t.map(crate::db::unix_to_iso));
        }
        let raw = parse_user_unlocks(&std::fs::read(dir.join("UserGameStats_102519652_730.bin")).unwrap());
        println!("raw unlocked (stat,bit) pairs in user file: {}", raw.len());
        assert!(!raw.is_empty());
        let fs = read_schema_with(&Settings::default(), 730).unwrap();
        println!("FetchedSet: game={} source={} ref={} n={} first={:?}", fs.game_name, fs.source, fs.source_ref, fs.achievements.len(), fs.achievements.first());
        assert!(schema.achievements.iter().all(|a| !a.api_name.is_empty() && !a.name.is_empty()));
    }
}
