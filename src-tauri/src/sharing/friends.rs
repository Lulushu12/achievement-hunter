//! Friend storage (the `friends` table) and matching friends' games/sets to ours.
use super::identity;
use super::profile::{ProfileFile, ProfileGame, ProfilePayload, ProfileSet};
use crate::models::{AchievementSet, Friend, Game};
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

pub struct StoredFriend {
    pub public_key: String,
    pub name: String,
    pub approved: bool,
    pub last_seen: Option<String>,
    pub profile: Option<ProfilePayload>,
}

impl StoredFriend {
    pub fn to_model(&self) -> Friend {
        let (games, unlocked) = match &self.profile {
            Some(p) => (p.games.len() as i64, p.unlocked_count()),
            None => (0, 0),
        };
        Friend {
            public_key: self.public_key.clone(),
            fingerprint: identity::fingerprint_hex(&self.public_key),
            name: self.name.clone(),
            approved: self.approved,
            last_seen: self.last_seen.clone(),
            games,
            unlocked,
        }
    }
}

fn parse_stored(json: &str) -> Option<ProfilePayload> {
    // Stored profiles were verified on import; don't pay for re-verification on every read.
    serde_json::from_str::<ProfileFile>(json).ok().map(|f| f.payload)
}

pub fn all(c: &Connection) -> Result<Vec<StoredFriend>> {
    let mut stmt =
        c.prepare("SELECT public_key, name, approved, last_seen, profile_json FROM friends ORDER BY approved, name")?;
    let rows = stmt.query_map([], |r| {
        let json: String = r.get(4)?;
        Ok(StoredFriend {
            public_key: r.get(0)?,
            name: r.get(1)?,
            approved: r.get(2)?,
            last_seen: r.get(3)?,
            profile: parse_stored(&json),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(c: &Connection, key: &str) -> Result<Option<StoredFriend>> {
    Ok(all(c)?.into_iter().find(|f| f.public_key == key))
}

pub enum Upsert {
    New,
    Updated,
    /// The stored profile is newer than the imported one.
    Stale,
}

/// Store a verified profile. New keys start unapproved; known keys keep their approval state.
pub fn upsert(c: &Connection, file: &ProfileFile) -> Result<Upsert> {
    let p = &file.payload;
    let json = serde_json::to_string(file)?;
    let existing: Option<Option<String>> = c
        .query_row("SELECT last_seen FROM friends WHERE public_key = ?1", [&p.public_key], |r| r.get(0))
        .optional()?;
    match existing {
        None => {
            c.execute(
                "INSERT INTO friends (public_key, name, approved, last_seen, profile_json) VALUES (?1, ?2, 0, ?3, ?4)",
                params![p.public_key, p.name, p.exported_at, json],
            )?;
            Ok(Upsert::New)
        }
        Some(Some(seen)) if is_older(&p.exported_at, &seen) => Ok(Upsert::Stale),
        Some(_) => {
            c.execute(
                "UPDATE friends SET name = ?2, last_seen = ?3, profile_json = ?4 WHERE public_key = ?1",
                params![p.public_key, p.name, p.exported_at, json],
            )?;
            Ok(Upsert::Updated)
        }
    }
}

fn is_older(new: &str, stored: &str) -> bool {
    match (chrono::DateTime::parse_from_rfc3339(new), chrono::DateTime::parse_from_rfc3339(stored)) {
        (Ok(a), Ok(b)) => a < b,
        _ => false,
    }
}

pub fn set_approved(c: &Connection, key: &str, approved: bool) -> Result<bool> {
    Ok(c.execute("UPDATE friends SET approved = ?2 WHERE public_key = ?1", params![key, approved])? > 0)
}

pub fn remove(c: &Connection, key: &str) -> Result<bool> {
    Ok(c.execute("DELETE FROM friends WHERE public_key = ?1", [key])? > 0)
}

// ------------------------------------------------------------------ matching

pub fn normalize_name(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

fn same_ref(platform: &str, source_ref: Option<&str>, other_platform: &str, other_ref: Option<&str>) -> bool {
    matches!((source_ref, other_ref), (Some(a), Some(b)) if !a.is_empty() && a == b && platform == other_platform)
}

/// Find the friend's entry for our game: Steam appid, then any shared (platform, sourceRef), then name.
pub fn match_game<'a>(ours: &Game, our_sets: &[AchievementSet], theirs: &'a [ProfileGame]) -> Option<&'a ProfileGame> {
    if let Some(appid) = ours.steam_appid {
        if let Some(g) = theirs.iter().find(|g| g.steam_appid == Some(appid)) {
            return Some(g);
        }
    }
    let by_ref = theirs.iter().find(|g| {
        g.sets.iter().any(|ts| {
            our_sets
                .iter()
                .any(|os| same_ref(&os.platform, os.source_ref.as_deref(), &ts.platform, ts.source_ref.as_deref()))
        })
    });
    if by_ref.is_some() {
        return by_ref;
    }
    let name = normalize_name(&ours.name);
    if name.is_empty() {
        return None;
    }
    theirs.iter().find(|g| normalize_name(&g.name) == name)
}

/// Find the friend's set matching one of ours: (platform, sourceRef), then set key.
pub fn match_set<'a>(ours: &AchievementSet, theirs: &'a ProfileGame) -> Option<&'a ProfileSet> {
    theirs
        .sets
        .iter()
        .find(|ts| same_ref(&ours.platform, ours.source_ref.as_deref(), &ts.platform, ts.source_ref.as_deref()))
        .or_else(|| theirs.sets.iter().find(|ts| ts.key == ours.set_key))
}
