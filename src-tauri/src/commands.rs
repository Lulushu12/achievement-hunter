//! Tauri commands — the full API surface used by the frontend (`src/lib/api.ts`).
use crate::db;
use crate::library::{self, events};
use crate::models::*;
use crate::settings::Settings;
use tauri::{AppHandle, Emitter};

type R<T> = Result<T, String>;

fn e(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn with_db<T>(app: &AppHandle, f: impl FnOnce(&rusqlite::Connection) -> anyhow::Result<T>) -> R<T> {
    library::db(app).with(f).map_err(e)
}

// ------------------------------------------------------------------ library

#[tauri::command]
pub fn list_games(app: AppHandle) -> R<Vec<GameSummary>> {
    with_db(&app, db::list_games)
}

#[tauri::command]
pub fn get_game(app: AppHandle, id: String) -> R<GameDetail> {
    let detail = with_db(&app, |c| {
        let game = db::get_game(c, &id)?.ok_or_else(|| anyhow::anyhow!("game not found"))?;
        let mut sets = vec![];
        for s in db::sets_for_game(c, &id)? {
            let achievements = db::achievements_for_set(c, &s.id)?;
            sets.push(SetDetail { set: s, achievements });
        }
        let collections = db::game_collections(c, &id)?;
        Ok(GameDetail { game, sets, collections, friends: vec![] })
    })?;
    let friends = if library::settings(&app).sharing.show_friends {
        crate::sharing::friend_progress(&app, &id).unwrap_or_default()
    } else {
        vec![]
    };
    Ok(GameDetail { friends, ..detail })
}

#[tauri::command]
pub fn create_game(app: AppHandle, name: String) -> R<String> {
    let id = with_db(&app, |c| {
        let id = db::unique_game_id(c, &name)?;
        db::insert_game(c, &Game { id: id.clone(), name: name.clone(), ..Default::default() })?;
        Ok(id)
    })?;
    library::library_changed(&app);
    crate::detect::reload(&app);
    let (app2, id2) = (app.clone(), id.clone());
    tauri::async_runtime::spawn(async move { library::enrich_game(&app2, &id2, false).await });
    Ok(id)
}

#[tauri::command]
pub async fn suggest_lists(app: AppHandle, game_id: String) -> R<Vec<crate::sources::Suggestion>> {
    let game = with_db(&app, |c| db::get_game(c, &game_id))?.ok_or("game not found")?;
    crate::sources::suggest_lists(&app, &game).await.map_err(e)
}

#[tauri::command]
pub async fn refresh_cover(app: AppHandle, game_id: String) -> R<bool> {
    let found = crate::sources::ensure_cover(&app, &game_id).await.map_err(e)?;
    library::library_changed(&app);
    Ok(found)
}

#[tauri::command]
pub fn update_game(app: AppHandle, id: String, patch: GamePatch) -> R<()> {
    with_db(&app, |c| db::update_game(c, &id, &patch))?;
    library::library_changed(&app);
    crate::detect::reload(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_game(app: AppHandle, id: String) -> R<()> {
    with_db(&app, |c| db::delete_game(c, &id))?;
    library::library_changed(&app);
    crate::detect::reload(&app);
    Ok(())
}

#[tauri::command]
pub async fn set_game_cover(app: AppHandle, id: String, path_or_url: String) -> R<()> {
    let local = crate::sources::cache_image(&app, &path_or_url).await.map_err(e)?;
    with_db(&app, |c| db::update_game(c, &id, &GamePatch { cover: Some(local), ..Default::default() }))?;
    library::library_changed(&app);
    Ok(())
}

// ------------------------------------------------------------------ achievements & sets

#[tauri::command]
pub fn set_unlocked(app: AppHandle, set_id: String, achievement_id: String, unlocked: bool) -> R<()> {
    library::set_unlocked(&app, &set_id, &achievement_id, unlocked).map_err(e)
}

#[tauri::command]
pub fn create_set(app: AppHandle, game_id: String, name: String, platform: String) -> R<String> {
    library::create_user_set(&app, &game_id, &name, &platform).map_err(e)
}

#[tauri::command]
pub fn delete_set(app: AppHandle, set_id: String) -> R<()> {
    with_db(&app, |c| db::delete_set(c, &set_id))?;
    library::library_changed(&app);
    crate::detect::reload(&app);
    Ok(())
}

#[tauri::command]
pub fn set_primary_set(app: AppHandle, set_id: String) -> R<()> {
    with_db(&app, |c| db::set_primary(c, &set_id))?;
    library::library_changed(&app);
    crate::detect::reload(&app);
    Ok(())
}

#[tauri::command]
pub fn save_achievement(app: AppHandle, set_id: String, input: AchievementInput) -> R<String> {
    let id = with_db(&app, |c| db::upsert_custom_achievement(c, &set_id, &input))?;
    library::library_changed(&app);
    Ok(id)
}

#[tauri::command]
pub fn delete_achievement(app: AppHandle, set_id: String, achievement_id: String) -> R<()> {
    with_db(&app, |c| db::delete_achievement(c, &set_id, &achievement_id))?;
    library::library_changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn refresh_set(app: AppHandle, set_id: String) -> R<()> {
    library::refresh_set(&app, &set_id).await.map_err(e)
}

// ------------------------------------------------------------------ sources

#[tauri::command]
pub async fn search_lists(app: AppHandle, query: String, platform: Option<String>) -> R<Vec<SearchResult>> {
    crate::sources::search(&app, &query, platform.as_deref()).await.map_err(e)
}

#[tauri::command]
pub async fn preview_list(app: AppHandle, source: String, source_ref: String) -> R<FetchedSet> {
    if source == "steam_local" {
        let appid: u32 = source_ref.parse().map_err(e)?;
        return crate::detect::steam_client::read_schema(&app, appid)
            .ok_or_else(|| "No local Steam data for that app".to_string());
    }
    crate::sources::fetch(&app, &source, &source_ref).await.map_err(e)
}

/// Fetch a list and attach it to `game_id` (or create a new game). Returns the game id.
#[tauri::command]
pub async fn attach_list(app: AppHandle, game_id: Option<String>, source: String, source_ref: String) -> R<String> {
    let fetched = preview_list(app.clone(), source, source_ref).await?;
    let app2 = app.clone();
    let gid = tauri::async_runtime::spawn_blocking(move || library::attach_fetched(&app2, game_id.as_deref(), &fetched))
        .await
        .map_err(e)?
        .map_err(e)?;
    crate::detect::resync(&app);
    Ok(gid)
}

// ------------------------------------------------------------------ discovery & detection

#[tauri::command]
pub fn list_discovered(app: AppHandle) -> R<Vec<DiscoveredGame>> {
    with_db(&app, db::list_discovered)
}

#[tauri::command]
pub async fn scan_now(app: AppHandle) -> R<Vec<DiscoveredGame>> {
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::detect::rescan(&app2))
        .await
        .map_err(e)?
        .map_err(e)?;
    with_db(&app, db::list_discovered)
}

#[tauri::command]
pub async fn accept_discovered(app: AppHandle, key: String) -> R<String> {
    library::accept_discovered(&app, &key).await.map_err(e)
}

#[tauri::command]
pub fn dismiss_discovered(app: AppHandle, key: String, dismissed: bool) -> R<()> {
    with_db(&app, |c| db::dismiss_discovered(c, &key, dismissed))?;
    let _ = app.emit(events::DISCOVERY_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn detector_status(app: AppHandle) -> R<Vec<DetectorStatus>> {
    Ok(crate::detect::status(&app))
}

#[tauri::command]
pub fn now_playing(app: AppHandle) -> R<Vec<NowPlaying>> {
    Ok(crate::detect::now_playing(&app))
}

#[tauri::command]
pub fn get_rules(app: AppHandle, game_id: String) -> R<Option<String>> {
    crate::detect::rules::load_text(&app, &game_id).map_err(e)
}

#[tauri::command]
pub fn save_rules(app: AppHandle, game_id: String, text: String) -> R<()> {
    crate::detect::rules::save_text(&app, &game_id, &text).map_err(e)?;
    crate::detect::reload(&app);
    Ok(())
}

#[tauri::command]
pub fn rules_template(app: AppHandle, game_id: String) -> R<String> {
    crate::detect::rules::template(&app, &game_id).map_err(e)
}

#[tauri::command]
pub fn test_rules(app: AppHandle, game_id: String) -> R<Vec<RuleTestResult>> {
    crate::detect::rules::test(&app, &game_id).map_err(e)
}

// ------------------------------------------------------------------ notifications

#[tauri::command]
pub fn test_notification(app: AppHandle, kind: String) -> R<()> {
    crate::overlay::test(&app, &kind).map_err(e)
}

// ------------------------------------------------------------------ settings

#[tauri::command]
pub fn get_settings(app: AppHandle) -> R<Settings> {
    Ok(library::settings(&app))
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> R<()> {
    with_db(&app, |c| db::save_settings(c, &settings))?;
    {
        let st = library::state(&app);
        let mut guard = st.settings.write().map_err(e)?;
        *guard = settings.clone();
    }
    let _ = app.emit(events::SETTINGS_CHANGED, &settings);
    crate::apply_general_settings(&app, &settings);
    crate::overlay::apply_settings(&app, &settings.notification);
    crate::detect::reload(&app);
    crate::sharing::reload(&app);
    Ok(())
}

#[tauri::command]
pub fn reset_settings_section(app: AppHandle, section: String) -> R<Settings> {
    let mut s = library::settings(&app);
    let d = Settings::default();
    match section.as_str() {
        "general" => s.general = d.general,
        "ui" => s.ui = d.ui,
        "notification" => s.notification = d.notification,
        "detection" => s.detection = d.detection,
        "sources" => s.sources = d.sources,
        "sharing" => s.sharing = d.sharing,
        _ => return Err(format!("unknown section {section}")),
    }
    save_settings(app, s.clone())?;
    Ok(s)
}

/// Copy a user-picked image (icon) into the image cache so it survives the original being moved.
#[tauri::command]
pub async fn import_image(app: AppHandle, path: String) -> R<String> {
    crate::sources::cache_image(&app, &path).await.map_err(e)
}

/// Open an http(s) URL in the browser, or an existing local file/folder in its default app.
#[tauri::command]
pub fn open_external(target: String) -> R<()> {
    let is_url = target.starts_with("https://") || target.starts_with("http://");
    if !is_url && !std::path::Path::new(&target).exists() {
        return Err(format!("not a URL or existing path: {target}"));
    }
    std::process::Command::new("xdg-open").arg(&target).spawn().map_err(e)?;
    Ok(())
}

/// Copy a user-picked sound into our data dir so the overlay can always reach it.
#[tauri::command]
pub fn import_sound(app: AppHandle, path: String) -> R<String> {
    let src = std::path::PathBuf::from(&path);
    let name = src.file_name().ok_or("invalid path")?.to_owned();
    let dest = library::state(&app).paths.sounds.join(name);
    std::fs::copy(&src, &dest).map_err(e)?;
    Ok(dest.to_string_lossy().into_owned())
}

// ------------------------------------------------------------------ collections

#[tauri::command]
pub fn list_collections(app: AppHandle) -> R<Vec<Collection>> {
    with_db(&app, db::list_collections)
}

#[tauri::command]
pub fn save_collection(app: AppHandle, collection: Collection) -> R<i64> {
    let id = with_db(&app, |c| db::save_collection(c, &collection))?;
    library::library_changed(&app);
    Ok(id)
}

#[tauri::command]
pub fn delete_collection(app: AppHandle, id: i64) -> R<()> {
    with_db(&app, |c| db::delete_collection(c, id))?;
    library::library_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn set_game_collection(app: AppHandle, game_id: String, collection_id: i64, member: bool) -> R<()> {
    with_db(&app, |c| db::set_game_collection(c, &game_id, collection_id, member))?;
    library::library_changed(&app);
    Ok(())
}

// ------------------------------------------------------------------ activity & stats

#[tauri::command]
pub fn recent_unlocks(app: AppHandle, limit: i64) -> R<Vec<RecentUnlock>> {
    with_db(&app, |c| db::recent_unlocks(c, limit))
}

#[tauri::command]
pub fn activity_log(app: AppHandle, limit: i64) -> R<Vec<ActivityEntry>> {
    with_db(&app, |c| db::list_activity(c, limit))
}

#[tauri::command]
pub fn get_stats(app: AppHandle) -> R<Stats> {
    with_db(&app, db::stats)
}

#[tauri::command]
pub fn data_paths(app: AppHandle) -> R<std::collections::BTreeMap<String, String>> {
    let p = &library::state(&app).paths;
    let mut m = std::collections::BTreeMap::new();
    for (k, v) in [
        ("root", &p.root),
        ("packs", &p.packs),
        ("rules", &p.rules),
        ("images", &p.images),
        ("sounds", &p.sounds),
        ("profile", &p.profile),
    ] {
        m.insert(k.to_string(), v.to_string_lossy().into_owned());
    }
    Ok(m)
}

// ------------------------------------------------------------------ sharing

#[tauri::command]
pub fn my_profile(app: AppHandle) -> R<MyProfile> {
    crate::sharing::my_profile(&app).map_err(e)
}

#[tauri::command]
pub fn export_profile(app: AppHandle, path: Option<String>) -> R<String> {
    crate::sharing::export_profile(&app, path.as_deref()).map_err(e)
}

#[tauri::command]
pub fn export_pack(app: AppHandle, game_id: String, path: String, include_rules: bool) -> R<()> {
    crate::sharing::packs::export_pack(&app, &game_id, &path, include_rules).map_err(e)
}

#[tauri::command]
pub fn import_file(app: AppHandle, path: String) -> R<ImportResult> {
    let r = crate::sharing::import_file(&app, &path).map_err(e)?;
    library::library_changed(&app);
    Ok(r)
}

#[tauri::command]
pub fn list_friends(app: AppHandle) -> R<Vec<Friend>> {
    crate::sharing::list_friends(&app).map_err(e)
}

#[tauri::command]
pub fn approve_friend(app: AppHandle, public_key: String, approved: bool) -> R<()> {
    crate::sharing::approve_friend(&app, &public_key, approved).map_err(e)
}

#[tauri::command]
pub fn remove_friend(app: AppHandle, public_key: String) -> R<()> {
    crate::sharing::remove_friend(&app, &public_key).map_err(e)
}
