//! Xenia Canary profiles: `<root>/content/<XUID>/FFFE07D1/00010000/<XUID>/<TITLEID>.gpd`.
//! Each title GPD (big-endian XDBF) holds the game's full achievement list plus unlock flags and
//! times; the dashboard GPD (`FFFE07D1.gpd`) holds title names. Canary rewrites both on unlock.
use super::runners::{self, expand_home, home};
use super::{Ctx, Detector, WatchSpec};
use crate::library;
use crate::models::{FetchedAchievement, UnlockTarget};
use crate::settings::Settings;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const DASHBOARD: &str = "FFFE07D1";
const SECTION_ACHIEVEMENT: u16 = 1;
const SECTION_IMAGE: u16 = 2;
const SECTION_TITLE: u16 = 4;
const FLAG_ACHIEVED: u32 = 0x20000;
const FLAG_SHOW_UNACHIEVED: u32 = 0x8;
/// Seconds between 1601-01-01 (FILETIME epoch) and 1970-01-01.
const FILETIME_EPOCH_DIFF: i64 = 11_644_473_600;

#[derive(Debug, Clone, PartialEq)]
pub struct GpdAchievement {
    pub id: u32,
    pub image_id: u32,
    pub gamerscore: u32,
    pub flags: u32,
    pub unlock_time: Option<i64>,
    pub name: String,
    pub description: String,
    pub locked_description: String,
}

impl GpdAchievement {
    pub fn unlocked(&self) -> bool {
        self.flags & FLAG_ACHIEVED != 0
    }
}

#[derive(Debug, Default)]
pub struct Gpd {
    pub achievements: Vec<GpdAchievement>,
    pub images: HashMap<u64, Vec<u8>>,
    /// Dashboard only: title id -> name.
    pub titles: HashMap<u32, String>,
}

fn be16(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]]))
}
fn be32(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|x| u32::from_be_bytes(x.try_into().unwrap()))
}
fn be64(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8).map(|x| u64::from_be_bytes(x.try_into().unwrap()))
}

/// Null-terminated UTF-16BE strings starting at `data`.
fn utf16_strings(data: &[u8], max: usize) -> Vec<String> {
    let units: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    units.split(|u| *u == 0).take(max).map(String::from_utf16_lossy).collect()
}

fn filetime_to_unix(ft: u64) -> Option<i64> {
    (ft != 0).then(|| (ft / 10_000_000) as i64 - FILETIME_EPOCH_DIFF).filter(|t| *t > 0)
}

