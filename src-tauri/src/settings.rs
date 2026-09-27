//! User settings. Stored as one JSON document in the `settings` table (key "app").
//! Every struct uses `#[serde(default)]` so adding fields never breaks old saves.
//! Mirrored in `src/lib/types.ts`.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub general: General,
    pub ui: Ui,
    pub notification: NotificationTheme,
    pub detection: Detection,
    pub sources: Sources,
    pub sharing: Sharing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct General {
    pub autostart: bool,
    pub start_minimized: bool,
    /// Closing the main window hides it to the tray; detection keeps running.
    pub close_to_tray: bool,
    /// Pop notifications for unlocks found during an initial sync/backfill.
    pub backfill_notifications: bool,
    /// Automatically add discovered games that have local achievement data.
    pub auto_add_with_achievements: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            autostart: false,
            start_minimized: false,
            close_to_tray: true,
            backfill_notifications: false,
            auto_add_with_achievements: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ui {
    /// "dark" | "light" | "system"
    pub theme: String,
    pub accent: String,
    /// "comfortable" | "compact"
    pub density: String,
    /// "grid" | "list"
    pub library_view: String,
    /// "name" | "recent" | "progress" | "playtime" | "added"
    pub library_sort: String,
    pub library_sort_desc: bool,
    /// "all" | "in_progress" | "completed" | "not_started" | "favorites"
    pub library_filter: String,
    pub show_hidden_games: bool,
    /// Grid card width in px.
    pub card_size: u32,
    /// "default" | "locked_last" | "unlocked_first" | "rarity" | "points" | "name" | "unlock_date"
    pub achievement_sort: String,
    /// Reveal names/descriptions of hidden (secret) achievements before unlocking.
    pub reveal_hidden: bool,
    /// Dim (true) or fully hide (false) locked achievements? "dim" | "hide" | "show"
    pub locked_style: String,
    pub show_rarity: bool,
    pub show_points: bool,
    pub font_scale: f32,
    /// Extra CSS injected into the main window.
    pub custom_css: String,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "#e94560".into(),
            density: "comfortable".into(),
            library_view: "grid".into(),
            library_sort: "recent".into(),
            library_sort_desc: true,
            library_filter: "all".into(),
            show_hidden_games: false,
            card_size: 220,
            achievement_sort: "default".into(),
            reveal_hidden: false,
            locked_style: "dim".into(),
            show_rarity: true,
            show_points: true,
            font_scale: 1.0,
            custom_css: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TierStyle {
    pub accent: String,
    pub glow: bool,
    /// Optional per-tier sound file (absolute path); falls back to the main sound.
    pub sound: Option<String>,
    pub label: String,
}

impl Default for TierStyle {
    fn default() -> Self {
        Self { accent: "#ffd700".into(), glow: false, sound: None, label: String::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationTheme {
    pub enabled: bool,
    /// "xbox360" | "steam" | "ps3" | "ps5" | "minimal" | "retro" | "custom"
    pub preset: String,
    /// "top-left" | "top-center" | "top-right" | "bottom-left" | "bottom-center" | "bottom-right"
    pub position: String,
    pub offset_x: i32,
    pub offset_y: i32,
    /// Monitor name; None = primary.
    pub monitor: Option<String>,
    pub duration_ms: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// "slide" | "fade" | "pop" | "none"
    pub animation: String,
    pub background: String,
    pub text_color: String,
    pub accent: String,
    pub font_family: String,
    pub border_radius: u32,
    pub opacity: f32,
    pub show_icon: bool,
    pub show_game_name: bool,
    pub show_description: bool,
    pub show_points: bool,
    pub show_rarity: bool,
    pub show_progress: bool,
    pub sound_enabled: bool,
    pub volume: f32,
    /// Absolute path to a custom sound; None = the preset's built-in sound.
    pub sound_file: Option<String>,
    /// Global-percentage thresholds: below `rare` => rare, below `ultra_rare` => ultra rare, etc.
    pub tier_uncommon_below: f64,
    pub tier_rare_below: f64,
    pub tier_ultra_rare_below: f64,
    /// Keys: "common" | "uncommon" | "rare" | "ultra_rare" | "completion".
    pub tier_styles: BTreeMap<String, TierStyle>,
    pub completion_toast: bool,
    /// Short toast when a tracked game starts ("Tracking GRID").
    pub playing_toast: bool,
    pub queue_gap_ms: u32,
    /// Extra CSS applied inside the overlay (targets `.toast`, `.toast .title`, …).
    pub custom_css: String,
    /// Optional full HTML template for the toast body. Placeholders:
    /// {{name}} {{description}} {{game}} {{icon}} {{points}} {{rarity}} {{tier}} {{progress}} {{platform}}
    pub custom_template: Option<String>,
}

impl Default for NotificationTheme {
    fn default() -> Self {
        let mut tier_styles = BTreeMap::new();
        tier_styles.insert("common".into(), TierStyle { accent: "#c0c0c0".into(), glow: false, sound: None, label: "Common".into() });
        tier_styles.insert("uncommon".into(), TierStyle { accent: "#4caf50".into(), glow: false, sound: None, label: "Uncommon".into() });
        tier_styles.insert("rare".into(), TierStyle { accent: "#2196f3".into(), glow: true, sound: None, label: "Rare".into() });
        tier_styles.insert("ultra_rare".into(), TierStyle { accent: "#ffd700".into(), glow: true, sound: None, label: "Ultra rare".into() });
        tier_styles.insert("completion".into(), TierStyle { accent: "#e5e4e2".into(), glow: true, sound: None, label: "Completed".into() });
        Self {
            enabled: true,
            preset: "xbox360".into(),
            position: "bottom-center".into(),
            offset_x: 0,
            offset_y: 48,
            monitor: None,
            duration_ms: 5000,
            width: 420,
            height: 96,
            scale: 1.0,
            animation: "slide".into(),
            background: "#1e1e1e".into(),
            text_color: "#ffffff".into(),
            accent: "#7fba00".into(),
            font_family: "system-ui, sans-serif".into(),
            border_radius: 48,
            opacity: 0.95,
            show_icon: true,
            show_game_name: true,
            show_description: true,
            show_points: true,
            show_rarity: true,
            show_progress: false,
            sound_enabled: true,
            volume: 0.6,
            sound_file: None,
            tier_uncommon_below: 50.0,
            tier_rare_below: 10.0,
            tier_ultra_rare_below: 2.0,
            tier_styles,
            completion_toast: true,
            playing_toast: true,
            queue_gap_ms: 600,
            custom_css: String::new(),
            custom_template: None,
        }
    }
}

impl NotificationTheme {
    pub fn tier_for(&self, rarity_pct: Option<f64>) -> &'static str {
        match rarity_pct {
            None => "unknown",
            Some(p) if p < self.tier_ultra_rare_below => "ultra_rare",
            Some(p) if p < self.tier_rare_below => "rare",
            Some(p) if p < self.tier_uncommon_below => "uncommon",
            Some(_) => "common",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Detection {
    /// Mirror unlocks from the Steam client's local stats cache.
    pub steam_client: bool,
    /// Watch Steam-API emulator achievement files (Goldberg / gbe_fork and similar) in all prefixes.
    pub steam_emu: bool,
    /// Watch EA/Origin offline emulator achievement records (LSX emu XML) in all prefixes.
    pub ea_emu: bool,
    /// Read achievements from Xenia Canary profiles (Xbox 360).
    pub xenia: bool,
    /// Evaluate per-game rule files.
    pub rules: bool,
    /// Watch running processes to know what's being played (playtime, rule triggers).
    pub process_watch: bool,
    pub process_poll_secs: u32,
    /// Runners to scan for installed games. Keys: "steam" | "lutris" | "heroic" | "wine" (+ future ones).
    pub runners: BTreeMap<String, bool>,
    /// Extra Wine prefixes to scan (directories containing drive_c).
    pub extra_prefixes: Vec<String>,
    /// Extra directories that contain emulator achievement files.
    pub extra_emu_dirs: Vec<String>,
    /// Extra Steam library roots.
    pub extra_steam_roots: Vec<String>,
    pub rescan_minutes: u32,
}

impl Default for Detection {
    fn default() -> Self {
        let runners = ["steam", "lutris", "heroic", "wine"]
            .into_iter()
            .map(|r| (r.to_string(), true))
            .collect();
        Self {
            steam_client: true,
            steam_emu: true,
            ea_emu: true,
            xenia: true,
            rules: true,
            process_watch: true,
            process_poll_secs: 5,
            runners,
            extra_prefixes: vec![],
            extra_emu_dirs: vec![],
            extra_steam_roots: vec![],
            rescan_minutes: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sources {
    pub steam: bool,
    pub exophase: bool,
    pub retroachievements: bool,
    pub ra_username: String,
    pub ra_api_key: String,
    /// Optional Steam Web API key: enables exact schema fetches (GetSchemaForGame) instead of page scraping.
    pub steam_api_key: String,
    /// Steam community language code, e.g. "english".
    pub language: String,
    /// Fetch a game's Steam list automatically when a Steam appid becomes known.
    pub auto_fetch: bool,
    /// Download icons/covers so everything works offline.
    pub cache_images: bool,
    /// Minimum delay between requests to the same host.
    pub request_delay_ms: u32,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            steam: true,
            exophase: true,
            retroachievements: false,
            ra_username: String::new(),
            ra_api_key: String::new(),
            steam_api_key: String::new(),
            language: "english".into(),
            auto_fetch: true,
            cache_images: true,
            request_delay_ms: 1200,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sharing {
    pub profile_name: String,
    /// A folder synced with friends (e.g. via Syncthing). Our profile is exported here and
    /// friends' profile files are read from here.
    pub shared_folder: Option<String>,
    /// Re-export our profile to the shared folder after each unlock.
    pub auto_export: bool,
    /// Show approved friends' progress on game pages.
    pub show_friends: bool,
}

impl Default for Sharing {
    fn default() -> Self {
        Self { profile_name: String::new(), shared_folder: None, auto_export: true, show_friends: true }
    }
}
