//! Achievement list sources (Steam, Exophase, RetroAchievements) and image caching.
pub mod exophase;
pub mod http;
pub mod images;
pub mod retro;
pub mod steam;
pub mod suggest;

pub use suggest::Suggestion;

use crate::library;
use crate::models::*;
use crate::settings::Sources;
use anyhow::{anyhow, Result};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::AppHandle;

/// Everything the fetchers need from settings, so they can run (and be tested) without an app.
#[derive(Debug, Clone)]
pub struct Cfg {
    pub delay: Duration,
    pub language: String,
    pub steam_api_key: String,
    pub ra_username: String,
    pub ra_api_key: String,
}

impl Cfg {
    pub fn from_settings(s: &Sources) -> Self {
        Self {
            delay: Duration::from_millis(s.request_delay_ms as u64),
            language: if s.language.trim().is_empty() { "english".into() } else { s.language.trim().to_string() },
            steam_api_key: s.steam_api_key.clone(),
            ra_username: s.ra_username.clone(),
            ra_api_key: s.ra_api_key.clone(),
        }
    }
}

impl Default for Cfg {
    fn default() -> Self {
        Self::from_settings(&Sources::default())
    }
}

fn cfg(app: &AppHandle) -> Cfg {
    Cfg::from_settings(&library::settings(app).sources)
}

const CACHE_TTL: Duration = Duration::from_secs(600);

fn search_cache() -> &'static http::TtlCache<Vec<SearchResult>> {
    static C: OnceLock<http::TtlCache<Vec<SearchResult>>> = OnceLock::new();
    C.get_or_init(|| http::TtlCache::new(CACHE_TTL))
}

/// Lists fetched while resolving a pasted URL/id, handed to the `fetch` that usually follows.
fn prefetch_cache() -> &'static http::TtlCache<FetchedSet> {
    static C: OnceLock<http::TtlCache<FetchedSet>> = OnceLock::new();
    C.get_or_init(|| http::TtlCache::new(Duration::from_secs(120)))
}

// ------------------------------------------------------------------ search

/// A pasted URL or id that points at one specific list.
#[derive(Debug, PartialEq)]
pub enum Direct {
    Steam(u32),
    Exophase(String),
    Retro(u32),
}

