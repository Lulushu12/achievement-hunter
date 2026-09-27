//! Core orchestration: the one place where unlocks are recorded and fanned out
//! (UI event, overlay toast, profile auto-export), lists are attached to games,
//! and discovered games are accepted into the library.
use crate::db::{self, now_iso, set_id, unix_to_iso, Db, Paths};
use crate::models::*;
use crate::settings::Settings;
use anyhow::{anyhow, Result};
use std::sync::{Arc, RwLock};
use tauri::{AppHandle, Emitter, Manager};

/// Event names emitted to the frontend. Mirrored in `src/lib/api.ts`.
pub mod events {
    pub const LIBRARY_CHANGED: &str = "library-changed";
    pub const UNLOCK: &str = "unlock";
    pub const ACTIVITY: &str = "activity";
    pub const NOW_PLAYING: &str = "now-playing";
    pub const SETTINGS_CHANGED: &str = "settings-changed";
    pub const DISCOVERY_CHANGED: &str = "discovery-changed";
    pub const DETECTOR_STATUS: &str = "detector-status";
    pub const FRIENDS_CHANGED: &str = "friends-changed";
}

pub struct AppState {
    pub db: Arc<Db>,
    pub paths: Paths,
    pub settings: RwLock<Settings>,
}

pub fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

pub fn settings(app: &AppHandle) -> Settings {
    state(app).settings.read().map(|s| s.clone()).unwrap_or_default()
}

pub fn db(app: &AppHandle) -> Arc<Db> {
    state(app).db.clone()
}

/// Record something in the activity log (visible in the UI) and push it live.
pub fn log(app: &AppHandle, level: &str, area: &str, message: impl AsRef<str>) {
    let msg = message.as_ref();
    eprintln!("[{level}] {area}: {msg}");
    let _ = db(app).with(|c| db::log_activity(c, level, area, msg));
    let _ = app.emit(
        events::ACTIVITY,
        ActivityEntry { id: 0, ts: now_iso(), level: level.into(), area: area.into(), message: msg.into() },
    );
}

pub fn library_changed(app: &AppHandle) {
    let _ = app.emit(events::LIBRARY_CHANGED, ());
}

// ------------------------------------------------------------------ unlocks

/// Entry point for every detector. Safe to call from any thread (not from inside an async task
/// that holds the db lock). Returns the event if this was a new unlock.
pub fn report_unlock(app: &AppHandle, report: UnlockReport) -> Result<Option<UnlockEvent>> {
    let store = db(app);
    let resolved: Option<(String, String)> = store.with(|c| resolve_target(c, &report.target))?;

    let Some((sid, aid)) = resolved else {
        // Unknown Steam game/achievement: fetch its list in the background, then retry once.
        if let UnlockTarget::Steam { appid, .. } = &report.target {
            let appid = *appid;
            let app2 = app.clone();
            let retry = report.clone();
            tauri::async_runtime::spawn(async move {
                if ensure_steam_set(&app2, appid, None).await.is_ok() {
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let resolved = db(&app2).with(|c| resolve_target(c, &retry.target)).ok().flatten();
                        if resolved.is_some() {
                            let _ = report_unlock(&app2, retry);
                        } else {
                            log(&app2, "warn", "detect", format!("Unlock for unknown achievement {:?}", retry.target));
                        }
                    })
                    .await;
                }
            });
        }
        return Ok(None);
    };

    let at = report.unlocked_at.map(unix_to_iso).unwrap_or_else(now_iso);
    let is_new = store.with(|c| db::insert_unlock(c, &sid, &aid, &at, &report.source))?;
    if !is_new {
        return Ok(None);
    }

    let ev = build_unlock_event(app, &sid, &aid, false)?;
    log(app, "info", "unlock", format!("{} — {} ({})", ev.game_name, ev.achievement.name, report.source));
    let _ = app.emit(events::UNLOCK, &ev);
    library_changed(app);

    let s = settings(app);
    if !report.silent || s.general.backfill_notifications {
        crate::overlay::notify_unlock(app, ev.clone());
    }
    crate::sharing::on_unlock(app);
    Ok(Some(ev))
}

