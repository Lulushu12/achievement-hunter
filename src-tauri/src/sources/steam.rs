//! Steam: store search, achievement schemas (keyless IPlayerService, or GetSchemaForGame with a
//! Web API key) and the community global-stats page as a last-resort fallback.
use super::http;
use super::Cfg;
use crate::models::*;
use anyhow::{anyhow, Result};
use scraper::{Html, Selector};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

pub const SOURCE: &str = "steam_community";
const ICON_BASE: &str = "https://shared.fastly.steamstatic.com/community_assets/images/apps";

pub fn cover_url(appid: u32) -> String {
    format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/library_600x900.jpg")
}

pub fn header_url(appid: u32) -> String {
    format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg")
}

/// Appid from a bare number or any store/community/SteamDB app URL.
pub fn appid_from(q: &str) -> Option<u32> {
    let q = q.trim();
    if !q.is_empty() && q.len() <= 10 && q.chars().all(|c| c.is_ascii_digit()) {
        return q.parse().ok().filter(|n| *n > 0);
    }
    let re = regex::Regex::new(
        r"(?i)(?:store\.steampowered\.com/(?:app|agecheck/app)|steamcommunity\.com/(?:app|stats)|steamdb\.info/app)/(\d+)",
    )
    .ok()?;
    re.captures(q).and_then(|c| c[1].parse().ok())
}

// ------------------------------------------------------------------ search

#[derive(Deserialize)]
struct StoreSearch {
    #[serde(default)]
    items: Vec<StoreItem>,
}

#[derive(Deserialize)]
struct StoreItem {
    #[serde(rename = "type", default)]
    kind: String,
    name: String,
    id: u32,
    tiny_image: Option<String>,
}

pub fn parse_store_search(json: &str) -> Result<Vec<SearchResult>> {
    let s: StoreSearch = serde_json::from_str(json).map_err(|e| anyhow!("Steam search response unreadable ({e})"))?;
    Ok(s.items
        .into_iter()
        .filter(|i| i.kind.is_empty() || i.kind == "app")
        .map(|i| SearchResult {
            source: SOURCE.into(),
            source_ref: i.id.to_string(),
            title: i.name,
            platform: "steam".into(),
            achievement_count: None,
            url: Some(format!("https://store.steampowered.com/app/{}/", i.id)),
            cover_url: i.tiny_image,
        })
        .collect())
}

const HOUR: Duration = Duration::from_secs(3600);

fn search_cache() -> &'static http::TtlCache<Vec<SearchResult>> {
    static C: OnceLock<http::TtlCache<Vec<SearchResult>>> = OnceLock::new();
    C.get_or_init(|| http::TtlCache::new(Duration::from_secs(600)))
}

pub async fn search(cfg: &Cfg, query: &str) -> Result<Vec<SearchResult>> {
    let key = query.trim().to_lowercase();
    if let Some(hit) = search_cache().get(&key) {
        return Ok(hit);
    }
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        urlencoding::encode(query.trim())
    );
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    let r = parse_store_search(&body)?;
    search_cache().put(&key, r.clone());
    Ok(r)
}

// ------------------------------------------------------------------ store art (IStoreBrowseService)

const ASSET_BASE: &str = "https://shared.akamai.steamstatic.com/store_item_assets";

/// Store name + art for an app. New apps keep their art under hashed paths, so the URLs must
/// come from the store API rather than being built from the appid.
#[derive(Debug, Clone, Default)]
pub struct StoreApp {
    pub name: Option<String>,
    /// 600x900 (or 300x450) library capsule.
    pub portrait: Option<String>,
    pub header: Option<String>,
}

pub fn parse_store_items(json: &str) -> Result<HashMap<u32, StoreApp>> {
    let v: Value = serde_json::from_str(json).map_err(|e| anyhow!("Steam store response unreadable ({e})"))?;
    let mut out = HashMap::new();
    for item in v["response"]["store_items"].as_array().into_iter().flatten() {
        let Some(appid) = item["appid"].as_u64().map(|a| a as u32) else { continue };
        if item["success"].as_i64() != Some(1) {
            out.insert(appid, StoreApp::default());
            continue;
        }
        let a = &item["assets"];
        let fmt = a["asset_url_format"].as_str().unwrap_or_default();
        let url = |key: &str| {
            a[key]
                .as_str()
                .filter(|f| !f.is_empty() && fmt.contains("${FILENAME}"))
                .map(|f| format!("{ASSET_BASE}/{}", fmt.replace("${FILENAME}", f)))
        };
        out.insert(
            appid,
            StoreApp {
                name: item["name"].as_str().map(str::to_string),
                portrait: url("library_capsule_2x").or_else(|| url("library_capsule")),
                header: url("header").or_else(|| url("header_2x")),
            },
        );
    }
    Ok(out)
}