pub fn parse_direct(q: &str) -> Option<Direct> {
    let q = q.trim();
    if let Some(id) = retro::id_from(q) {
        return Some(Direct::Retro(id));
    }
    if let Some(slug) = exophase::slug_from_url(q) {
        return Some(Direct::Exophase(slug));
    }
    steam::appid_from(q).map(Direct::Steam)
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Title relevance: exact > whole-word prefix > whole-word anywhere > prefix > substring > fuzzy.
pub fn relevance(query: &str, title: &str) -> f64 {
    let (q, t) = (normalize(query), normalize(title));
    if q.is_empty() {
        return 0.0;
    }
    let len_penalty = (t.len() as f64 - q.len() as f64).abs().min(100.0);
    let fuzzy = strsim::jaro_winkler(&q, &t) * 100.0;
    let padded = format!(" {t} ");
    if t == q {
        // Prefer "GRID" over "GRID/" when both normalize to the same text.
        if title.trim().eq_ignore_ascii_case(query.trim()) { 1010.0 } else { 1000.0 }
    } else if t.starts_with(&format!("{q} ")) {
        800.0 - len_penalty + fuzzy / 10.0
    } else if padded.contains(&format!(" {q} ")) {
        700.0 - len_penalty + fuzzy / 10.0
    } else if t.starts_with(&q) {
        500.0 - len_penalty + fuzzy / 10.0
    } else if t.contains(&q) {
        300.0 - len_penalty + fuzzy / 10.0
    } else {
        fuzzy
    }
}

pub fn platform_matches(result_platform: &str, filter: Option<&str>) -> bool {
    match filter.map(str::trim) {
        None | Some("") | Some("all") | Some("any") => true,
        Some(f) => result_platform == f || result_platform.starts_with(f),
    }
}

async fn cached_search<F>(key: String, f: F) -> Result<Vec<SearchResult>>
where
    F: std::future::Future<Output = Result<Vec<SearchResult>>>,
{
    if let Some(hit) = search_cache().get(&key) {
        return Ok(hit);
    }
    let r = f.await?;
    search_cache().put(&key, r.clone());
    Ok(r)
}

fn to_result(f: &FetchedSet, url: Option<String>) -> SearchResult {
    SearchResult {
        source: f.source.clone(),
        source_ref: f.source_ref.clone(),
        title: f.game_name.clone(),
        platform: f.platform.clone(),
        achievement_count: Some(f.achievements.len() as u32),
        url,
        cover_url: f.cover_url.clone(),
    }
}

async fn lookup(cfg: &Cfg, d: &Direct) -> Result<SearchResult> {
    let (set, url) = match d {
        Direct::Steam(id) => {
            (steam::fetch(cfg, *id).await?, Some(format!("https://store.steampowered.com/app/{id}/")))
        }
        Direct::Exophase(slug) => (exophase::fetch(cfg, slug).await?, Some(exophase::page_url(slug))),
        Direct::Retro(id) => (retro::fetch(cfg, *id).await?, Some(format!("https://retroachievements.org/game/{id}"))),
    };
    prefetch_cache().put(&format!("{}|{}", set.source, set.source_ref), set.clone());
    Ok(to_result(&set, url))
}

/// Search every enabled source concurrently. A failing source is logged and skipped; the call
/// only fails when every source failed. Pasted URLs/ids resolve to that exact list.
pub async fn search(app: &AppHandle, query: &str, platform: Option<&str>) -> Result<Vec<SearchResult>> {
    let s = library::settings(app).sources;
    let cfg = Cfg::from_settings(&s);
    let (results, errors) = search_with(&cfg, &s, query, platform).await;
    for e in &errors {
        library::log(app, "warn", "sources", e);
    }
    if results.is_empty() && !errors.is_empty() {
        return Err(anyhow!(errors.join("; ")));
    }
    Ok(results)
}

/// App-independent search core. Returns results plus one message per failed source.
pub async fn search_with(cfg: &Cfg, s: &Sources, query: &str, platform: Option<&str>) -> (Vec<SearchResult>, Vec<String>) {
    let query = query.trim();
    let mut errors = vec![];
    if query.is_empty() {
        return (vec![], errors);
    }
    let direct = parse_direct(query);
    let is_bare_number = query.chars().all(|c| c.is_ascii_digit());

    if let Some(d) = direct.as_ref().filter(|_| !is_bare_number) {
        let enabled = match d {
            Direct::Steam(_) => s.steam,
            Direct::Exophase(_) => s.exophase,
            Direct::Retro(_) => s.retroachievements,
        };
        if !enabled {
            let name = match d {
                Direct::Steam(_) => "Steam",
                Direct::Exophase(_) => "Exophase",
                Direct::Retro(_) => "RetroAchievements",
            };
            return (vec![], vec![format!("{name} is disabled in Settings → Sources")]);
        }
        return match lookup(cfg, d).await {
            Ok(r) => (vec![r], errors),
            Err(e) => (vec![], vec![e.to_string()]),
        };
    }

    // A bare number is probably a Steam appid, but could also be a title like "1942": do both.
    let want_steam = s.steam && platform_matches("steam", platform);
    let steam_direct = async {
        match direct {
            Some(Direct::Steam(id)) if want_steam => Some(lookup(cfg, &Direct::Steam(id)).await),
            _ => None,
        }
    };
    let steam_text = async {
        if !want_steam {
            return None;
        }
        Some(cached_search(format!("steam|{}", normalize(query)), steam::search(cfg, query)).await)
    };
    let exo_text = async {
        if !s.exophase {
            return None;
        }
        Some(cached_search(format!("exophase|{}", normalize(query)), exophase::search(cfg, query)).await)
    };
    let (d, st, ex) = tokio::join!(steam_direct, steam_text, exo_text);

    let mut out: Vec<SearchResult> = vec![];
    if let Some(Ok(r)) = d {
        out.push(r);
    }
    for (name, r) in [("Steam", st), ("Exophase", ex)] {
        match r {
            Some(Ok(list)) => out.extend(list),
            Some(Err(e)) => errors.push(format!("{name} search failed: {e}")),
            None => {}
        }
    }
    if !s.steam && !s.exophase {
        errors.push("No searchable sources are enabled (Settings → Sources)".into());
    }

    out.retain(|r| platform_matches(&r.platform, platform));
    let mut seen = std::collections::HashSet::new();
    out.retain(|r| seen.insert((r.source.clone(), r.source_ref.clone())));
    let mut scored: Vec<(f64, SearchResult)> = out
        .into_iter()
        .map(|r| {
            let exact_id = r.source_ref == query;
            (if exact_id { 2000.0 } else { relevance(query, &r.title) }, r)
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    (scored.into_iter().take(60).map(|(_, r)| r).collect(), errors)
}

// ------------------------------------------------------------------ fetch

pub async fn fetch_with(cfg: &Cfg, source: &str, source_ref: &str) -> Result<FetchedSet> {
    let r = source_ref.trim();
    match source {
        steam::SOURCE | "steam" => {
            let appid = steam::appid_from(r).ok_or_else(|| anyhow!("'{r}' is not a Steam appid"))?;
            steam::fetch(cfg, appid).await
        }
        exophase::SOURCE => exophase::fetch(cfg, r).await,
        retro::SOURCE | "retro" => {
            let id = r.parse().ok().or_else(|| retro::id_from(r)).ok_or_else(|| anyhow!("'{r}' is not a RetroAchievements game id"))?;
            retro::fetch(cfg, id).await
        }
        other => Err(anyhow!("unknown list source '{other}'")),
    }
}

pub async fn fetch(app: &AppHandle, source: &str, source_ref: &str) -> Result<FetchedSet> {
    let canonical = match source {
        "steam" => steam::SOURCE,
        "retro" => retro::SOURCE,
        s => s,
    };
    if let Some(hit) = prefetch_cache().take(&format!("{canonical}|{}", source_ref.trim())) {
        return Ok(hit);
    }
    fetch_with(&cfg(app), source, source_ref).await
}

// ------------------------------------------------------------------ images

/// Download (or copy, for local paths) an image into the cache; returns the absolute local path.
pub async fn cache_image(app: &AppHandle, path_or_url: &str) -> Result<String> {
    let dir = library::state(app).paths.images.clone();
    let p = images::cache(&dir, path_or_url, cfg(app).delay).await?;
    Ok(p.to_string_lossy().into_owned())
}

/// Cache all icons of a set (+ the game cover) and rewrite the stored paths to local files.
pub async fn cache_set_images(app: &AppHandle, set_id: &str, game_id: &str, cover_url: Option<&str>) -> Result<()> {
    let dir = library::state(app).paths.images.clone();
    let delay = cfg(app).delay;
    let db = library::db(app);

    let rows: Vec<(String, Option<String>, Option<String>)> = db.with(|c| {
        let mut st = c.prepare("SELECT id, icon, icon_locked FROM achievements WHERE set_id = ?1")?;
        let rows = st
            .query_map([set_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let game: Option<(Option<String>, Option<u32>)> = db.with(|c| {
        let mut st = c.prepare("SELECT cover, steam_appid FROM games WHERE id = ?1")?;
        let mut q = st.query_map([game_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(q.next().transpose()?)
    })?;

    let mut urls: Vec<String> = rows
        .iter()
        .flat_map(|(_, a, b)| [a, b])
        .flatten()
        .filter(|u| images::is_remote(u))
        .cloned()
        .collect();
    urls.sort();
    urls.dedup();
    let total = urls.len();
    let results = images::download_all(&dir, urls, delay, 4).await;
    let local = |u: &Option<String>| -> Option<String> {
        u.as_ref().and_then(|u| results.get(u)).and_then(|r| r.as_ref().ok()).map(|p| p.to_string_lossy().into_owned())
    };
    db.with_tx(|c| {
        let mut up_icon = c.prepare("UPDATE achievements SET icon = ?1 WHERE set_id = ?2 AND id = ?3")?;
        let mut up_locked = c.prepare("UPDATE achievements SET icon_locked = ?1 WHERE set_id = ?2 AND id = ?3")?;
        for (id, icon, locked) in &rows {
            if let Some(p) = local(icon) {
                up_icon.execute(rusqlite::params![p, set_id, id])?;
            }
            if let Some(p) = local(locked) {
                up_locked.execute(rusqlite::params![p, set_id, id])?;
            }
        }
        Ok(())
    })?;
    let mut failures: Vec<&String> = results.values().filter_map(|r| r.as_ref().err()).collect();

    // Cover: only when the game has none yet (or still points at a remote/missing file).
    let mut cover_error = None;
    if let Some((current, appid)) = game {
        let needs = match current.as_deref() {
            None | Some("") => true,
            Some(c) => images::is_remote(c) || !std::path::Path::new(c).is_file(),
        };
        if needs {
            let mut candidates: Vec<String> = vec![];
            if let Some(c) = current.as_deref().filter(|c| images::is_remote(c)) {
                candidates.push(c.to_string());
            }
            // Portrait Steam art suits the library grid better than most sources' banners.
            let steam_art = match appid {
                Some(a) => steam::cover_candidates(&cfg(app), a).await,
                None => vec![],
            };
            if let Some(first) = steam_art.first() {
                candidates.push(first.clone());
            }
            if let Some(c) = cover_url.filter(|c| !c.trim().is_empty()) {
                candidates.push(c.to_string());
            }
            candidates.extend(steam_art.into_iter().skip(1));
            let mut seen = std::collections::HashSet::new();
            candidates.retain(|c| seen.insert(c.clone()));
            for c in &candidates {
                match images::cache(&dir, c, delay).await {
                    Ok(p) => {
                        let p = p.to_string_lossy().into_owned();
                        db.with(|conn| {
                            conn.execute("UPDATE games SET cover = ?1 WHERE id = ?2", rusqlite::params![p, game_id])?;
                            Ok(())
                        })?;
                        cover_error = None;
                        break;
                    }
                    Err(e) => cover_error = Some(format!("cover: {e}")),
                }
            }
        }
    }
    if let Some(e) = &cover_error {
        failures.push(e);
    }
    if !failures.is_empty() {
        library::log(
            app,
            "warn",
            "sources",
            format!("{} of {} images for {set_id} couldn't be cached (first error: {})", failures.len(), total.max(1), failures[0]),
        );
    }
    Ok(())
}

// ------------------------------------------------------------------ covers & suggestions

/// A remote cover URL for a game: Steam portrait art (header as fallback) for Steam games,
/// otherwise the art of a confident title match on Steam or Exophase.
pub async fn find_cover(app: &AppHandle, game: &Game) -> Result<Option<String>> {
    let s = library::settings(app).sources;
    Ok(suggest::cover_candidates(&Cfg::from_settings(&s), &s, game).await?.into_iter().next())
}

/// Give a game without a (local, existing) cover one. Returns true when a cover was stored.
pub async fn ensure_cover(app: &AppHandle, game_id: &str) -> Result<bool> {
    let db = library::db(app);
    let game = db
        .with(|c| crate::db::get_game(c, game_id))?
        .ok_or_else(|| anyhow!("game {game_id} not found"))?;
    if let Some(c) = game.cover.as_deref().filter(|c| !c.is_empty() && !images::is_remote(c)) {
        if std::path::Path::new(c).is_file() {
            return Ok(false);
        }
    }
    let s = library::settings(app).sources;
    let cfg = Cfg::from_settings(&s);
    let dir = library::state(app).paths.images.clone();
    let mut last_err = None;
    for url in suggest::cover_candidates(&cfg, &s, &game).await? {
        match images::cache(&dir, &url, cfg.delay).await {
            Ok(p) => {
                let p = p.to_string_lossy().into_owned();
                db.with(|c| {
                    c.execute("UPDATE games SET cover = ?1 WHERE id = ?2", rusqlite::params![p, game_id])?;
                    Ok(())
                })?;
                return Ok(true);
            }
            Err(e) => last_err = Some(e),
        }
    }
    match last_err {
        Some(e) => Err(anyhow!("no cover could be downloaded for {}: {e}", game.name)),
        None => Ok(false),
    }
}

/// Achievement lists that probably belong to `game`, best first.
pub async fn suggest_lists(app: &AppHandle, game: &Game) -> Result<Vec<Suggestion>> {
    let s = library::settings(app).sources;
    suggest::suggest(&Cfg::from_settings(&s), &s, game).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_refs() {
        assert_eq!(parse_direct("730"), Some(Direct::Steam(730)));
        assert_eq!(parse_direct("https://store.steampowered.com/app/1506830/FIFA_22/"), Some(Direct::Steam(1506830)));
        assert_eq!(
            parse_direct("https://www.exophase.com/game/grid-xbox-360/achievements/"),
            Some(Direct::Exophase("grid-xbox-360".into()))
        );
        assert_eq!(parse_direct("https://retroachievements.org/game/1"), Some(Direct::Retro(1)));
        assert_eq!(parse_direct("GRID"), None);
    }

    #[test]
    fn ranking() {
        assert!(relevance("GRID", "GRID") > relevance("GRID", "GRID 2"));
        assert!(relevance("GRID", "GRID") > relevance("GRID", "GRID/"));
        assert!(relevance("GRID", "GRID 2") > relevance("GRID", "Gridz Keeper"));
        assert!(relevance("GRID", "Race Driver: GRID") > relevance("GRID", "Gridz Keeper"));
        assert!(relevance("trackmania", "Trackmania Turbo") > relevance("trackmania", "Tracks"));
    }

    #[test]
    fn platform_filter() {
        assert!(platform_matches("xbox360", Some("xbox360")));
        assert!(platform_matches("xbox360", Some("xbox")));
        assert!(!platform_matches("ps3", Some("xbox360")));
        assert!(platform_matches("ps3", None));
        assert!(platform_matches("ps3", Some("all")));
    }
}

/// Live network tests: `cargo test sources -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;
    use std::collections::HashMap;

    fn quick() -> Cfg {
        Cfg { delay: Duration::from_millis(800), ..Cfg::default() }
    }

    fn summary(s: &FetchedSet) -> String {
        let hidden = s.achievements.iter().filter(|a| a.hidden).count();
        let with_pct = s.achievements.iter().filter(|a| a.rarity_pct.is_some()).count();
        let first = s.achievements.first().map(|a| format!("{} = {} ({:?}%)", a.id, a.name, a.rarity_pct));
        format!(
            "{} [{} / {}] {} achievements, {hidden} hidden, {with_pct} with rarity, cover {:?}, first: {:?}",
            s.game_name,
            s.platform,
            s.name,
            s.achievements.len(),
            s.cover_url,
            first
        )
    }

    async fn show_search(q: &str, platform: Option<&str>) -> Vec<SearchResult> {
        let (r, errs) = search_with(&quick(), &Sources::default(), q, platform).await;
        println!("search {q:?} ({platform:?}): {} results, errors {errs:?}", r.len());
        for x in r.iter().take(12) {
            println!("   {:<18} {:<40} {:<10} {:?} {}", x.source, x.source_ref, x.platform, x.achievement_count, x.title);
        }
        assert!(errs.is_empty(), "{errs:?}");
        r
    }

    #[tokio::test]
    #[ignore]
    async fn live_steam_fetch() {
        let cfg = quick();
        let cs2 = steam::fetch(&cfg, 730).await.unwrap();
        println!("730: {}", summary(&cs2));
        assert!(cs2.achievements.iter().any(|a| a.id == "PLAY_CS2"));
        let fifa = steam::fetch(&cfg, 1506830).await.unwrap();
        println!("1506830: {}", summary(&fifa));
        assert_eq!(fifa.game_name, "FIFA 22");
        assert!(fifa.achievements.len() >= 30);
        assert!(fifa.achievements.iter().all(|a| a.id.starts_with("Achievement_")));
    }

    /// Checks the keyless community-page + percentages pairing against the exact schema.
    #[tokio::test]
    #[ignore]
    async fn live_steam_community_matching() {
        let cfg = quick();
        for appid in [730u32, 1506830, 620, 44350] {
            let exact = steam::fetch(&cfg, appid).await.unwrap();
            let url = format!("https://steamcommunity.com/stats/{appid}/achievements/?l=english");
            let (html, _) = http::get_text(&url, cfg.delay, &[]).await.unwrap();
            let (_, rows) = steam::parse_community(&html);
            let pct_url = format!("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={appid}");
            let (pj, _) = http::get_text(&pct_url, cfg.delay, &[]).await.unwrap();
            let pcts = steam::parse_percentages(&pj).unwrap();
            let matched = steam::match_community(&rows, &pcts).unwrap();
            let names: HashMap<_, _> = exact.achievements.iter().map(|a| (a.id.clone(), normalize(&a.name))).collect();
            let ok = matched.iter().filter(|m| names.get(&m.id) == Some(&normalize(&m.name))).count();
            println!("{appid}: community pairing {ok}/{} correct", matched.len());
            assert_eq!(ok, matched.len());
        }
    }

    #[tokio::test]
    #[ignore]
    async fn live_exophase_fetch() {
        let cfg = quick();
        let grid = exophase::fetch(&cfg, "grid-xbox-360").await.unwrap();
        println!("grid-xbox-360: {}", summary(&grid));
        assert_eq!(grid.platform, "xbox360");
        assert_eq!(grid.achievements.len(), 54);
        assert_eq!(grid.achievements.iter().filter_map(|a| a.points).sum::<i64>(), 1100);
        let ps3 = exophase::fetch(&cfg, "grid-2-ps3").await.unwrap();
        println!("grid-2-ps3: {}", summary(&ps3));
        assert_eq!(ps3.platform, "ps3");
        assert!(ps3.achievements.iter().any(|a| a.hidden));
    }

    #[tokio::test]
    #[ignore]
    async fn live_search() {
        let grid = show_search("GRID", None).await;
        assert!(grid.iter().any(|r| r.source_ref == "grid-xbox-360"));
        let x360 = show_search("GRID", Some("xbox360")).await;
        assert!(x360.iter().all(|r| r.platform == "xbox360"));
        show_search("FIFA 22", None).await;
        show_search("Trackmania", None).await;
        let csgo = show_search("Counter-Strike: Global Offensive", None).await;
        assert!(!csgo.is_empty());
        let direct = show_search("https://store.steampowered.com/app/1506830/", None).await;
        assert_eq!(direct.len(), 1);
        let exo = show_search("https://www.exophase.com/game/grid-xbox-360/achievements/", None).await;
        assert_eq!(exo[0].achievement_count, Some(54));
    }

    fn game(name: &str, appid: Option<u32>, install: Option<&str>) -> Game {
        Game { name: name.into(), steam_appid: appid, install_path: install.map(str::to_string), ..Default::default() }
    }

    async fn show_suggest(g: &Game) -> Vec<Suggestion> {
        let r = suggest::suggest(&quick(), &Sources::default(), g).await.unwrap();
        println!("suggest {:?} (appid {:?}, install {:?}): {} suggestions", g.name, g.steam_appid, g.install_path, r.len());
        for x in r.iter().take(8) {
            println!("   {:.2} {:<16} {:<34} {:<10} {:?} {} — {}", x.confidence, x.result.source, x.result.source_ref, x.result.platform, x.result.achievement_count, x.result.title, x.reason);
        }
        let covers = suggest::cover_candidates(&quick(), &Sources::default(), g).await.unwrap();
        println!("   cover: {:?}", covers.first());
        r
    }

    #[tokio::test]
    #[ignore]
    async fn live_suggestions() {
        let fifa = show_suggest(&game("FIFA 22", None, Some("/home/radu/Games/fifa-22"))).await;
        assert_eq!(fifa[0].result.source_ref, "1506830");
        assert_eq!(fifa[0].confidence, 1.0);
        let grid = show_suggest(&game("GRID", None, Some("/home/radu/Games/grid/drive_c/Program Files/Codemasters/Race Driver - GRID"))).await;
        assert_eq!(grid[0].result.source_ref, "grid-xbox-360");
        let tm = show_suggest(&game("Trackmania", Some(2225070), None)).await;
        assert!(!tm.is_empty());
        show_suggest(&game("eFootball™", Some(1665460), None)).await;
        let fmm = show_suggest(&game("FIFA Mod Manager", None, None)).await;
        assert!(fmm.iter().all(|s| s.confidence < 0.7));
    }

    #[tokio::test]
    #[ignore]
    async fn live_steam_covers() {
        let cfg = quick();
        for appid in [570u32, 2225070, 1665460, 4999690, 3472040, 1506830] {
            let c = steam::cover_candidates(&cfg, appid).await;
            let ok = http::exists(&c[0], cfg.delay).await;
            println!("{appid}: {} ({})", c[0], if ok { "200" } else { "MISSING" });
            assert!(ok);
        }
    }

    #[tokio::test]
    #[ignore]
    async fn live_image_download() {
        let dir = std::env::temp_dir().join(format!("ah-live-img-{}", std::process::id()));
        let urls = vec![
            steam::cover_url(1506830),
            "https://m.exophase.com/xbox/awards/l/68e38b.png".to_string(),
            "https://shared.fastly.steamstatic.com/community_assets/images/apps/730/f75dd04fa12445a8ec43be65fa16ff1b8d2bf82e.jpg".to_string(),
        ];
        let r = images::download_all(&dir, urls.clone(), Duration::from_millis(500), 4).await;
        for u in &urls {
            let p = r[u].as_ref().unwrap();
            println!("{u} -> {}", p.display());
            assert!(p.is_file());
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
