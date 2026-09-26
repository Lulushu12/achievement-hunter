//! EA/Origin offline LSX emulator records: `<prefix>/drive_c/users/*/AppData/Local/anadius/LSX emu/achievement-*.xml`,
//! written when the game itself grants an achievement. Read-only.
use super::runners;
use super::{Ctx, Detector, WatchSpec};
use crate::db;
use crate::models::UnlockTarget;
use crate::settings::Settings;
use chrono::TimeZone;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const REL: &str = "AppData/Local/anadius/LSX emu";

#[derive(Debug, Clone, PartialEq)]
pub struct Grant {
    pub id: String,
    pub name: String,
    pub at: Option<i64>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Record {
    pub game_name: String,
    pub grants: Vec<Grant>,
}

fn attr_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"([A-Za-z]+)\s*=\s*"([^"]*)""#).unwrap())
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn attrs(tag: &str) -> HashMap<String, String> {
    attr_re().captures_iter(tag).map(|c| (c[1].to_string(), unescape(&c[2]))).collect()
}

fn local_time(s: &str) -> Option<i64> {
    let naive = chrono::NaiveDateTime::parse_from_str(s.trim().trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S").ok()?;
    if s.trim().ends_with('Z') {
        return Some(naive.and_utc().timestamp());
    }
    chrono::Local.from_local_datetime(&naive).earliest().map(|d| d.timestamp())
}

pub fn parse(xml: &str) -> Record {
    let mut rec = Record::default();
    for tag in xml.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        if tag.starts_with("Achievements") {
            rec.game_name = attrs(tag).remove("GameName").unwrap_or_default();
        } else if tag.starts_with("Achievement ") {
            let a = attrs(tag);
            let Some(id) = a.get("Id").cloned() else { continue };
            let count: i64 = a.get("Count").and_then(|v| v.parse().ok()).unwrap_or(1);
            let progress: i64 = a.get("Progress").and_then(|v| v.parse().ok()).unwrap_or(count);
            let granted = a.get("Grant").is_some_and(|g| !g.trim().is_empty());
            if granted && progress >= count {
                rec.grants.push(Grant {
                    id,
                    name: a.get("Name").cloned().unwrap_or_default(),
                    at: a.get("Grant").and_then(|g| local_time(g)),
                });
            }
        }
    }
    rec
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn dirs(prefixes: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in prefixes {
        let mut users = runners::wine_user_dirs(p);
        if users.is_empty() {
            users.push(p.join("drive_c/users/steamuser"));
        }
        out.extend(users.into_iter().map(|u| u.join(REL)));
    }
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert(d.clone()));
    out
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    n.starts_with("achievement-") && n.ends_with(".xml")
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Default)]
pub struct EaEmu {
    dirs: Vec<PathBuf>,
    /// file -> achievement ids already reported
    known: HashMap<PathBuf, HashSet<String>>,
    matched: usize,
    unmatched_games: HashSet<String>,
}

impl EaEmu {
    /// (set_id, achievement_id) for a grant, preferring the game's primary list.
    fn resolve(ctx: &Ctx, game_id: &str, g: &Grant) -> Option<(String, String)> {
        ctx.db()
            .with(|c| {
                let mut sets = db::sets_for_game(c, game_id)?;
                sets.sort_by_key(|s| !s.is_primary);
                let want = norm(&g.name);
                let suffix = format!("_{}", g.id);
                for s in &sets {
                    let achs = db::achievements_for_set(c, &s.id)?;
                    let hit = achs
                        .iter()
                        .find(|a| !want.is_empty() && norm(&a.name) == want)
                        .or_else(|| achs.iter().find(|a| a.id == g.id || a.id.ends_with(&suffix)));
                    if let Some(a) = hit {
                        return Ok(Some((s.id.clone(), a.id.clone())));
                    }
                }
                Ok(None)
            })
            .ok()
            .flatten()
    }

    fn check_file(&mut self, ctx: &Ctx, path: &Path, silent: bool) {
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let rec = parse(&text);
        let gname = norm(&rec.game_name);
        let Some(game) = ctx.games.iter().find(|g| !gname.is_empty() && norm(&g.name) == gname) else {
            if !rec.game_name.is_empty() && self.unmatched_games.insert(rec.game_name.clone()) {
                ctx.log("info", format!("EA emulator records found for \"{}\", which isn't in the library", rec.game_name));
            }
            return;
        };
        let first_look = !self.known.contains_key(path);
        let known = self.known.entry(path.to_path_buf()).or_default();
        let mut grants = rec.grants.clone();
        grants.sort_by_key(|g| g.at.unwrap_or(i64::MAX));
        for g in grants {
            if !silent && known.contains(&g.id) {
                continue;
            }
            known.insert(g.id.clone());
            match Self::resolve(ctx, &game.id, &g) {
                Some((set_id, achievement_id)) => {
                    ctx.report(UnlockTarget::Direct { set_id, achievement_id }, g.at, "ea_emu", silent || first_look);
                }
                None => ctx.log(
                    "warn",
                    format!("{}: \"{}\" (id {}) has no matching achievement in its list", game.name, g.name, g.id),
                ),
            }
        }
    }
}

impl Detector for EaEmu {
    fn id(&self) -> &'static str {
        "ea_emu"
    }
    fn label(&self) -> &'static str {
        "EA offline emulator records"
    }
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.ea_emu
    }

    fn watches(&mut self, ctx: &Ctx) -> Vec<WatchSpec> {
        self.dirs = dirs(&ctx.prefixes);
        self.dirs.iter().map(|d| WatchSpec { path: d.clone(), recursive: false }).collect()
    }

    fn sync(&mut self, ctx: &Ctx, silent: bool) {
        if self.dirs.is_empty() {
            self.dirs = dirs(&ctx.prefixes);
        }
        let all: Vec<PathBuf> = self.dirs.iter().flat_map(|d| files(d)).collect();
        self.matched = all.len();
        for f in all {
            self.check_file(ctx, &f, silent);
        }
    }

    fn changed(&mut self, ctx: &Ctx, paths: &[PathBuf]) {
        let mut todo: HashSet<PathBuf> = HashSet::new();
        for p in paths {
            if p.is_file() && self.dirs.iter().any(|d| p.starts_with(d)) {
                todo.insert(p.clone());
            } else if self.dirs.iter().any(|d| d.starts_with(p) || p.starts_with(d)) {
                todo.extend(self.dirs.iter().flat_map(|d| files(d)));
            }
        }
        todo.retain(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            n.starts_with("achievement-") && n.ends_with(".xml")
        });
        for f in todo {
            self.check_file(ctx, &f, false);
        }
    }

    fn state(&self) -> (&'static str, String) {
        if self.matched == 0 {
            ("idle", "No EA emulator achievement records yet (watching for them)".into())
        } else {
            ("ok", format!("{} record file(s)", self.matched))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lsx_records() {
        let xml = r#"<Achievements GameName="FIFA 22" ContentId="196837">
    <Achievement Id="29" Count="1" Progress="1" Grant="2026-07-17T22:09:57" Name="Total Football"/>
    <Achievement Id="3" Count="5" Progress="2" Name="In progress"/>
    <Achievement Id="7" Count="1" Progress="1" Grant="2026-09-13T10:25:28" Name="Dead-ball &amp; more"/>
</Achievements>"#;
        let r = parse(xml);
        assert_eq!(r.game_name, "FIFA 22");
        assert_eq!(r.grants.len(), 2);
        assert_eq!(r.grants[0].id, "29");
        assert_eq!(r.grants[1].name, "Dead-ball & more");
        assert!(r.grants[0].at.is_some());
    }

    #[test]
    fn real_file_if_present() {
        let p = runners::home().join(".wine/drive_c/users/steamuser").join(REL).join("achievement-50072_196837_50844.xml");
        let Ok(t) = std::fs::read_to_string(&p) else { return };
        let r = parse(&t);
        println!("{} -> {:?}", r.game_name, r.grants);
        assert!(!r.grants.is_empty());
    }
}
