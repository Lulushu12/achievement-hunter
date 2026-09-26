//! SQLite storage. One connection behind a mutex; all access goes through `Db::with`.
//! Unlocks live in their own table (not on achievements) so refreshing a list never loses progress.
use crate::models::*;
use crate::settings::Settings;
use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn unix_to_iso(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(now_iso)
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut last_us = true;
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
            last_us = false;
        } else if !last_us {
            out.push('_');
            last_us = true;
        }
    }
    out.trim_matches('_').to_string()
}

pub fn set_id(game_id: &str, set_key: &str) -> String {
    format!("{game_id}:{set_key}")
}

/// Filesystem layout under ~/.local/share/achievement-hunter.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    /// User-provided achievement pack files (*.json).
    pub packs: PathBuf,
    /// Per-game detection rule files (*.json).
    pub rules: PathBuf,
    /// Downloaded icons/covers.
    pub images: PathBuf,
    /// Custom sounds copied in by the user.
    pub sounds: PathBuf,
    /// Our signing key + exported profile.
    pub profile: PathBuf,
    pub db: PathBuf,
}

impl Paths {
    pub fn new() -> Result<Self> {
        let root = dirs::data_dir().ok_or_else(|| anyhow!("no data dir"))?.join("achievement-hunter");
        let p = Self {
            packs: root.join("achievements"),
            rules: root.join("rules"),
            images: root.join("cache").join("images"),
            sounds: root.join("sounds"),
            profile: root.join("profile"),
            db: root.join("achievements.db"),
            root,
        };
        for d in [&p.root, &p.packs, &p.rules, &p.images, &p.sounds, &p.profile] {
            std::fs::create_dir_all(d)?;
        }
        Ok(p)
    }

    /// Bundled read-only packs/rules: `$AH_BUNDLED_DIR`, then `<exe>/../share/achievement-hunter`
    /// (installed builds), then the source tree (dev builds).
    pub fn bundled_dir(sub: &str) -> PathBuf {
        if let Some(d) = std::env::var_os("AH_BUNDLED_DIR") {
            return PathBuf::from(d).join(sub);
        }
        if let Some(installed) = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.join("../share/achievement-hunter").join(sub)))
            .filter(|p| p.is_dir())
        {
            return installed;
        }
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(sub)
    }
}

pub struct Db {
    conn: Mutex<Connection>,
}

const SCHEMA_VERSION: i64 = 1;

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;")?;
        let db = Self { conn: Mutex::new(conn) };
        db.migrate()?;
        Ok(db)
    }

    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = self.conn.lock().map_err(|_| anyhow!("db lock poisoned"))?;
        f(&conn)
    }

    pub fn with_tx<T>(&self, f: impl FnOnce(&rusqlite::Transaction) -> Result<T>) -> Result<T> {
        let mut conn = self.conn.lock().map_err(|_| anyhow!("db lock poisoned"))?;
        let tx = conn.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn migrate(&self) -> Result<()> {
        self.with(|c| {
            let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            if version < 1 {
                // Pre-release scaffold tables had an incompatible shape and only held example data.
                c.execute_batch(
                    "DROP TABLE IF EXISTS achievements; DROP TABLE IF EXISTS games;",
                )?;
                c.execute_batch(SCHEMA_V1)?;
            }
            c.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))?;
            Ok(())
        })
    }
}

