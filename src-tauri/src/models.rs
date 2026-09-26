//! Shared data types. Everything crossing the Rust <-> TS boundary is camelCase and
//! mirrored in `src/lib/types.ts` — keep both in sync.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub name: String,
    pub sort_name: Option<String>,
    /// Absolute local path of a cached cover image.
    pub cover: Option<String>,
    pub steam_appid: Option<u32>,
    /// Executable file names used to detect the game running (case-insensitive), e.g. ["GRID.exe"].
    pub exe_names: Vec<String>,
    /// Which runner launches it: "steam" | "lutris" | "heroic" | "wine" | "native" | custom.
    pub runner: Option<String>,
    pub install_path: Option<String>,
    /// Wine prefix root (the directory containing drive_c), if any.
    pub prefix_path: Option<String>,
    pub favorite: bool,
    pub hidden: bool,
    pub notes: String,
    pub added_at: String,
    pub last_played_at: Option<String>,
    pub playtime_sec: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GamePatch {
    pub name: Option<String>,
    pub sort_name: Option<String>,
    pub cover: Option<String>,
    pub steam_appid: Option<Option<u32>>,
    pub exe_names: Option<Vec<String>>,
    pub runner: Option<Option<String>>,
    pub install_path: Option<Option<String>>,
    pub prefix_path: Option<Option<String>>,
    pub favorite: Option<bool>,
    pub hidden: Option<bool>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSummary {
    pub id: String,
    pub name: String,
    pub sort_name: Option<String>,
    pub cover: Option<String>,
    pub runner: Option<String>,
    pub platforms: Vec<String>,
    pub total: i64,
    pub unlocked: i64,
    pub points_total: i64,
    pub points_unlocked: i64,
    pub last_unlock_at: Option<String>,
    pub last_played_at: Option<String>,
    pub playtime_sec: i64,
    pub favorite: bool,
    pub hidden: bool,
    pub collections: Vec<i64>,
    pub added_at: String,
}

/// One achievement list for a game. A game may have several (Steam list, Xbox 360 list, custom…).
/// `id` is always `"{game_id}:{set_key}"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementSet {
    pub id: String,
    pub game_id: String,
    pub set_key: String,
    pub name: String,
    /// "steam" | "xbox360" | "xboxone" | "gfwl" | "ps3" | "ps4" | "ps5" | "psvita" | "retro" | "custom" | …
    pub platform: String,
    /// Where the list came from: "steam_community" | "steam_local" | "exophase" | "retroachievements" | "pack" | "user".
    pub source: String,
    /// Source-specific key: Steam appid, Exophase slug, RA game id…
    pub source_ref: Option<String>,
    pub fetched_at: Option<String>,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    pub set_id: String,
    pub id: String,
    pub name: String,
    pub description: String,
    /// Local cached path when available, otherwise the remote URL.
    pub icon: Option<String>,
    pub icon_locked: Option<String>,
    pub points: Option<i64>,
    /// Global unlock percentage (0-100) when the source provides it.
    pub rarity_pct: Option<f64>,
    pub hidden: bool,
    pub sort_order: i64,
    /// True when created/edited by the user rather than fetched.
    pub custom: bool,
    pub unlocked_at: Option<String>,
    pub unlock_source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetDetail {
    pub set: AchievementSet,
    pub achievements: Vec<Achievement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDetail {
    pub game: Game,
    pub sets: Vec<SetDetail>,
    pub collections: Vec<i64>,
    pub friends: Vec<FriendProgress>,
}

/// Input for creating/editing a user-defined achievement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementInput {
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub icon_locked: Option<String>,
    pub points: Option<i64>,
    pub rarity_pct: Option<f64>,
    pub hidden: bool,
}

// ---------------------------------------------------------------- sources (list fetching)

/// A list returned by any source fetcher, before it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedSet {
    pub platform: String,
    pub source: String,
    pub source_ref: String,
    /// Human label for the set, e.g. "Xbox 360" or "Steam".
    pub name: String,
    pub game_name: String,
    pub cover_url: Option<String>,
    pub achievements: Vec<FetchedAchievement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedAchievement {
    /// Stable id within the source (Steam apiname, Exophase award id, RA id).
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub icon_locked_url: Option<String>,
    pub points: Option<i64>,
    pub rarity_pct: Option<f64>,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub source: String,
    pub source_ref: String,
    pub title: String,
    pub platform: String,
    pub achievement_count: Option<u32>,
    pub url: Option<String>,
    pub cover_url: Option<String>,
}

// ---------------------------------------------------------------- discovery / detection

/// A game found on disk by a runner scanner, not yet (necessarily) in the library.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredGame {
    /// Stable key: "{runner}:{external_id}", e.g. "steam:2225070", "lutris:grid-1784835131".
    pub key: String,
    pub runner: String,
    pub external_id: String,
    pub name: String,
    pub steam_appid: Option<u32>,
    pub exe_names: Vec<String>,
    pub install_path: Option<String>,
    pub prefix_path: Option<String>,
    /// Filled by the core: library game id this was merged into, if any.
    pub game_id: Option<String>,
    pub dismissed: bool,
    /// True when local achievement data was found for it (Steam cache, emulator files…).
    pub has_local_achievements: bool,
}

