//! Achievement pack files (`achievement-hunter/pack@1`): one JSON file describing one game's
//! achievement lists (and optionally its detection rules). Also accepts the legacy
//! `{ game, game_id, achievements }` shape.
use super::{clean_text, images, read_limited, valid_id, write_atomic, MAX_IMPORT_BYTES};
use crate::db::{self, set_id, Paths};
use crate::library;
use crate::models::*;
use anyhow::{anyhow, bail, Context, Result};
use notify_debouncer_full::notify::{EventKind, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::AppHandle;

pub const FORMAT: &str = "achievement-hunter/pack@1";

const MAX_SETS: usize = 32;
const MAX_ACHIEVEMENTS_PER_SET: usize = 5_000;
const MAX_ACHIEVEMENTS_TOTAL: usize = 20_000;
const MAX_RULES_BYTES: usize = 1024 * 1024;
const MAX_MESSAGES: usize = 20;
/// Bump to force every pack to reload once after a loader change.
const HASH_VERSION: &str = "1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackFile {
    pub format: String,
    pub game: PackGame,
    pub sets: Vec<PackSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackGame {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_appid: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exe_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackSet {
    pub key: String,
    pub name: String,
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    pub achievements: Vec<PackAchievement>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackAchievement {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_locked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

#[derive(Deserialize)]
struct LegacyPack {
    game: String,
    game_id: String,
    achievements: Vec<LegacyAchievement>,
}

#[derive(Deserialize)]
struct LegacyAchievement {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
}

/// True when a JSON document looks like a pack (current or legacy shape).
pub fn is_pack(v: &Value) -> bool {
    match v.get("format").and_then(Value::as_str) {
        Some(f) => f == FORMAT,
        None => v.get("game").is_some_and(Value::is_string) && v.get("achievements").is_some_and(Value::is_array),
    }
}

/// Parse and normalize an untrusted pack. Icons are not resolved yet (see `resolve_images`).
pub fn parse(v: Value, messages: &mut Vec<String>) -> Result<PackFile> {
    let pack = match v.get("format").and_then(Value::as_str) {
        Some(FORMAT) => serde_json::from_value::<PackFile>(v).map_err(|e| anyhow!("malformed pack: {e}"))?,
        Some(other) => bail!("unsupported format {other:?}"),
        None => {
            let l: LegacyPack = serde_json::from_value(v).map_err(|e| anyhow!("malformed legacy pack: {e}"))?;
            PackFile {
                format: FORMAT.into(),
                game: PackGame { id: l.game_id, name: l.game, steam_appid: None, exe_names: vec![], cover: None },
                sets: vec![PackSet {
                    key: "custom".into(),
                    name: "Custom".into(),
                    platform: "custom".into(),
                    source: None,
                    source_ref: None,
                    achievements: l
                        .achievements
                        .into_iter()
                        .map(|a| PackAchievement {
                            id: a.id,
                            name: a.name,
                            description: a.description,
                            icon: None,
                            icon_locked: None,
                            points: None,
                            rarity_pct: None,
                            hidden: false,
                        })
                        .collect(),
                }],
                rules: None,
            }
        }
    };
    normalize(pack, messages)
}

fn id_or_slug(raw: &str, fallback: &str) -> Option<String> {
    let t = raw.trim();
    if valid_id(t) {
        return Some(t.to_string());
    }
    [t, fallback].into_iter().map(db::slug).find(|s| valid_id(s))
}

fn normalize(p: PackFile, messages: &mut Vec<String>) -> Result<PackFile> {
    let name = clean_text(&p.game.name, 128, false);
    if name.is_empty() {
        bail!("game.name is empty");
    }
    let id = id_or_slug(&p.game.id, &name).ok_or_else(|| anyhow!("game.id {:?} is not usable", p.game.id))?;
    let exe_names = p
        .game
        .exe_names
        .iter()
        .map(|e| clean_text(e, 128, false))
        .filter(|e| !e.is_empty() && !e.contains(['/', '\\']))
        .take(32)
        .collect();
    let rules = match p.rules {
        None | Some(Value::Null) => None,
        Some(r @ Value::Object(_)) => {
            if serde_json::to_vec(&r)?.len() > MAX_RULES_BYTES {
                messages.push("rules ignored: larger than 1 MB".into());
                None
            } else {
                Some(r)
            }
        }
        Some(_) => {
            messages.push("rules ignored: not a JSON object".into());
            None
        }
    };
    if p.sets.len() > MAX_SETS {
        bail!("too many sets ({} > {MAX_SETS})", p.sets.len());
    }
    let mut keys = HashSet::new();
    let mut total = 0usize;
    let mut sets = vec![];
    for s in p.sets {
        let Some(key) = id_or_slug(&s.key, &s.name) else {
            messages.push(format!("set {:?} skipped: invalid key", s.key));
            continue;
        };
        if !keys.insert(key.clone()) {
            messages.push(format!("set {key:?} skipped: duplicate key"));
            continue;
        }
        let platform = id_or_slug(&s.platform.to_lowercase(), "custom").unwrap_or_else(|| "custom".into());
        let source = s
            .source
            .as_deref()
            .and_then(|x| id_or_slug(&x.to_lowercase(), "pack"))
            .unwrap_or_else(|| "pack".into());
        let source_ref = s.source_ref.map(|r| clean_text(&r, 256, false)).filter(|r| !r.is_empty());
        let set_name = Some(clean_text(&s.name, 128, false)).filter(|n| !n.is_empty()).unwrap_or_else(|| platform.clone());
        if s.achievements.len() > MAX_ACHIEVEMENTS_PER_SET {
            bail!("set {key:?} has too many achievements ({})", s.achievements.len());
        }
        total += s.achievements.len();
        if total > MAX_ACHIEVEMENTS_TOTAL {
            bail!("pack has too many achievements");
        }
        let mut ids = HashSet::new();
        let mut achievements = vec![];
        for a in s.achievements {
            let aid = clean_text(&a.id, 256, false);
            if aid.is_empty() || !ids.insert(aid.clone()) {
                messages.push(format!("achievement {:?} in set {key:?} skipped: empty or duplicate id", a.id));
                continue;
            }
            achievements.push(PackAchievement {
                name: Some(clean_text(&a.name, 256, false)).filter(|n| !n.is_empty()).unwrap_or_else(|| aid.clone()),
                id: aid,
                description: clean_text(&a.description, 4000, true),
                icon: a.icon,
                icon_locked: a.icon_locked,
                points: a.points.map(|p| p.clamp(0, 100_000)),
                rarity_pct: a.rarity_pct.filter(|r| r.is_finite()).map(|r| r.clamp(0.0, 100.0)),
                hidden: a.hidden,
            });
        }
        sets.push(PackSet { key, name: set_name, platform, source: Some(source), source_ref, achievements });
    }
    Ok(PackFile {
        format: FORMAT.into(),
        game: PackGame { id, name, steam_appid: p.game.steam_appid.filter(|a| *a > 0), exe_names, cover: p.game.cover },
        sets,
        rules,
    })
}

/// Replace every icon/cover with a safe reference (URL or cached file); drop the rest.
pub fn resolve_images(pack: &mut PackFile, images_dir: &Path, messages: &mut Vec<String>) {
    let mut dropped = 0usize;
    let mut first_reason = None;
    let mut fix = |v: &mut Option<String>| {
        if let Some(raw) = v.take() {
            match images::sanitize(images_dir, &raw) {
                Ok(safe) => *v = safe,
                Err(e) => {
                    dropped += 1;
                    first_reason.get_or_insert_with(|| e.to_string());
                }
            }
        }
    };
    fix(&mut pack.game.cover);
    for s in &mut pack.sets {
        for a in &mut s.achievements {
            fix(&mut a.icon);
            fix(&mut a.icon_locked);
        }
    }
    if dropped > 0 {
        messages.push(format!("{dropped} image reference(s) ignored: {}", first_reason.unwrap_or_default()));
    }
}

pub struct Applied {
    pub game_id: String,
    pub game_created: bool,
    /// The cover we filled in, if the game had none.
    pub cover_set: Option<String>,
    pub set_ids: Vec<String>,
}

/// Write a normalized pack into the library. Never clobbers user-edited game fields.
pub fn apply_to_db(c: &rusqlite::Connection, pack: &PackFile) -> Result<Applied> {
    let g = &pack.game;
    let mut existing = match g.steam_appid {
        Some(a) => db::find_game_by_appid(c, a)?,
        None => None,
    };
    if existing.is_none() {
        existing = db::get_game(c, &g.id)?
            .filter(|e| e.steam_appid.is_none() || g.steam_appid.is_none() || e.steam_appid == g.steam_appid);
    }
    let (game_id, game_created, cover_set) = match existing {
        Some(e) => {
            c.execute(
                "UPDATE games SET steam_appid = COALESCE(steam_appid, ?2), cover = COALESCE(cover, ?3),
                        exe_names = CASE WHEN exe_names = '[]' THEN ?4 ELSE exe_names END WHERE id = ?1",
                rusqlite::params![e.id, g.steam_appid, g.cover, serde_json::to_string(&g.exe_names)?],
            )?;
            let cover_set = if e.cover.is_none() { g.cover.clone() } else { None };
            (e.id, false, cover_set)
        }
        None => {
            let id = if db::get_game(c, &g.id)?.is_none() { g.id.clone() } else { db::unique_game_id(c, &g.name)? };
            db::insert_game(
                c,
                &Game {
                    id: id.clone(),
                    name: g.name.clone(),
                    steam_appid: g.steam_appid,
                    exe_names: g.exe_names.clone(),
                    cover: g.cover.clone(),
                    ..Default::default()
                },
            )?;
            (id, true, g.cover.clone())
        }
    };
    let mut set_ids = vec![];
    for s in &pack.sets {
        let sid = set_id(&game_id, &s.key);
        db::upsert_set(
            c,
            &AchievementSet {
                id: sid.clone(),
                game_id: game_id.clone(),
                set_key: s.key.clone(),
                name: s.name.clone(),
                platform: s.platform.clone(),
                source: s.source.clone().unwrap_or_else(|| "pack".into()),
                source_ref: s.source_ref.clone(),
                fetched_at: Some(db::now_iso()),
                is_primary: false,
            },
        )?;
        let list: Vec<FetchedAchievement> = s
            .achievements
            .iter()
            .map(|a| FetchedAchievement {
                id: a.id.clone(),
                name: a.name.clone(),
                description: a.description.clone(),
                icon_url: a.icon.clone(),
                icon_locked_url: a.icon_locked.clone(),
                points: a.points,
                rarity_pct: a.rarity_pct,
                hidden: a.hidden,
            })
            .collect();
        db::replace_fetched_achievements(c, &sid, &list)?;
        set_ids.push(sid);
    }
    Ok(Applied { game_id, game_created, cover_set, set_ids })
}

/// Load a parsed JSON pack into the library (images, DB, rules). `label` names it in messages.
pub fn import_value(app: &AppHandle, v: Value, label: &str) -> Result<ImportResult> {
    let mut messages = vec![];
    let mut pack = parse(v, &mut messages)?;
    let images_dir = library::state(app).paths.images.clone();
    resolve_images(&mut pack, &images_dir, &mut messages);
    let applied = library::db(app).with_tx(|c| apply_to_db(c, &pack))?;

    if let Some(rules) = &pack.rules {
        match crate::detect::rules::load_text(app, &applied.game_id) {
            Ok(None) => {
                let text = serde_json::to_string_pretty(rules)?;
                match crate::detect::rules::save_text(app, &applied.game_id, &text) {
                    Ok(()) => {
                        messages.push("detection rules installed".into());
                        crate::detect::reload(app);
                    }
                    Err(e) => messages.push(format!("rules not saved: {e}")),
                }
            }
            Ok(Some(_)) => messages.push("rules skipped: you already have rules for this game".into()),
            Err(e) => messages.push(format!("rules not checked: {e}")),
        }
    }

    let achievements: usize = pack.sets.iter().map(|s| s.achievements.len()).sum();
    library::log(
        app,
        "info",
        "sharing",
        format!("Loaded pack {label}: {} ({} lists, {achievements} achievements)", pack.game.name, pack.sets.len()),
    );
    for m in messages.iter().take(MAX_MESSAGES) {
        library::log(app, "warn", "sharing", format!("Pack {label}: {m}"));
    }
    messages.truncate(MAX_MESSAGES);
    library::library_changed(app);

    if library::settings(app).sources.cache_images {
        let app2 = app.clone();
        let gid = applied.game_id.clone();
        let sids = applied.set_ids.clone();
        let mut cover = applied.cover_set.clone().filter(|c| c.starts_with("http"));
        tauri::async_runtime::spawn(async move {
            for sid in sids {
                if let Err(e) = crate::sources::cache_set_images(&app2, &sid, &gid, cover.take().as_deref()).await {
                    library::log(&app2, "warn", "sharing", format!("Image caching failed: {e}"));
                }
            }
            library::library_changed(&app2);
        });
    }

    Ok(ImportResult {
        kind: "pack".into(),
        games_added: applied.game_created as i64,
        sets_added: pack.sets.len() as i64,
        achievements_added: achievements as i64,
        friend: None,
        messages,
    })
}

fn file_label(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// Load one pack file from a packs folder. Unchanged files (same content hash as last load)
/// are skipped so games the user deleted don't come back on every start.
fn load_file(app: &AppHandle, path: &Path) -> Result<bool> {
    let bytes = read_limited(path, MAX_IMPORT_BYTES)?;
    let hash = format!("{HASH_VERSION}:{}", hex::encode(Sha256::digest(&bytes)));
    let kv_key = format!("sharing.pack_hash:{}", path.display());
    let store = library::db(app);
    if store.with(|c| db::kv_get(c, &kv_key))?.as_deref() == Some(hash.as_str()) {
        return Ok(false);
    }
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| anyhow!("not valid JSON: {e}"))?;
    if !is_pack(&v) {
        bail!("not an achievement pack (expected \"format\": \"{FORMAT}\")");
    }
    import_value(app, v, &file_label(path))?;
    store.with(|c| db::kv_set(c, &kv_key, &hash))?;
    Ok(true)
}

fn is_pack_path(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with(".json") && !name.starts_with('.') && !name.ends_with(super::profile::SUFFIX) && p.is_file()
}

fn load_dir(app: &AppHandle, dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| is_pack_path(p)).collect();
    files.sort();
    for f in files {
        if let Err(e) = load_file(app, &f) {
            library::log(app, "warn", "sharing", format!("Skipped pack {}: {e:#}", file_label(&f)));
        }
    }
}

static WATCHER: Mutex<Option<Debouncer<notify_debouncer_full::notify::RecommendedWatcher, RecommendedCache>>> =
    Mutex::new(None);

fn watch_user_packs(app: &AppHandle, dir: &Path) -> Result<()> {
    let app2 = app.clone();
    let mut debouncer = new_debouncer(Duration::from_millis(800), None, move |res: DebounceEventResult| {
        let Ok(events) = res else { return };
        let changed: BTreeSet<PathBuf> = events
            .iter()
            .filter(|e| !matches!(e.kind, EventKind::Remove(_) | EventKind::Access(_)))
            .flat_map(|e| e.paths.iter().cloned())
            .filter(|p| is_pack_path(p))
            .collect();
        for p in changed {
            if let Err(e) = load_file(&app2, &p) {
                library::log(&app2, "warn", "sharing", format!("Skipped pack {}: {e:#}", file_label(&p)));
            }
        }
    })?;
    debouncer.watch(dir, RecursiveMode::NonRecursive)?;
    *WATCHER.lock().map_err(|_| anyhow!("watcher lock poisoned"))? = Some(debouncer);
    Ok(())
}

/// Load bundled packs (project `achievements/`) then user packs (data dir), later wins.
pub fn load_all(app: &AppHandle) {
    let user_dir = library::state(app).paths.packs.clone();
    load_dir(app, &Paths::bundled_dir("achievements"));
    load_dir(app, &user_dir);
    if let Err(e) = watch_user_packs(app, &user_dir) {
        library::log(app, "warn", "sharing", format!("Can't watch {} for new packs: {e}", user_dir.display()));
    }
}

/// Build a pack for one game: every list (fetched + custom achievements), local images embedded.
pub fn build(app: &AppHandle, game_id: &str, include_rules: bool) -> Result<PackFile> {
    let (game, sets) = library::db(app).with(|c| {
        let game = db::get_game(c, game_id)?.ok_or_else(|| anyhow!("game not found"))?;
        let mut sets = vec![];
        for s in db::sets_for_game(c, game_id)? {
            let achs = db::achievements_for_set(c, &s.id)?;
            sets.push((s, achs));
        }
        Ok((game, sets))
    })?;
    if sets.is_empty() {
        bail!("{} has no achievement lists to export", game.name);
    }
    let rules = if include_rules {
        match crate::detect::rules::load_text(app, game_id)? {
            Some(text) => {
                let v: Value = serde_json::from_str(&text).context("this game's rules file is not valid JSON")?;
                Some(v).filter(Value::is_object)
            }
            None => None,
        }
    } else {
        None
    };
    let embed = |v: &Option<String>| v.as_deref().and_then(images::embed);
    Ok(PackFile {
        format: FORMAT.into(),
        game: PackGame {
            id: game.id.clone(),
            name: game.name.clone(),
            steam_appid: game.steam_appid,
            exe_names: game.exe_names.clone(),
            cover: embed(&game.cover),
        },
        sets: sets
            .into_iter()
            .map(|(s, achs)| PackSet {
                key: s.set_key,
                name: s.name,
                platform: s.platform,
                source: Some(s.source),
                source_ref: s.source_ref,
                achievements: achs
                    .into_iter()
                    .map(|a| PackAchievement {
                        icon: embed(&a.icon),
                        icon_locked: embed(&a.icon_locked),
                        id: a.id,
                        name: a.name,
                        description: a.description,
                        points: a.points,
                        rarity_pct: a.rarity_pct,
                        hidden: a.hidden,
                    })
                    .collect(),
            })
            .collect(),
        rules,
    })
}

pub fn export_pack(app: &AppHandle, game_id: &str, path: &str, include_rules: bool) -> anyhow::Result<()> {
    let pack = build(app, game_id, include_rules)?;
    let mut target = PathBuf::from(path);
    if target.is_dir() {
        target = target.join(format!("{}.json", pack.game.id));
    }
    write_atomic(&target, serde_json::to_string_pretty(&pack)?.as_bytes())?;
    library::log(app, "info", "sharing", format!("Exported {} to {}", pack.game.name, target.display()));
    Ok(())
}