fn resolve_target(c: &rusqlite::Connection, t: &UnlockTarget) -> Result<Option<(String, String)>> {
    match t {
        UnlockTarget::Direct { set_id, achievement_id } => {
            Ok(db::get_achievement(c, set_id, achievement_id)?.map(|a| (a.set_id, a.id)))
        }
        UnlockTarget::Steam { appid, api_name } => {
            for s in db::sets_by_ref(c, &appid.to_string())? {
                if !s.source.starts_with("steam") {
                    continue;
                }
                if let Some(a) = db::get_achievement(c, &s.id, api_name)? {
                    return Ok(Some((a.set_id, a.id)));
                }
                // Steam API names are case-insensitive in practice across emulators.
                if let Some(a) = db::achievements_for_set(c, &s.id)?
                    .into_iter()
                    .find(|a| a.id.eq_ignore_ascii_case(api_name))
                {
                    return Ok(Some((a.set_id, a.id)));
                }
            }
            Ok(None)
        }
    }
}

pub fn build_unlock_event(app: &AppHandle, sid: &str, aid: &str, is_test: bool) -> Result<UnlockEvent> {
    let theme = settings(app).notification;
    db(app).with(|c| {
        let set = db::get_set(c, sid)?.ok_or_else(|| anyhow!("set not found"))?;
        let game = db::get_game(c, &set.game_id)?.ok_or_else(|| anyhow!("game not found"))?;
        let ach = db::get_achievement(c, sid, aid)?.ok_or_else(|| anyhow!("achievement not found"))?;
        let (unlocked, total) = db::set_progress(c, sid)?;
        Ok(UnlockEvent {
            game_id: game.id,
            game_name: game.name,
            game_cover: game.cover,
            set_id: set.id,
            set_name: set.name,
            platform: set.platform,
            rarity_tier: theme.tier_for(ach.rarity_pct).into(),
            achievement: ach,
            unlocked_count: unlocked,
            total_count: total,
            is_completion: total > 0 && unlocked == total,
            is_test,
        })
    })
}

/// Manual toggle from the UI. Locking removes the unlock row; unlocking goes through the
/// normal path so it notifies like any other unlock.
pub fn set_unlocked(app: &AppHandle, sid: &str, aid: &str, unlocked: bool) -> Result<()> {
    if unlocked {
        report_unlock(
            app,
            UnlockReport {
                target: UnlockTarget::Direct { set_id: sid.into(), achievement_id: aid.into() },
                unlocked_at: None,
                source: "manual".into(),
                silent: false,
            },
        )?;
    } else {
        db(app).with(|c| db::remove_unlock(c, sid, aid))?;
        library_changed(app);
    }
    Ok(())
}

// ------------------------------------------------------------------ lists

/// Store a fetched list on a game (creating the game when `game_id` is None) and return the game id.
/// Existing unlocks are preserved; images are cached in the background.
pub fn attach_fetched(app: &AppHandle, game_id: Option<&str>, f: &FetchedSet) -> Result<String> {
    let db = db(app);
    let steam_appid = if f.source.starts_with("steam") { f.source_ref.parse::<u32>().ok() } else { None };
    let (gid, sid) = db.with_tx(|c| {
        let gid = match game_id {
            Some(g) => g.to_string(),
            None => {
                let existing = match steam_appid {
                    Some(a) => db::find_game_by_appid(c, a)?,
                    None => None,
                };
                match existing {
                    Some(g) => g.id,
                    None => {
                        let id = db::unique_game_id(c, &f.game_name)?;
                        db::insert_game(
                            c,
                            &Game { id: id.clone(), name: f.game_name.clone(), steam_appid, ..Default::default() },
                        )?;
                        id
                    }
                }
            }
        };
        if let Some(a) = steam_appid {
            c.execute("UPDATE games SET steam_appid = ?2 WHERE id = ?1 AND steam_appid IS NULL", rusqlite::params![gid, a])?;
        }
        if !f.game_name.is_empty() && !f.game_name.starts_with("Steam app ") {
            c.execute(
                "UPDATE games SET name = ?2 WHERE id = ?1 AND name LIKE 'Steam app %'",
                rusqlite::params![gid, f.game_name],
            )?;
        }
        // Both Steam sources describe the same list, so they share one set key.
        let set_key = if f.source.starts_with("steam") { "steam".to_string() } else { f.platform.clone() };
        let sid = set_id(&gid, &set_key);
        db::upsert_set(
            c,
            &AchievementSet {
                id: sid.clone(),
                game_id: gid.clone(),
                set_key,
                name: f.name.clone(),
                platform: f.platform.clone(),
                source: f.source.clone(),
                source_ref: Some(f.source_ref.clone()),
                fetched_at: Some(now_iso()),
                is_primary: false,
            },
        )?;
        db::replace_fetched_achievements(c, &sid, &f.achievements)?;
        Ok((gid, sid))
    })?;

    log(app, "info", "sources", format!("Loaded {} achievements for {} from {}", f.achievements.len(), f.game_name, f.source));
    library_changed(app);

    if settings(app).sources.cache_images {
        let app2 = app.clone();
        let cover = f.cover_url.clone();
        let gid2 = gid.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = crate::sources::cache_set_images(&app2, &sid, &gid2, cover.as_deref()).await {
                log(&app2, "warn", "sources", format!("Image caching failed: {e}"));
            }
            library_changed(&app2);
        });
    }
    Ok(gid)
}