const SCHEMA_V1: &str = r#"
CREATE TABLE games (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    sort_name TEXT,
    cover TEXT,
    steam_appid INTEGER,
    exe_names TEXT NOT NULL DEFAULT '[]',
    runner TEXT,
    install_path TEXT,
    prefix_path TEXT,
    favorite INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    added_at TEXT NOT NULL,
    last_played_at TEXT,
    playtime_sec INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_games_appid ON games(steam_appid);

CREATE TABLE achievement_sets (
    id TEXT PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    set_key TEXT NOT NULL,
    name TEXT NOT NULL,
    platform TEXT NOT NULL,
    source TEXT NOT NULL,
    source_ref TEXT,
    fetched_at TEXT,
    is_primary INTEGER NOT NULL DEFAULT 0,
    UNIQUE (game_id, set_key)
);
CREATE INDEX idx_sets_ref ON achievement_sets(source, source_ref);

CREATE TABLE achievements (
    set_id TEXT NOT NULL REFERENCES achievement_sets(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    icon TEXT,
    icon_locked TEXT,
    points INTEGER,
    rarity_pct REAL,
    hidden INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    custom INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (set_id, id)
);

-- Deliberately no FK: unlocks must survive a list being refreshed or temporarily removed.
CREATE TABLE unlocks (
    set_id TEXT NOT NULL,
    achievement_id TEXT NOT NULL,
    unlocked_at TEXT NOT NULL,
    source TEXT NOT NULL,
    PRIMARY KEY (set_id, achievement_id)
);
CREATE INDEX idx_unlocks_time ON unlocks(unlocked_at);

CREATE TABLE collections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT '#888888',
    icon TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE collection_games (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id, game_id)
);

CREATE TABLE discovered (
    key TEXT PRIMARY KEY,
    data TEXT NOT NULL,
    game_id TEXT,
    dismissed INTEGER NOT NULL DEFAULT 0,
    seen_at TEXT NOT NULL
);

CREATE TABLE friends (
    public_key TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    approved INTEGER NOT NULL DEFAULT 0,
    last_seen TEXT,
    profile_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts TEXT NOT NULL,
    level TEXT NOT NULL,
    area TEXT NOT NULL,
    message TEXT NOT NULL
);

CREATE TABLE play_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    game_id TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    started_at TEXT NOT NULL,
    ended_at TEXT
);

-- Free-form persistent state for detectors/sources (cursors, file hashes, ETags…).
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"#;

// ------------------------------------------------------------------ row mappers

fn game_from_row(r: &Row) -> rusqlite::Result<Game> {
    let exe: String = r.get("exe_names")?;
    Ok(Game {
        id: r.get("id")?,
        name: r.get("name")?,
        sort_name: r.get("sort_name")?,
        cover: r.get("cover")?,
        steam_appid: r.get("steam_appid")?,
        exe_names: serde_json::from_str(&exe).unwrap_or_default(),
        runner: r.get("runner")?,
        install_path: r.get("install_path")?,
        prefix_path: r.get("prefix_path")?,
        favorite: r.get("favorite")?,
        hidden: r.get("hidden")?,
        notes: r.get("notes")?,
        added_at: r.get("added_at")?,
        last_played_at: r.get("last_played_at")?,
        playtime_sec: r.get("playtime_sec")?,
    })
}

fn set_from_row(r: &Row) -> rusqlite::Result<AchievementSet> {
    Ok(AchievementSet {
        id: r.get("id")?,
        game_id: r.get("game_id")?,
        set_key: r.get("set_key")?,
        name: r.get("name")?,
        platform: r.get("platform")?,
        source: r.get("source")?,
        source_ref: r.get("source_ref")?,
        fetched_at: r.get("fetched_at")?,
        is_primary: r.get("is_primary")?,
    })
}

const ACH_SELECT: &str = "SELECT a.set_id, a.id, a.name, a.description, a.icon, a.icon_locked, a.points,
       a.rarity_pct, a.hidden, a.sort_order, a.custom, u.unlocked_at, u.source AS unlock_source
  FROM achievements a
  LEFT JOIN unlocks u ON u.set_id = a.set_id AND u.achievement_id = a.id";

fn ach_from_row(r: &Row) -> rusqlite::Result<Achievement> {
    Ok(Achievement {
        set_id: r.get("set_id")?,
        id: r.get("id")?,
        name: r.get("name")?,
        description: r.get("description")?,
        icon: r.get("icon")?,
        icon_locked: r.get("icon_locked")?,
        points: r.get("points")?,
        rarity_pct: r.get("rarity_pct")?,
        hidden: r.get("hidden")?,
        sort_order: r.get("sort_order")?,
        custom: r.get("custom")?,
        unlocked_at: r.get("unlocked_at")?,
        unlock_source: r.get("unlock_source")?,
    })
}

// ------------------------------------------------------------------ games

