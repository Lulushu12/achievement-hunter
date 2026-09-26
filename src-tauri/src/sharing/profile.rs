//! Signed profile files (`achievement-hunter/profile@1`).
//!
//! The signature covers `serde_json::to_vec(&ProfilePayload)` — the payload struct's fixed
//! field order is the canonical form, so signer and verifier must both go through it.
use super::identity;
use crate::db;
use anyhow::{anyhow, bail, Result};
use ed25519_dalek::SigningKey;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "achievement-hunter/profile@1";
pub const SUFFIX: &str = ".ahprofile.json";

const MAX_GAMES: usize = 20_000;
const MAX_SETS_PER_GAME: usize = 32;
const MAX_UNLOCKS_PER_SET: usize = 20_000;
const MAX_ID_LEN: usize = 256;
const MAX_NAME_LEN: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePayload {
    pub format: String,
    pub public_key: String,
    pub name: String,
    pub exported_at: String,
    pub games: Vec<ProfileGame>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileGame {
    pub game_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_appid: Option<u32>,
    pub sets: Vec<ProfileSet>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSet {
    pub key: String,
    pub platform: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    pub name: String,
    pub total: i64,
    /// (achievement id, unlocked at)
    pub unlocked: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileFile {
    #[serde(flatten)]
    pub payload: ProfilePayload,
    pub signature: String,
}

impl ProfilePayload {
    pub fn canonical(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("profile payload always serializes")
    }

    pub fn unlocked_count(&self) -> i64 {
        self.games.iter().flat_map(|g| &g.sets).map(|s| s.unlocked.len() as i64).sum()
    }
}

pub fn sign(key: &SigningKey, payload: ProfilePayload) -> ProfileFile {
    let signature = identity::sign(key, &payload.canonical());
    ProfileFile { payload, signature }
}

fn check_str(what: &str, s: &str, max: usize) -> Result<()> {
    if s.len() > max {
        bail!("{what} is too long");
    }
    if s.chars().any(|c| c.is_control()) {
        bail!("{what} contains control characters");
    }
    Ok(())
}

fn validate(p: &ProfilePayload) -> Result<()> {
    if p.format != FORMAT {
        bail!("unsupported profile format {:?}", p.format);
    }
    check_str("name", &p.name, 128)?;
    check_str("exportedAt", &p.exported_at, 64)?;
    chrono::DateTime::parse_from_rfc3339(&p.exported_at).map_err(|_| anyhow!("exportedAt is not a timestamp"))?;
    if p.games.len() > MAX_GAMES {
        bail!("too many games");
    }
    for g in &p.games {
        check_str("game id", &g.game_id, MAX_ID_LEN)?;
        check_str("game name", &g.name, MAX_NAME_LEN)?;
        if g.sets.len() > MAX_SETS_PER_GAME {
            bail!("too many sets for {}", g.name);
        }
        for s in &g.sets {
            check_str("set key", &s.key, MAX_ID_LEN)?;
            check_str("platform", &s.platform, 64)?;
            check_str("source", &s.source, 64)?;
            check_str("set name", &s.name, MAX_NAME_LEN)?;
            if let Some(r) = &s.source_ref {
                check_str("sourceRef", r, MAX_ID_LEN)?;
            }
            if s.unlocked.len() > MAX_UNLOCKS_PER_SET || s.total < 0 {
                bail!("bad achievement counts in {}", s.name);
            }
            for (id, at) in &s.unlocked {
                check_str("achievement id", id, MAX_ID_LEN)?;
                check_str("unlock time", at, 64)?;
            }
        }
    }
    Ok(())
}

/// Parse, validate and verify an untrusted profile file.
pub fn parse_and_verify(bytes: &[u8]) -> Result<ProfileFile> {
    let file: ProfileFile = serde_json::from_slice(bytes).map_err(|e| anyhow!("malformed profile file: {e}"))?;
    identity::parse_public(&file.payload.public_key)?;
    identity::verify(&file.payload.public_key, &file.payload.canonical(), &file.signature)
        .map_err(|e| anyhow!("profile signature is invalid ({e}) — the file was modified or is not from the key it claims"))?;
    validate(&file.payload)?;
    Ok(file)
}

/// Snapshot of our library: every non-hidden game with at least one set.
pub fn build(c: &Connection, public_key: &str, name: &str) -> Result<ProfilePayload> {
    let mut games = vec![];
    for g in db::all_games(c)? {
        if g.hidden {
            continue;
        }
        let mut sets = vec![];
        for s in db::sets_for_game(c, &g.id)? {
            let achs = db::achievements_for_set(c, &s.id)?;
            let unlocked = achs
                .iter()
                .filter_map(|a| a.unlocked_at.as_ref().map(|t| (a.id.clone(), t.clone())))
                .collect();
            sets.push(ProfileSet {
                key: s.set_key,
                platform: s.platform,
                source: s.source,
                source_ref: s.source_ref,
                name: s.name,
                total: achs.len() as i64,
                unlocked,
            });
        }
        if sets.is_empty() {
            continue;
        }
        games.push(ProfileGame { game_id: g.id, name: g.name, steam_appid: g.steam_appid, sets });
    }
    games.sort_by(|a, b| a.game_id.cmp(&b.game_id));
    Ok(ProfilePayload {
        format: FORMAT.into(),
        public_key: public_key.into(),
        name: name.into(),
        exported_at: db::now_iso(),
        games,
    })
}