/// Make sure a Steam list exists for `appid`. Tries the local Steam cache first (offline),
/// then the Steam community page. Attaches to `game_id` or the game with that appid, or creates one.
pub async fn ensure_steam_set(app: &AppHandle, appid: u32, game_id: Option<String>) -> Result<String> {
    let existing = db(app).with(|c| {
        Ok(db::sets_by_ref(c, &appid.to_string())?.into_iter().find(|s| s.source.starts_with("steam")))
    })?;
    if let Some(s) = existing {
        return Ok(s.game_id);
    }
    let s = settings(app);
    let fetched = match crate::detect::steam_client::read_schema(app, appid) {
        Some(f) if !f.achievements.is_empty() => f,
        _ => {
            if !s.sources.steam {
                return Err(anyhow!("no local Steam schema for {appid} and Steam fetching is disabled"));
            }
            crate::sources::fetch(app, "steam_community", &appid.to_string()).await?
        }
    };
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || attach_fetched(&app2, game_id.as_deref(), &fetched)).await?
}

pub async fn refresh_set(app: &AppHandle, sid: &str) -> Result<()> {
    let set = db(app).with(|c| db::get_set(c, sid))?.ok_or_else(|| anyhow!("set not found"))?;
    let source_ref = set.source_ref.clone().ok_or_else(|| anyhow!("this list has no source to refresh from"))?;
    let fetched = match set.source.as_str() {
        "steam_local" => crate::detect::steam_client::read_schema(app, source_ref.parse()?)
            .ok_or_else(|| anyhow!("Steam cache has no schema for {source_ref}"))?,
        "user" | "pack" => return Err(anyhow!("this list was created locally and has no online source")),
        src => crate::sources::fetch(app, src, &source_ref).await?,
    };
    let app2 = app.clone();
    let gid = set.game_id.clone();
    tauri::async_runtime::spawn_blocking(move || attach_fetched(&app2, Some(&gid), &fetched)).await??;
    Ok(())
}