fn store_cache() -> &'static http::TtlCache<StoreApp> {
    static C: OnceLock<http::TtlCache<StoreApp>> = OnceLock::new();
    C.get_or_init(|| http::TtlCache::new(HOUR))
}

pub async fn store_app(cfg: &Cfg, appid: u32) -> Result<StoreApp> {
    let key = appid.to_string();
    if let Some(hit) = store_cache().get(&key) {
        return Ok(hit);
    }
    let input = serde_json::json!({
        "ids": [{ "appid": appid }],
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true }
    });
    let url = format!(
        "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}",
        urlencoding::encode(&input.to_string())
    );
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    let app = parse_store_items(&body)?.remove(&appid).unwrap_or_default();
    store_cache().put(&key, app.clone());
    Ok(app)
}

/// Cover URLs to try in order: portrait library art, then the landscape header. Falls back to
/// the legacy fixed CDN paths when the store API has nothing (delisted/removed apps).
pub async fn cover_candidates(cfg: &Cfg, appid: u32) -> Vec<String> {
    let mut out = vec![];
    if let Ok(a) = store_app(cfg, appid).await {
        out.extend(a.portrait);
        out.extend(a.header);
    }
    for legacy in [cover_url(appid), header_url(appid)] {
        if !out.contains(&legacy) {
            out.push(legacy);
        }
    }
    out
}

fn count_cache() -> &'static http::TtlCache<usize> {
    static C: OnceLock<http::TtlCache<usize>> = OnceLock::new();
    C.get_or_init(|| http::TtlCache::new(HOUR))
}

/// Number of Steam achievements an app has (0 when it has none).
pub async fn achievement_count(cfg: &Cfg, appid: u32) -> Result<usize> {
    let key = appid.to_string();
    if let Some(n) = count_cache().get(&key) {
        return Ok(n);
    }
    let n = fetch_gga(cfg, appid).await?.len();
    count_cache().put(&key, n);
    Ok(n)
}

// ------------------------------------------------------------------ JSON helpers

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
        Value::String(s) => s == "1" || s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn icon(appid: u32, v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() {
        None
    } else if v.starts_with("http") {
        Some(v.to_string())
    } else {
        Some(format!("{ICON_BASE}/{appid}/{v}"))
    }
}

// ------------------------------------------------------------------ keyless IPlayerService

#[derive(Deserialize)]
struct GgaResp {
    response: GgaInner,
}

#[derive(Deserialize)]
struct GgaInner {
    #[serde(default)]
    achievements: Vec<GgaAch>,
}

#[derive(Deserialize)]
struct GgaAch {
    internal_name: String,
    #[serde(default)]
    localized_name: String,
    #[serde(default)]
    localized_desc: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    icon_gray: String,
    #[serde(default)]
    hidden: Value,
    #[serde(default)]
    player_percent_unlocked: Value,
}

pub fn parse_gga(json: &str, appid: u32) -> Result<Vec<FetchedAchievement>> {
    let r: GgaResp = serde_json::from_str(json).map_err(|e| anyhow!("Steam achievement response unreadable ({e})"))?;
    Ok(r.response
        .achievements
        .into_iter()
        .map(|a| FetchedAchievement {
            name: match a.localized_name.trim() {
                "" => a.internal_name.clone(),
                n => n.to_string(),
            },
            id: a.internal_name,
            description: a.localized_desc.trim().to_string(),
            icon_url: icon(appid, &a.icon),
            icon_locked_url: icon(appid, &a.icon_gray),
            points: None,
            rarity_pct: num(&a.player_percent_unlocked),
            hidden: truthy(&a.hidden),
        })
        .collect())
}

async fn fetch_gga(cfg: &Cfg, appid: u32) -> Result<Vec<FetchedAchievement>> {
    let url = format!(
        "https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid={appid}&language={}",
        urlencoding::encode(&cfg.language)
    );
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    parse_gga(&body, appid)
}

// ------------------------------------------------------------------ Web API key: GetSchemaForGame