pub fn list_games(c: &Connection) -> Result<Vec<GameSummary>> {
    let mut stmt = c.prepare(
        "SELECT g.id, g.name, g.sort_name, g.cover, g.runner, g.last_played_at, g.playtime_sec,
                g.favorite, g.hidden, g.added_at,
                (SELECT COUNT(*) FROM achievements a JOIN achievement_sets s ON s.id = a.set_id
                  WHERE s.game_id = g.id AND s.is_primary = 1) AS total,
                (SELECT COUNT(*) FROM achievements a JOIN achievement_sets s ON s.id = a.set_id
                  JOIN unlocks u ON u.set_id = a.set_id AND u.achievement_id = a.id
                  WHERE s.game_id = g.id AND s.is_primary = 1) AS unlocked,
                (SELECT COALESCE(SUM(a.points),0) FROM achievements a JOIN achievement_sets s ON s.id = a.set_id
                  WHERE s.game_id = g.id AND s.is_primary = 1) AS points_total,
                (SELECT COALESCE(SUM(a.points),0) FROM achievements a JOIN achievement_sets s ON s.id = a.set_id
                  JOIN unlocks u ON u.set_id = a.set_id AND u.achievement_id = a.id
                  WHERE s.game_id = g.id AND s.is_primary = 1) AS points_unlocked,
                (SELECT MAX(u.unlocked_at) FROM unlocks u JOIN achievement_sets s ON s.id = u.set_id
                  WHERE s.game_id = g.id) AS last_unlock_at,
                (SELECT GROUP_CONCAT(DISTINCT s.platform) FROM achievement_sets s WHERE s.game_id = g.id) AS platforms,
                (SELECT GROUP_CONCAT(cg.collection_id) FROM collection_games cg WHERE cg.game_id = g.id) AS cols
           FROM games g",
    )?;
    let rows = stmt.query_map([], |r| {
        let platforms: Option<String> = r.get("platforms")?;
        let cols: Option<String> = r.get("cols")?;
        Ok(GameSummary {
            id: r.get("id")?,
            name: r.get("name")?,
            sort_name: r.get("sort_name")?,
            cover: r.get("cover")?,
            runner: r.get("runner")?,
            platforms: platforms.map(|p| p.split(',').map(String::from).collect()).unwrap_or_default(),
            total: r.get("total")?,
            unlocked: r.get("unlocked")?,
            points_total: r.get("points_total")?,
            points_unlocked: r.get("points_unlocked")?,
            last_unlock_at: r.get("last_unlock_at")?,
            last_played_at: r.get("last_played_at")?,
            playtime_sec: r.get("playtime_sec")?,
            favorite: r.get("favorite")?,
            hidden: r.get("hidden")?,
            collections: cols
                .map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect())
                .unwrap_or_default(),
            added_at: r.get("added_at")?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_game(c: &Connection, id: &str) -> Result<Option<Game>> {
    Ok(c.query_row("SELECT * FROM games WHERE id = ?1", [id], game_from_row).optional()?)
}

pub fn all_games(c: &Connection) -> Result<Vec<Game>> {
    let mut stmt = c.prepare("SELECT * FROM games")?;
    let rows = stmt.query_map([], game_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn find_game_by_appid(c: &Connection, appid: u32) -> Result<Option<Game>> {
    Ok(c.query_row("SELECT * FROM games WHERE steam_appid = ?1 LIMIT 1", [appid], game_from_row)
        .optional()?)
}

/// Picks a free id derived from the name.
pub fn unique_game_id(c: &Connection, name: &str) -> Result<String> {
    let base = { let s = slug(name); if s.is_empty() { "game".to_string() } else { s } };
    let mut id = base.clone();
    let mut n = 2;
    while c.query_row("SELECT 1 FROM games WHERE id = ?1", [&id], |_| Ok(())).optional()?.is_some() {
        id = format!("{base}_{n}");
        n += 1;
    }
    Ok(id)
}

pub fn insert_game(c: &Connection, g: &Game) -> Result<()> {
    c.execute(
        "INSERT INTO games (id, name, sort_name, cover, steam_appid, exe_names, runner, install_path,
                            prefix_path, favorite, hidden, notes, added_at, last_played_at, playtime_sec)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        params![
            g.id, g.name, g.sort_name, g.cover, g.steam_appid,
            serde_json::to_string(&g.exe_names)?, g.runner, g.install_path, g.prefix_path,
            g.favorite, g.hidden, g.notes,
            if g.added_at.is_empty() { now_iso() } else { g.added_at.clone() },
            g.last_played_at, g.playtime_sec
        ],
    )?;
    Ok(())
}

pub fn update_game(c: &Connection, id: &str, p: &GamePatch) -> Result<()> {
    let mut g = get_game(c, id)?.ok_or_else(|| anyhow!("game not found: {id}"))?;
    if let Some(v) = &p.name { g.name = v.clone(); }
    if let Some(v) = &p.sort_name { g.sort_name = Some(v.clone()).filter(|s| !s.is_empty()); }
    if let Some(v) = &p.cover { g.cover = Some(v.clone()).filter(|s| !s.is_empty()); }
    if let Some(v) = p.steam_appid { g.steam_appid = v; }
    if let Some(v) = &p.exe_names { g.exe_names = v.clone(); }
    if let Some(v) = &p.runner { g.runner = v.clone(); }
    if let Some(v) = &p.install_path { g.install_path = v.clone(); }
    if let Some(v) = &p.prefix_path { g.prefix_path = v.clone(); }
    if let Some(v) = p.favorite { g.favorite = v; }
    if let Some(v) = p.hidden { g.hidden = v; }
    if let Some(v) = &p.notes { g.notes = v.clone(); }
    c.execute(
        "UPDATE games SET name=?2, sort_name=?3, cover=?4, steam_appid=?5, exe_names=?6, runner=?7,
                install_path=?8, prefix_path=?9, favorite=?10, hidden=?11, notes=?12 WHERE id=?1",
        params![
            g.id, g.name, g.sort_name, g.cover, g.steam_appid, serde_json::to_string(&g.exe_names)?,
            g.runner, g.install_path, g.prefix_path, g.favorite, g.hidden, g.notes
        ],
    )?;
    Ok(())
}

pub fn delete_game(c: &Connection, id: &str) -> Result<()> {
    c.execute(
        "DELETE FROM unlocks WHERE set_id IN (SELECT id FROM achievement_sets WHERE game_id = ?1)",
        [id],
    )?;
    c.execute("DELETE FROM games WHERE id = ?1", [id])?;
    c.execute("UPDATE discovered SET game_id = NULL WHERE game_id = ?1", [id])?;
    Ok(())
}

// ------------------------------------------------------------------ sets & achievements

pub fn sets_for_game(c: &Connection, game_id: &str) -> Result<Vec<AchievementSet>> {
    let mut stmt = c.prepare(
        "SELECT * FROM achievement_sets WHERE game_id = ?1 ORDER BY is_primary DESC, name",
    )?;
    let rows = stmt.query_map([game_id], set_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_set(c: &Connection, set_id: &str) -> Result<Option<AchievementSet>> {
    Ok(c.query_row("SELECT * FROM achievement_sets WHERE id = ?1", [set_id], set_from_row).optional()?)
}

/// Sets whose `source_ref` matches (any source), e.g. all sets tied to a Steam appid.
pub fn sets_by_ref(c: &Connection, source_ref: &str) -> Result<Vec<AchievementSet>> {
    let mut stmt = c.prepare("SELECT * FROM achievement_sets WHERE source_ref = ?1")?;
    let rows = stmt.query_map([source_ref], set_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn achievements_for_set(c: &Connection, set_id: &str) -> Result<Vec<Achievement>> {
    let mut stmt = c.prepare(&format!("{ACH_SELECT} WHERE a.set_id = ?1 ORDER BY a.sort_order, a.name"))?;
    let rows = stmt.query_map([set_id], ach_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_achievement(c: &Connection, set_id: &str, id: &str) -> Result<Option<Achievement>> {
    Ok(c.query_row(&format!("{ACH_SELECT} WHERE a.set_id = ?1 AND a.id = ?2"), [set_id, id], ach_from_row)
        .optional()?)
}

pub fn upsert_set(c: &Connection, s: &AchievementSet) -> Result<()> {
    let has_primary: bool = c
        .query_row(
            "SELECT 1 FROM achievement_sets WHERE game_id = ?1 AND is_primary = 1 AND id != ?2",
            [&s.game_id, &s.id],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    c.execute(
        "INSERT INTO achievement_sets (id, game_id, set_key, name, platform, source, source_ref, fetched_at, is_primary)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name, platform=excluded.platform, source=excluded.source,
            source_ref=excluded.source_ref, fetched_at=excluded.fetched_at",
        params![
            s.id, s.game_id, s.set_key, s.name, s.platform, s.source, s.source_ref, s.fetched_at,
            s.is_primary || !has_primary
        ],
    )?;
    Ok(())
}

/// Replace a set's fetched achievements with a new list. User-created (custom) achievements are kept,
/// and unlock rows are untouched.
pub fn replace_fetched_achievements(c: &Connection, set_id: &str, list: &[FetchedAchievement]) -> Result<()> {
    c.execute("DELETE FROM achievements WHERE set_id = ?1 AND custom = 0", [set_id])?;
    let mut stmt = c.prepare(
        "INSERT INTO achievements (set_id, id, name, description, icon, icon_locked, points, rarity_pct, hidden, sort_order, custom)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0)
         ON CONFLICT(set_id, id) DO NOTHING",
    )?;
    for (i, a) in list.iter().enumerate() {
        stmt.execute(params![
            set_id, a.id, a.name, a.description, a.icon_url, a.icon_locked_url, a.points, a.rarity_pct,
            a.hidden, i as i64
        ])?;
    }
    Ok(())
}

pub fn upsert_custom_achievement(c: &Connection, set_id: &str, a: &AchievementInput) -> Result<String> {
    let id = match &a.id {
        Some(id) if !id.is_empty() => id.clone(),
        _ => {
            let base = { let s = slug(&a.name); if s.is_empty() { "achievement".into() } else { s } };
            let mut id = base.clone();
            let mut n = 2;
            while get_achievement(c, set_id, &id)?.is_some() {
                id = format!("{base}_{n}");
                n += 1;
            }
            id
        }
    };
    let next_order: i64 = c.query_row(
        "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM achievements WHERE set_id = ?1",
        [set_id],
        |r| r.get(0),
    )?;
    c.execute(
        "INSERT INTO achievements (set_id, id, name, description, icon, icon_locked, points, rarity_pct, hidden, sort_order, custom)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1)
         ON CONFLICT(set_id, id) DO UPDATE SET name=excluded.name, description=excluded.description,
            icon=excluded.icon, icon_locked=excluded.icon_locked, points=excluded.points,
            rarity_pct=excluded.rarity_pct, hidden=excluded.hidden, custom=1",
        params![set_id, id, a.name, a.description, a.icon, a.icon_locked, a.points, a.rarity_pct, a.hidden, next_order],
    )?;
    Ok(id)
}

pub fn delete_achievement(c: &Connection, set_id: &str, id: &str) -> Result<()> {
    c.execute("DELETE FROM achievements WHERE set_id = ?1 AND id = ?2", [set_id, id])?;
    c.execute("DELETE FROM unlocks WHERE set_id = ?1 AND achievement_id = ?2", [set_id, id])?;
    Ok(())
}

pub fn delete_set(c: &Connection, set_id: &str) -> Result<()> {
    let set = get_set(c, set_id)?;
    c.execute("DELETE FROM unlocks WHERE set_id = ?1", [set_id])?;
    c.execute("DELETE FROM achievement_sets WHERE id = ?1", [set_id])?;
    if let Some(s) = set {
        ensure_primary(c, &s.game_id)?;
    }
    Ok(())
}

pub fn set_primary(c: &Connection, set_id: &str) -> Result<()> {
    let s = get_set(c, set_id)?.ok_or_else(|| anyhow!("set not found"))?;
    c.execute("UPDATE achievement_sets SET is_primary = (id = ?2) WHERE game_id = ?1", [&s.game_id, set_id])?;
    Ok(())
}

fn ensure_primary(c: &Connection, game_id: &str) -> Result<()> {
    let has: bool = c
        .query_row("SELECT 1 FROM achievement_sets WHERE game_id=?1 AND is_primary=1", [game_id], |_| Ok(()))
        .optional()?
        .is_some();
    if !has {
        c.execute(
            "UPDATE achievement_sets SET is_primary = 1 WHERE id = (SELECT id FROM achievement_sets WHERE game_id=?1 ORDER BY name LIMIT 1)",
            [game_id],
        )?;
    }
    Ok(())
}

// ------------------------------------------------------------------ unlocks

/// Returns true when the row was newly inserted.
pub fn insert_unlock(c: &Connection, set_id: &str, ach_id: &str, at: &str, source: &str) -> Result<bool> {
    let n = c.execute(
        "INSERT OR IGNORE INTO unlocks (set_id, achievement_id, unlocked_at, source) VALUES (?1,?2,?3,?4)",
        params![set_id, ach_id, at, source],
    )?;
    Ok(n > 0)
}

pub fn remove_unlock(c: &Connection, set_id: &str, ach_id: &str) -> Result<()> {
    c.execute("DELETE FROM unlocks WHERE set_id = ?1 AND achievement_id = ?2", [set_id, ach_id])?;
    Ok(())
}

pub fn set_progress(c: &Connection, set_id: &str) -> Result<(i64, i64)> {
    Ok(c.query_row(
        "SELECT COUNT(*), COUNT(u.achievement_id) FROM achievements a
           LEFT JOIN unlocks u ON u.set_id = a.set_id AND u.achievement_id = a.id
          WHERE a.set_id = ?1",
        [set_id],
        |r| Ok((r.get::<_, i64>(1)?, r.get::<_, i64>(0)?)),
    )?)
}

pub fn recent_unlocks(c: &Connection, limit: i64) -> Result<Vec<RecentUnlock>> {
    let mut stmt = c.prepare(
        "SELECT a.set_id, a.id, a.name, a.description, a.icon, a.icon_locked, a.points, a.rarity_pct, a.hidden,
                a.sort_order, a.custom, u.unlocked_at, u.source AS unlock_source, g.id AS game_id, g.name AS game_name
           FROM unlocks u
           JOIN achievements a ON a.set_id = u.set_id AND a.id = u.achievement_id
           JOIN achievement_sets s ON s.id = u.set_id
           JOIN games g ON g.id = s.game_id
          ORDER BY u.unlocked_at DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        Ok(RecentUnlock {
            game_id: r.get("game_id")?,
            game_name: r.get("game_name")?,
            set_id: r.get("set_id")?,
            achievement: ach_from_row(r)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn stats(c: &Connection) -> Result<Stats> {
    let (games, achievements, unlocked, points): (i64, i64, i64, i64) = c.query_row(
        "SELECT (SELECT COUNT(*) FROM games WHERE hidden = 0),
                (SELECT COUNT(*) FROM achievements a JOIN achievement_sets s ON s.id=a.set_id WHERE s.is_primary=1),
                (SELECT COUNT(*) FROM unlocks u JOIN achievements a ON a.set_id=u.set_id AND a.id=u.achievement_id
                   JOIN achievement_sets s ON s.id=u.set_id WHERE s.is_primary=1),
                (SELECT COALESCE(SUM(a.points),0) FROM unlocks u JOIN achievements a ON a.set_id=u.set_id AND a.id=u.achievement_id
                   JOIN achievement_sets s ON s.id=u.set_id WHERE s.is_primary=1)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let completed_games: i64 = c.query_row(
        "SELECT COUNT(*) FROM achievement_sets s WHERE s.is_primary = 1
            AND (SELECT COUNT(*) FROM achievements a WHERE a.set_id = s.id) > 0
            AND (SELECT COUNT(*) FROM achievements a WHERE a.set_id = s.id)
              = (SELECT COUNT(*) FROM unlocks u JOIN achievements a ON a.set_id=u.set_id AND a.id=u.achievement_id WHERE u.set_id = s.id)",
        [],
        |r| r.get(0),
    )?;
    let rarest = c
        .query_row(
            "SELECT a.set_id, a.id, a.name, a.description, a.icon, a.icon_locked, a.points, a.rarity_pct, a.hidden,
                    a.sort_order, a.custom, u.unlocked_at, u.source AS unlock_source, g.id AS game_id, g.name AS game_name
               FROM unlocks u
               JOIN achievements a ON a.set_id = u.set_id AND a.id = u.achievement_id
               JOIN achievement_sets s ON s.id = u.set_id
               JOIN games g ON g.id = s.game_id
              WHERE a.rarity_pct IS NOT NULL ORDER BY a.rarity_pct ASC LIMIT 1",
            [],
            |r| {
                Ok(RecentUnlock {
                    game_id: r.get("game_id")?,
                    game_name: r.get("game_name")?,
                    set_id: r.get("set_id")?,
                    achievement: ach_from_row(r)?,
                })
            },
        )
        .optional()?;
    let mut stmt = c.prepare(
        "SELECT substr(unlocked_at, 1, 10) AS day, COUNT(*) FROM unlocks
          WHERE unlocked_at >= date('now', '-365 days') GROUP BY day ORDER BY day",
    )?;
    let per_day = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Stats { games, achievements, unlocked, points, completed_games, rarest, per_day })
}

// ------------------------------------------------------------------ collections

pub fn list_collections(c: &Connection) -> Result<Vec<Collection>> {
    let mut stmt = c.prepare("SELECT id, name, color, icon, sort_order FROM collections ORDER BY sort_order, name")?;
    let rows = stmt.query_map([], |r| {
        Ok(Collection { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, icon: r.get(3)?, sort_order: r.get(4)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn save_collection(c: &Connection, col: &Collection) -> Result<i64> {
    if col.id > 0 {
        c.execute(
            "UPDATE collections SET name=?2, color=?3, icon=?4, sort_order=?5 WHERE id=?1",
            params![col.id, col.name, col.color, col.icon, col.sort_order],
        )?;
        Ok(col.id)
    } else {
        c.execute(
            "INSERT INTO collections (name, color, icon, sort_order) VALUES (?1,?2,?3,?4)",
            params![col.name, col.color, col.icon, col.sort_order],
        )?;
        Ok(c.last_insert_rowid())
    }
}

pub fn delete_collection(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM collections WHERE id = ?1", [id])?;
    Ok(())
}

pub fn set_game_collection(c: &Connection, game_id: &str, collection_id: i64, member: bool) -> Result<()> {
    if member {
        c.execute(
            "INSERT OR IGNORE INTO collection_games (collection_id, game_id) VALUES (?1, ?2)",
            params![collection_id, game_id],
        )?;
    } else {
        c.execute(
            "DELETE FROM collection_games WHERE collection_id = ?1 AND game_id = ?2",
            params![collection_id, game_id],
        )?;
    }
    Ok(())
}

pub fn game_collections(c: &Connection, game_id: &str) -> Result<Vec<i64>> {
    let mut stmt = c.prepare("SELECT collection_id FROM collection_games WHERE game_id = ?1")?;
    let rows = stmt.query_map([game_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// ------------------------------------------------------------------ discovered

pub fn upsert_discovered(c: &Connection, d: &DiscoveredGame) -> Result<()> {
    c.execute(
        "INSERT INTO discovered (key, data, game_id, dismissed, seen_at) VALUES (?1, ?2, NULL, 0, ?3)
         ON CONFLICT(key) DO UPDATE SET data = excluded.data, seen_at = excluded.seen_at",
        params![d.key, serde_json::to_string(d)?, now_iso()],
    )?;
    Ok(())
}

pub fn list_discovered(c: &Connection) -> Result<Vec<DiscoveredGame>> {
    let mut stmt = c.prepare("SELECT data, game_id, dismissed FROM discovered ORDER BY key")?;
    let rows = stmt.query_map([], |r| {
        let data: String = r.get(0)?;
        let game_id: Option<String> = r.get(1)?;
        let dismissed: bool = r.get(2)?;
        Ok((data, game_id, dismissed))
    })?;
    let mut out = vec![];
    for row in rows {
        let (data, game_id, dismissed) = row?;
        if let Ok(mut d) = serde_json::from_str::<DiscoveredGame>(&data) {
            d.game_id = game_id;
            d.dismissed = dismissed;
            out.push(d);
        }
    }
    Ok(out)
}

pub fn get_discovered(c: &Connection, key: &str) -> Result<Option<DiscoveredGame>> {
    Ok(list_discovered(c)?.into_iter().find(|d| d.key == key))
}

pub fn link_discovered(c: &Connection, key: &str, game_id: Option<&str>) -> Result<()> {
    c.execute("UPDATE discovered SET game_id = ?2 WHERE key = ?1", params![key, game_id])?;
    Ok(())
}

pub fn dismiss_discovered(c: &Connection, key: &str, dismissed: bool) -> Result<()> {
    c.execute("UPDATE discovered SET dismissed = ?2 WHERE key = ?1", params![key, dismissed])?;
    Ok(())
}

// ------------------------------------------------------------------ settings / kv / activity

pub fn load_settings(c: &Connection) -> Result<Settings> {
    let raw: Option<String> =
        c.query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0)).optional()?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

pub fn save_settings(c: &Connection, s: &Settings) -> Result<()> {
    c.execute(
        "INSERT INTO settings (key, value) VALUES ('app', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [serde_json::to_string(s)?],
    )?;
    Ok(())
}

pub fn kv_get(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

pub fn kv_set(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.execute(
        "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

pub fn log_activity(c: &Connection, level: &str, area: &str, message: &str) -> Result<()> {
    c.execute(
        "INSERT INTO activity (ts, level, area, message) VALUES (?1, ?2, ?3, ?4)",
        params![now_iso(), level, area, message],
    )?;
    c.execute("DELETE FROM activity WHERE id <= (SELECT MAX(id) - 2000 FROM activity)", [])?;
    Ok(())
}

pub fn list_activity(c: &Connection, limit: i64) -> Result<Vec<ActivityEntry>> {
    let mut stmt = c.prepare("SELECT id, ts, level, area, message FROM activity ORDER BY id DESC LIMIT ?1")?;
    let rows = stmt.query_map([limit], |r| {
        Ok(ActivityEntry { id: r.get(0)?, ts: r.get(1)?, level: r.get(2)?, area: r.get(3)?, message: r.get(4)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// ------------------------------------------------------------------ play sessions

pub fn start_session(c: &Connection, game_id: &str) -> Result<i64> {
    c.execute(
        "INSERT INTO play_sessions (game_id, started_at) VALUES (?1, ?2)",
        params![game_id, now_iso()],
    )?;
    c.execute("UPDATE games SET last_played_at = ?2 WHERE id = ?1", params![game_id, now_iso()])?;
    Ok(c.last_insert_rowid())
}

pub fn end_session(c: &Connection, session_id: i64) -> Result<()> {
    let now = now_iso();
    let row: Option<(String, String)> = c
        .query_row(
            "SELECT game_id, started_at FROM play_sessions WHERE id = ?1 AND ended_at IS NULL",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((game_id, started)) = row {
        c.execute("UPDATE play_sessions SET ended_at = ?2 WHERE id = ?1", params![session_id, now])?;
        let secs = chrono::DateTime::parse_from_rfc3339(&started)
            .map(|s| (chrono::Utc::now() - s.with_timezone(&chrono::Utc)).num_seconds().max(0))
            .unwrap_or(0);
        c.execute(
            "UPDATE games SET playtime_sec = playtime_sec + ?2, last_played_at = ?3 WHERE id = ?1",
            params![game_id, secs, now],
        )?;
    }
    Ok(())
}

/// Close sessions left open by a crash (their duration is unknown, so they add no playtime).
pub fn close_dangling_sessions(c: &Connection) -> Result<()> {
    c.execute("UPDATE play_sessions SET ended_at = started_at WHERE ended_at IS NULL", [])?;
    Ok(())
}