fn norm_name(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Store a complete list read from a local emulator/profile file (authoritative and offline).
/// Reuses the game already tied to (source, source_ref), else a game with the same name, else
/// creates one. Rewrites the list only when its content changed. Returns the set id.
pub fn upsert_local_set(
    app: &AppHandle,
    game_name: &str,
    runner: &str,
    platform: &str,
    source: &str,
    source_ref: &str,
    set_name: &str,
    achievements: &[FetchedAchievement],
) -> Result<String> {
    let fingerprint = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for a in achievements {
            (&a.id, &a.name, &a.description, &a.icon_url, a.points, a.hidden).hash(&mut h);
        }
        format!("{:x}", h.finish())
    };
    let kv_key = format!("localset:{source}:{source_ref}");
    let (sid, created, changed) = db(app).with_tx(|c| {
        let existing = c
            .query_row(
                "SELECT id, game_id FROM achievement_sets WHERE source = ?1 AND source_ref = ?2",
                rusqlite::params![source, source_ref],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .ok();
        let (gid, created) = match existing {
            Some((_, g)) => (g, false),
            None => {
                let want = norm_name(game_name);
                let by_name = db::all_games(c)?.into_iter().find(|g| norm_name(&g.name) == want);
                match by_name {
                    Some(g) => (g.id, false),
                    None => {
                        let id = db::unique_game_id(c, game_name)?;
                        db::insert_game(
                            c,
                            &Game { id: id.clone(), name: game_name.into(), runner: Some(runner.into()), ..Default::default() },
                        )?;
                        (id, true)
                    }
                }
            }
        };
        let set_key = source.to_string();
        let sid = set_id(&gid, &set_key);
        let changed = db::kv_get(c, &kv_key)?.as_deref() != Some(fingerprint.as_str())
            || db::get_set(c, &sid)?.is_none();
        if changed {
            db::upsert_set(
                c,
                &AchievementSet {
                    id: sid.clone(),
                    game_id: gid.clone(),
                    set_key,
                    name: set_name.into(),
                    platform: platform.into(),
                    source: source.into(),
                    source_ref: Some(source_ref.into()),
                    fetched_at: Some(now_iso()),
                    is_primary: false,
                },
            )?;
            db::replace_fetched_achievements(c, &sid, achievements)?;
            db::kv_set(c, &kv_key, &fingerprint)?;
        }
        Ok((sid, created, changed))
    })?;
    if created {
        log(app, "info", "library", format!("Added {game_name} ({runner}) with {} achievements", achievements.len()));
        let app2 = app.clone();
        let gid = sid.split(':').next().unwrap_or_default().to_string();
        tauri::async_runtime::spawn(async move { enrich_game(&app2, &gid, false).await });
    }
    if changed {
        library_changed(app);
    }
    Ok(sid)
}

pub fn create_user_set(app: &AppHandle, game_id: &str, name: &str, platform: &str) -> Result<String> {
    let key = format!("custom_{}", db::slug(name));
    let sid = set_id(game_id, &key);
    db(app).with(|c| {
        db::upsert_set(
            c,
            &AchievementSet {
                id: sid.clone(),
                game_id: game_id.into(),
                set_key: key,
                name: name.into(),
                platform: platform.into(),
                source: "user".into(),
                source_ref: None,
                fetched_at: None,
                is_primary: false,
            },
        )
    })?;
    library_changed(app);
    Ok(sid)
}

// ------------------------------------------------------------------ discovery

/// Called by the runner scanners after each scan with everything they found.
pub fn on_discovered(app: &AppHandle, found: Vec<DiscoveredGame>) -> Result<()> {
    let db = db(app);
    let auto_add = settings(app).general.auto_add_with_achievements;
    let mut to_add = vec![];
    db.with_tx(|c| {
        for d in &found {
            db::upsert_discovered(c, d)?;
            // Link to an existing game with the same appid so paths stay fresh.
            let existing = match d.steam_appid {
                Some(a) => db::find_game_by_appid(c, a)?,
                None => None,
            };
            let linked = db::get_discovered(c, &d.key)?.and_then(|x| x.game_id);
            let target = linked.or(existing.map(|g| g.id));
            if let Some(gid) = target {
                db::link_discovered(c, &d.key, Some(&gid))?;
                c.execute(
                    "UPDATE games SET install_path = COALESCE(install_path, ?2), prefix_path = COALESCE(prefix_path, ?3),
                            runner = COALESCE(runner, ?4) WHERE id = ?1",
                    rusqlite::params![gid, d.install_path, d.prefix_path, d.runner],
                )?;
            } else if auto_add && d.has_local_achievements {
                to_add.push(d.key.clone());
            }
        }
        Ok(())
    })?;
    for key in to_add {
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = accept_discovered(&app2, &key).await {
                log(&app2, "warn", "library", format!("Auto-add of {key} failed: {e}"));
            }
        });
    }
    let _ = app.emit(events::DISCOVERY_CHANGED, ());
    Ok(())
}