pub fn parse_schema(json: &str) -> Result<(Option<String>, Vec<FetchedAchievement>)> {
    let v: Value = serde_json::from_str(json).map_err(|e| anyhow!("Steam schema response unreadable ({e})"))?;
    let game = &v["game"];
    let name = game["gameName"].as_str().map(str::to_string).filter(|s| !s.is_empty());
    let list = game["availableGameStats"]["achievements"].as_array().cloned().unwrap_or_default();
    let achievements = list
        .iter()
        .filter_map(|a| {
            let id = a["name"].as_str()?.to_string();
            let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
            Some(FetchedAchievement {
                name: Some(s("displayName")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone()),
                description: s("description"),
                icon_url: Some(s("icon")).filter(|u| !u.is_empty()),
                icon_locked_url: Some(s("icongray")).filter(|u| !u.is_empty()),
                points: None,
                rarity_pct: None,
                hidden: truthy(&a["hidden"]),
                id,
            })
        })
        .collect();
    Ok((name, achievements))
}

/// API name + global percentage, in the order the API returns them (most unlocked first).
pub fn parse_percentages(json: &str) -> Result<Vec<(String, f64)>> {
    let v: Value = serde_json::from_str(json).map_err(|e| anyhow!("Steam percentages response unreadable ({e})"))?;
    Ok(v["achievementpercentages"]["achievements"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|a| Some((a["name"].as_str()?.to_string(), num(&a["percent"])?)))
                .collect()
        })
        .unwrap_or_default())
}

async fn fetch_percentages(cfg: &Cfg, appid: u32) -> Result<Vec<(String, f64)>> {
    let url = format!("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={appid}");
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    parse_percentages(&body)
}

async fn fetch_schema(cfg: &Cfg, appid: u32) -> Result<(Option<String>, Vec<FetchedAchievement>)> {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/v2/?key={}&appid={appid}&l={}",
        urlencoding::encode(cfg.steam_api_key.trim()),
        urlencoding::encode(&cfg.language)
    );
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    let (name, mut list) = parse_schema(&body)?;
    if let Ok(pcts) = fetch_percentages(cfg, appid).await {
        let map: std::collections::HashMap<_, _> = pcts.into_iter().collect();
        for a in &mut list {
            a.rarity_pct = map.get(&a.id).copied();
        }
    }
    Ok((name, list))
}

// ------------------------------------------------------------------ community page (fallback)

#[derive(Debug, Clone)]
pub struct CommunityRow {
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub pct: Option<f64>,
}

pub fn parse_community(html: &str) -> (Option<String>, Vec<CommunityRow>) {
    let doc = Html::parse_document(html);
    let s = |q: &str| Selector::parse(q).expect("selector");
    let title = doc.select(&s("title")).next().map(|t| t.text().collect::<String>()).unwrap_or_default();
    let name = title
        .trim()
        .strip_prefix("Steam Community ::")
        .and_then(|t| t.trim().strip_suffix(":: Achievements"))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t != "Error");
    let clean = |e: scraper::ElementRef| e.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let (h3, h5, img, pct) = (s(".achieveTxt h3"), s(".achieveTxt h5"), s(".achieveImgHolder img"), s(".achievePercent"));
    let rows = doc
        .select(&s(".achieveRow"))
        .filter_map(|r| {
            Some(CommunityRow {
                name: clean(r.select(&h3).next()?),
                description: r.select(&h5).next().map(clean).unwrap_or_default(),
                icon: r.select(&img).next().and_then(|i| i.value().attr("src")).map(str::to_string),
                pct: r.select(&pct).next().and_then(|p| clean(p).trim_end_matches('%').parse().ok()),
            })
        })
        .collect();
    (name, rows)
}