/// What a detector saw unlocked. The core resolves it to a stored achievement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UnlockTarget {
    /// Steam-style: appid + API name. Matches sets whose source_ref is the appid.
    #[serde(rename_all = "camelCase")]
    Steam { appid: u32, api_name: String },
    /// Direct reference to a stored achievement.
    #[serde(rename_all = "camelCase")]
    Direct { set_id: String, achievement_id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockReport {
    pub target: UnlockTarget,
    /// Unix seconds, if the source knows when it happened.
    pub unlocked_at: Option<i64>,
    /// Detector kind: "steam_client" | "steam_emu" | "rule" | "manual" | "import" | …
    pub source: String,
    /// True during initial sync/backfill — store it but don't pop a notification.
    pub silent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectorStatus {
    /// e.g. "steam_client", "steam_emu", "rules", "process".
    pub kind: String,
    pub label: String,
    pub enabled: bool,
    /// "ok" | "idle" | "error" | "disabled"
    pub state: String,
    pub detail: String,
    pub watched_paths: Vec<String>,
    pub last_event_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub game_id: String,
    pub game_name: String,
    pub started_at: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTestResult {
    pub achievement_id: String,
    pub matched: bool,
    pub detail: String,
}

// ---------------------------------------------------------------- notifications

/// Payload sent to the overlay window (and the main window) on every unlock.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockEvent {
    pub game_id: String,
    pub game_name: String,
    pub game_cover: Option<String>,
    pub set_id: String,
    pub set_name: String,
    pub platform: String,
    pub achievement: Achievement,
    /// "common" | "uncommon" | "rare" | "ultra_rare" | "unknown"
    pub rarity_tier: String,
    pub unlocked_count: i64,
    pub total_count: i64,
    /// True when this unlock completed the set (100%).
    pub is_completion: bool,
    pub is_test: bool,
}

/// Generic overlay message (game detected, sync finished, …).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayInfo {
    pub title: String,
    pub body: String,
    pub icon: Option<String>,
}

// ---------------------------------------------------------------- collections / activity

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub icon: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentUnlock {
    pub game_id: String,
    pub game_name: String,
    pub set_id: String,
    pub achievement: Achievement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: i64,
    pub ts: String,
    /// "info" | "warn" | "error"
    pub level: String,
    /// Subsystem: "detect", "sources", "sharing", "overlay", "library"…
    pub area: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub games: i64,
    pub achievements: i64,
    pub unlocked: i64,
    pub points: i64,
    pub completed_games: i64,
    pub rarest: Option<RecentUnlock>,
    /// Unlock counts per day for the last 365 days: (YYYY-MM-DD, count).
    pub per_day: Vec<(String, i64)>,
}

// ---------------------------------------------------------------- sharing

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MyProfile {
    pub name: String,
    /// Hex ed25519 public key — this is the profile's identity.
    pub public_key: String,
    /// Short human-comparable fingerprint (e.g. "3F2A-91BC-07DE").
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub public_key: String,
    pub fingerprint: String,
    pub name: String,
    /// Only approved friends' data is shown anywhere. Unapproved = pending request.
    pub approved: bool,
    pub last_seen: Option<String>,
    pub games: i64,
    pub unlocked: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendProgress {
    pub public_key: String,
    pub name: String,
    pub set_id: String,
    pub unlocked: Vec<(String, String)>, // (achievement_id, unlocked_at)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    /// "pack" | "profile" | "rules"
    pub kind: String,
    pub games_added: i64,
    pub sets_added: i64,
    pub achievements_added: i64,
    pub friend: Option<Friend>,
    pub messages: Vec<String>,
}