pub fn parse_gpd(b: &[u8]) -> Option<Gpd> {
    if b.get(0..4)? != b"XDBF" {
        return None;
    }
    let entry_count = be32(b, 8)? as usize;
    let entry_used = be32(b, 12)? as usize;
    let free_count = be32(b, 16)? as usize;
    let data_start = 24 + 18 * entry_count + 8 * free_count;
    let mut gpd = Gpd::default();
    for i in 0..entry_used.min(entry_count) {
        let e = 24 + 18 * i;
        let (section, id, off, size) = (be16(b, e)?, be64(b, e + 2)?, be32(b, e + 10)? as usize, be32(b, e + 14)? as usize);
        let Some(data) = b.get(data_start + off..data_start + off + size) else { continue };
        match section {
            SECTION_ACHIEVEMENT => {
                if be32(data, 0) != Some(0x1C) {
                    continue; // sync/list entries
                }
                let strs = utf16_strings(&data[0x1C.min(data.len())..], 3);
                gpd.achievements.push(GpdAchievement {
                    id: be32(data, 4)?,
                    image_id: be32(data, 8)?,
                    gamerscore: be32(data, 12)?,
                    flags: be32(data, 16)?,
                    unlock_time: be64(data, 20).and_then(filetime_to_unix),
                    name: strs.first().cloned().unwrap_or_default(),
                    description: strs.get(1).cloned().unwrap_or_default(),
                    locked_description: strs.get(2).cloned().unwrap_or_default(),
                });
            }
            SECTION_IMAGE => {
                if data.starts_with(b"\x89PNG") {
                    gpd.images.insert(id, data.to_vec());
                }
            }
            SECTION_TITLE => {
                if let Some(title_id) = be32(data, 0) {
                    if let Some(name) = utf16_strings(data.get(40..).unwrap_or_default(), 1).into_iter().next() {
                        if !name.is_empty() {
                            gpd.titles.insert(title_id, name);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    gpd.achievements.sort_by_key(|a| a.id);
    Some(gpd)
}

/// Xenia storage roots: the Linux default plus user-configured extra dirs that contain `content/`.
pub fn roots(s: &Settings) -> Vec<PathBuf> {
    let data = std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".local/share"));
    let mut out = vec![data.join("Xenia")];
    for d in &s.detection.extra_emu_dirs {
        let p = runners::canon(&expand_home(d));
        if p.join("content").is_dir() {
            out.push(p);
        }
    }
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

/// Profile dirs (`content/<XUID>/FFFE07D1/00010000/<XUID>`) under a root.
fn profile_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(root.join("content")) else { return vec![] };
    rd.flatten()
        .filter_map(|e| {
            let xuid = e.file_name().to_string_lossy().to_string();
            let p = e.path().join(DASHBOARD).join("00010000").join(&xuid);
            p.is_dir().then_some(p)
        })
        .collect()
}

fn title_gpds(profile: &Path) -> Vec<(u32, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(profile) else { return vec![] };
    rd.flatten()
        .filter_map(|e| {
            let p = e.path();
            let stem = p.file_stem()?.to_string_lossy().to_string();
            (p.extension()?.eq_ignore_ascii_case("gpd") && !stem.eq_ignore_ascii_case(DASHBOARD))
                .then(|| u32::from_str_radix(&stem, 16).ok().map(|t| (t, p.clone())))
                .flatten()
        })
        .collect()
}

#[derive(Default)]
pub struct Xenia {
    roots: Vec<PathBuf>,
    /// title GPD path -> unlocked achievement ids already reported
    known: HashMap<PathBuf, HashSet<u32>>,
    titles: usize,
}

impl Xenia {
    fn cache_icon(ctx: &Ctx, png: &[u8]) -> Option<String> {
        let dir = library::state(&ctx.app).paths.images.clone();
        let path = dir.join(format!("{}.png", hex::encode(Sha256::digest(png))));
        if !path.exists() {
            std::fs::write(&path, png).ok()?;
        }
        Some(path.to_string_lossy().into_owned())
    }

    fn process(&mut self, ctx: &Ctx, profile: &Path, title_id: u32, path: &Path, silent: bool) {
        let Ok(bytes) = std::fs::read(path) else { return };
        let Some(gpd) = parse_gpd(&bytes) else {
            ctx.log("warn", format!("Xenia: couldn't parse {}", path.display()));
            return;
        };
        if gpd.achievements.is_empty() {
            return;
        }
        let dashboard = std::fs::read(profile.join(format!("{DASHBOARD}.gpd"))).ok().and_then(|b| parse_gpd(&b));
        let game_name = dashboard
            .as_ref()
            .and_then(|d| d.titles.get(&title_id).cloned())
            .unwrap_or_else(|| format!("Xbox 360 title {title_id:08X}"));

        let list: Vec<FetchedAchievement> = gpd
            .achievements
            .iter()
            .map(|a| FetchedAchievement {
                id: a.id.to_string(),
                name: a.name.clone(),
                description: if a.description.is_empty() { a.locked_description.clone() } else { a.description.clone() },
                icon_url: gpd.images.get(&(a.image_id as u64)).and_then(|png| Self::cache_icon(ctx, png)),
                icon_locked_url: None,
                points: Some(a.gamerscore as i64),
                rarity_pct: None,
                hidden: a.flags & FLAG_SHOW_UNACHIEVED == 0,
            })
            .collect();
        let set_id = match library::upsert_local_set(
            &ctx.app,
            &game_name,
            "xenia",
            "xbox360",
            "xenia",
            &format!("{title_id:08X}"),
            "Xbox 360 (Xenia)",
            &list,
        ) {
            Ok(s) => s,
            Err(e) => {
                ctx.log("warn", format!("Xenia: couldn't store the list for {game_name}: {e}"));
                return;
            }
        };

        let first_look = !self.known.contains_key(path);
        let known = self.known.entry(path.to_path_buf()).or_default();
        let mut fresh: Vec<&GpdAchievement> =
            gpd.achievements.iter().filter(|a| a.unlocked() && (silent || !known.contains(&a.id))).collect();
        fresh.sort_by_key(|a| a.unlock_time.unwrap_or(i64::MAX));
        for a in fresh {
            known.insert(a.id);
            ctx.report(
                UnlockTarget::Direct { set_id: set_id.clone(), achievement_id: a.id.to_string() },
                a.unlock_time,
                "xenia",
                silent || first_look,
            );
        }
    }

    fn scan(&mut self, ctx: &Ctx, silent: bool) {
        let mut n = 0;
        for root in self.roots.clone() {
            for profile in profile_dirs(&root) {
                for (tid, path) in title_gpds(&profile) {
                    n += 1;
                    self.process(ctx, &profile, tid, &path, silent);
                }
            }
        }
        self.titles = n;
    }
}

impl Detector for Xenia {
    fn id(&self) -> &'static str {
        "xenia"
    }
    fn label(&self) -> &'static str {
        "Xenia Canary profiles"
    }
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.xenia
    }

    fn watches(&mut self, ctx: &Ctx) -> Vec<WatchSpec> {
        self.roots = roots(&ctx.settings);
        self.roots.iter().map(|r| WatchSpec { path: r.join("content"), recursive: true }).collect()
    }

    fn sync(&mut self, ctx: &Ctx, silent: bool) {
        if self.roots.is_empty() {
            self.roots = roots(&ctx.settings);
        }
        self.scan(ctx, silent);
    }

    fn changed(&mut self, ctx: &Ctx, paths: &[PathBuf]) {
        let touched: HashSet<PathBuf> = paths
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gpd")))
            .filter_map(|p| p.parent().map(Path::to_path_buf))
            .collect();
        let dirs_changed = paths.iter().any(|p| p.extension().is_none());
        for profile in touched {
            for (tid, path) in title_gpds(&profile) {
                if paths.iter().any(|p| p == &path) || paths.iter().any(|p| p.file_stem().is_some_and(|s| s == DASHBOARD)) {
                    self.process(ctx, &profile, tid, &path, false);
                }
            }
        }
        if dirs_changed {
            // New profile/title folders: pick up anything we haven't seen, without popping old unlocks.
            for root in self.roots.clone() {
                for profile in profile_dirs(&root) {
                    for (tid, path) in title_gpds(&profile) {
                        if !self.known.contains_key(&path) {
                            self.process(ctx, &profile, tid, &path, false);
                        }
                    }
                }
            }
        }
    }

    fn state(&self) -> (&'static str, String) {
        if self.titles == 0 {
            ("idle", "No Xenia profile achievements yet (watching for them)".into())
        } else {
            ("ok", format!("{} Xbox 360 title(s) tracked", self.titles))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_conversion() {
        assert_eq!(filetime_to_unix(0), None);
        assert_eq!(filetime_to_unix(116_444_736_000_000_000 + 10_000_000), Some(1));
    }

    #[test]
    fn real_profile_if_present() {
        for root in [home().join(".local/share/Xenia")] {
            for profile in profile_dirs(&root) {
                let dash = std::fs::read(profile.join("FFFE07D1.gpd")).ok().and_then(|b| parse_gpd(&b));
                for (tid, p) in title_gpds(&profile) {
                    let g = parse_gpd(&std::fs::read(&p).unwrap()).expect("parse");
                    let name = dash.as_ref().and_then(|d| d.titles.get(&tid)).cloned().unwrap_or_default();
                    println!("{tid:08X} {name}: {} achievements, {} unlocked", g.achievements.len(), g.achievements.iter().filter(|a| a.unlocked()).count());
                    assert!(!g.achievements.is_empty());
                    assert!(!g.achievements[0].name.is_empty());
                }
            }
        }
    }
}