/// Pair community rows (names, no API names) with API percentages (API names, no text).
/// Both lists are sorted by global percentage, both rounded to 0.1%. Within a group of equal
/// percentages the API lists achievements in the reverse of the page's order, so tie groups are
/// flipped before zipping. Verified on CS2, Portal 2, GRID 2 and FIFA 22 (149/149 correct).
pub fn match_community(rows: &[CommunityRow], pcts: &[(String, f64)]) -> Result<Vec<FetchedAchievement>> {
    if rows.is_empty() || rows.len() != pcts.len() {
        return Err(anyhow!(
            "can't pair the Steam community list ({} rows) with API names ({} entries)",
            rows.len(),
            pcts.len()
        ));
    }
    let mut api: Vec<(String, f64)> = pcts.to_vec();
    api.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut ordered = Vec::with_capacity(api.len());
    let mut i = 0;
    while i < api.len() {
        let mut j = i;
        while j < api.len() && (api[j].1 - api[i].1).abs() < 1e-9 {
            j += 1;
        }
        ordered.extend(api[i..j].iter().rev().cloned());
        i = j;
    }
    rows.iter()
        .zip(ordered)
        .map(|(r, (id, p))| {
            if let Some(rp) = r.pct {
                if (rp - p).abs() > 1.0 {
                    return Err(anyhow!("Steam community percentages don't line up with the API (\"{}\")", r.name));
                }
            }
            Ok(FetchedAchievement {
                id,
                name: r.name.clone(),
                description: r.description.clone(),
                icon_url: r.icon.clone(),
                icon_locked_url: None,
                points: None,
                rarity_pct: r.pct.or(Some(p)),
                hidden: false,
            })
        })
        .collect()
}

async fn fetch_community(cfg: &Cfg, appid: u32) -> Result<(Option<String>, Vec<CommunityRow>)> {
    let url = format!(
        "https://steamcommunity.com/stats/{appid}/achievements/?l={}",
        urlencoding::encode(&cfg.language)
    );
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    Ok(parse_community(&body))
}

async fn fetch_store_name(cfg: &Cfg, appid: u32) -> Option<String> {
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&filters=basic&l=english");
    let v: Value = http::get_json(&url, cfg.delay, &[]).await.ok()?;
    // Delisted apps can be answered under a successor's id, so don't index by our appid.
    v.as_object()?.values().find_map(|e| e["data"]["name"].as_str().map(str::to_string))
}

// ------------------------------------------------------------------ fetch

async fn primary_list(cfg: &Cfg, appid: u32) -> Result<(Option<String>, Vec<FetchedAchievement>)> {
    let mut errors = vec![];
    if !cfg.steam_api_key.trim().is_empty() {
        match fetch_schema(cfg, appid).await {
            Ok(r) if !r.1.is_empty() => return Ok(r),
            Ok(_) => {}
            Err(e) => errors.push(format!("GetSchemaForGame: {e}")),
        }
    }
    match fetch_gga(cfg, appid).await {
        Ok(l) => Ok((None, l)),
        Err(e) => {
            errors.push(e.to_string());
            Err(anyhow!(errors.join("; ")))
        }
    }
}