/// Add a discovered game to the library. Steam games get their list loaded automatically.
pub async fn accept_discovered(app: &AppHandle, key: &str) -> Result<String> {
    let d = db(app)
        .with(|c| db::get_discovered(c, key))?
        .ok_or_else(|| anyhow!("unknown discovered game {key}"))?;
    if let Some(gid) = &d.game_id {
        return Ok(gid.clone());
    }
    let gid = db(app).with_tx(|c| {
        let id = db::unique_game_id(c, &d.name)?;
        db::insert_game(
            c,
            &Game {
                id: id.clone(),
                name: d.name.clone(),
                steam_appid: d.steam_appid,
                exe_names: d.exe_names.clone(),
                runner: Some(d.runner.clone()),
                install_path: d.install_path.clone(),
                prefix_path: d.prefix_path.clone(),
                ..Default::default()
            },
        )?;
        db::link_discovered(c, key, Some(&id))?;
        Ok(id)
    })?;
    log(app, "info", "library", format!("Added {} ({})", d.name, d.runner));
    library_changed(app);
    let _ = app.emit(events::DISCOVERY_CHANGED, ());

    if let Some(appid) = d.steam_appid {
        if settings(app).sources.auto_fetch {
            if let Err(e) = ensure_steam_set(app, appid, Some(gid.clone())).await {
                log(app, "warn", "sources", format!("Couldn't load a Steam list for {}: {e}", d.name));
            }
        }
    }
    enrich_game(app, &gid, true).await;
    // Pick up any unlocks already on disk (Steam cache, emulator files).
    crate::detect::resync(app);
    Ok(gid)
}

/// Fill in what a game is missing: a cover and, when it has no list yet, an achievement list —
/// attached automatically only for an unambiguous match (the rest shows up as suggestions).
pub async fn enrich_game(app: &AppHandle, game_id: &str, auto_attach: bool) {
    if let Err(e) = crate::sources::ensure_cover(app, game_id).await {
        log(app, "warn", "sources", format!("Couldn't fetch a cover for {game_id}: {e}"));
    }
    library_changed(app);
    if !auto_attach || !settings(app).sources.auto_fetch {
        return;
    }
    let Ok((Some(game), has_sets)) = db(app).with(|c| {
        Ok((db::get_game(c, game_id)?, !db::sets_for_game(c, game_id)?.is_empty()))
    }) else {
        return;
    };
    if has_sets {
        return;
    }
    let suggestions = match crate::sources::suggest_lists(app, &game).await {
        Ok(s) => s,
        Err(e) => {
            log(app, "warn", "sources", format!("Couldn't search lists for {}: {e}", game.name));
            return;
        }
    };
    let Some(best) = suggestions.first().filter(|s| s.confidence >= 0.999) else {
        if !suggestions.is_empty() {
            log(app, "info", "sources", format!("{}: {} possible lists — pick one on the game page", game.name, suggestions.len()));
        }
        return;
    };
    let r = &best.result;
    match crate::sources::fetch(app, &r.source, &r.source_ref).await {
        Ok(f) => {
            let app2 = app.clone();
            let gid = game_id.to_string();
            let _ = tauri::async_runtime::spawn_blocking(move || attach_fetched(&app2, Some(&gid), &f)).await;
        }
        Err(e) => log(app, "warn", "sources", format!("Couldn't load {} for {}: {e}", r.title, game.name)),
    }
}

/// One-time pass over the library for games added before enrichment existed.
pub fn enrich_library_once(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let ids: Vec<String> = db(&app)
            .with(|c| {
                let mut stmt = c.prepare("SELECT id FROM games")?;
                let ids = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
                Ok(ids)
            })
            .unwrap_or_default();
        for id in ids {
            let key = format!("enriched:{id}");
            if db(&app).with(|c| db::kv_get(c, &key)).ok().flatten().is_some() {
                continue;
            }
            enrich_game(&app, &id, true).await;
            let _ = db(&app).with(|c| db::kv_set(c, &key, &now_iso()));
        }
        crate::detect::resync(&app);
    });
}

// ------------------------------------------------------------------ play sessions

pub fn game_started(app: &AppHandle, game_id: &str) -> Option<i64> {
    let db = db(app);
    let session = db.with(|c| db::start_session(c, game_id)).ok();
    let name = db.with(|c| db::get_game(c, game_id)).ok().flatten().map(|g| g.name);
    if let Some(name) = name {
        log(app, "info", "detect", format!("Now playing: {name}"));
        if settings(app).notification.playing_toast {
            crate::overlay::notify_info(
                app,
                OverlayInfo { title: "Tracking achievements".into(), body: name, icon: None },
            );
        }
    }
    library_changed(app);
    session
}

pub fn game_stopped(app: &AppHandle, session_id: i64) {
    let _ = db(app).with(|c| db::end_session(c, session_id));
    library_changed(app);
}