pub async fn fetch(cfg: &Cfg, appid: u32) -> Result<FetchedSet> {
    let (primary, community) = tokio::join!(primary_list(cfg, appid), fetch_community(cfg, appid));
    let (page_name, rows) = match &community {
        Ok((n, r)) => (n.clone(), r.clone()),
        Err(_) => (None, vec![]),
    };

    let (schema_name, achievements) = match primary {
        Ok((n, l)) if !l.is_empty() => (n, l),
        primary => {
            let why = match primary {
                Err(e) => e.to_string(),
                _ => "no achievements returned".into(),
            };
            if rows.is_empty() {
                if let Err(e) = &community {
                    return Err(anyhow!("Couldn't load Steam achievements for app {appid}: {why}; community page: {e}"));
                }
                return Err(anyhow!("Steam lists no achievements for app {appid}"));
            }
            let pcts = fetch_percentages(cfg, appid).await?;
            (None, match_community(&rows, &pcts)?)
        }
    };

    let art = store_app(cfg, appid).await.unwrap_or_default();
    let game_name = match page_name.or(schema_name).or(art.name.clone()) {
        Some(n) => n,
        None => fetch_store_name(cfg, appid).await.unwrap_or_else(|| format!("Steam app {appid}")),
    };
    let cover = match art.portrait.or(art.header) {
        Some(u) => u,
        None if http::exists(&cover_url(appid), cfg.delay).await => cover_url(appid),
        None => header_url(appid),
    };
    Ok(FetchedSet {
        platform: "steam".into(),
        source: SOURCE.into(),
        source_ref: appid.to_string(),
        name: "Steam".into(),
        game_name,
        cover_url: Some(cover),
        achievements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appids() {
        assert_eq!(appid_from("730"), Some(730));
        assert_eq!(appid_from("https://store.steampowered.com/app/1506830/FIFA_22/"), Some(1506830));
        assert_eq!(appid_from("steamcommunity.com/stats/620/achievements"), Some(620));
        assert_eq!(appid_from("https://steamcommunity.com/app/44350"), Some(44350));
        assert_eq!(appid_from("GRID 2"), None);
    }

    #[test]
    fn parses_gga() {
        let l = parse_gga(include_str!("fixtures/steam_gga_1506830.json"), 1506830).unwrap();
        assert_eq!(l.len(), 4);
        assert_eq!(l[0].id, "Achievement_GOSCC_1");
        assert_eq!(l[0].name, "Volta's best");
        assert_eq!(l[0].rarity_pct, Some(1.6));
        assert!(!l[0].hidden);
        assert_eq!(
            l[0].icon_url.as_deref(),
            Some("https://shared.fastly.steamstatic.com/community_assets/images/apps/1506830/2427839f267f18f934c4a68bdf88e1b7dde3d207.jpg")
        );
        assert!(l[0].icon_locked_url.as_deref().unwrap().ends_with("4af6f57a45343d97093673bdd4f3150597a8f558.jpg"));
    }

    #[test]
    fn parses_schema() {
        let json = r#"{"game":{"gameName":"Portal 2","availableGameStats":{"achievements":[
            {"name":"ACH_SURVIVE_CONTAINER_RIDE","defaultvalue":0,"displayName":"Wake Up Call","hidden":0,
             "description":"Survive the manual override","icon":"https://x/a.jpg","icongray":"https://x/b.jpg"},
            {"name":"ACH_SECRET","displayName":"Secret","hidden":1,"icon":"https://x/c.jpg","icongray":"https://x/d.jpg"}]}}}"#;
        let (name, l) = parse_schema(json).unwrap();
        assert_eq!(name.as_deref(), Some("Portal 2"));
        assert_eq!(l[0].id, "ACH_SURVIVE_CONTAINER_RIDE");
        assert!(l[1].hidden);
        assert_eq!(l[1].description, "");
    }

    #[test]
    fn matches_community_rows_to_api_names() {
        let (name, rows) = parse_community(include_str!("fixtures/steam_community_1506830.html"));
        assert_eq!(name.as_deref(), Some("FIFA 22"));
        assert_eq!(rows.len(), 6);
        let pcts = parse_percentages(include_str!("fixtures/steam_pct_1506830.json")).unwrap();
        let l = match_community(&rows, &pcts).unwrap();
        let by_name = |n: &str| l.iter().find(|a| a.name == n).unwrap().id.clone();
        // Ground truth from IPlayerService/GetGameAchievements.
        assert_eq!(by_name("Fresh Fit"), "Achievement_GOSCC_3");
        assert_eq!(by_name("Total Football"), "Achievement_GOSCC_29");
        assert_eq!(by_name("My House, My Rules"), "Achievement_GOSCC_14");
        assert_eq!(by_name("Winner Stays"), "Achievement_GOSCC_36");
        assert_eq!(by_name("Full wardrobe"), "Achievement_GOSCC_4");
        assert_eq!(l[0].id, "Achievement_GOSCC_7"); // page 39.0% vs API 38.9%
    }

    #[test]
    fn parses_store_art() {
        let m = parse_store_items(include_str!("fixtures/steam_store_items.json")).unwrap();
        let nba = &m[&3472040];
        assert_eq!(nba.name.as_deref(), Some("NBA 2K26"));
        assert_eq!(
            nba.portrait.as_deref(),
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3472040/bebd889b3d90330de84453f42c4dfd525a9ea06f/library_600x900_2x.jpg?t=1786115051")
        );
        assert!(nba.header.as_deref().unwrap().ends_with("/f7e126add75c3b09779b44cd349be93d31b0a80b/header.jpg?t=1786115051"));
        assert!(m[&570].portrait.as_deref().unwrap().contains("/570/6843027380c3bfd0952449fd9174f492ef2e7b40/library_capsule_2x.jpg"));
    }

    #[test]
    fn community_error_page_has_no_name() {
        let (name, rows) = parse_community("<html><head><title>Steam Community :: Error</title></head></html>");
        assert!(name.is_none() && rows.is_empty());
    }

    #[test]
    fn parses_store_search() {
        let json = r#"{"total":2,"items":[{"type":"app","name":"GRID Legends","id":1307710,"tiny_image":"https://x/c.jpg"},
            {"type":"sub","name":"Bundle","id":5}]}"#;
        let r = parse_store_search(json).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].source_ref, "1307710");
        assert_eq!(r[0].platform, "steam");
    }
}
