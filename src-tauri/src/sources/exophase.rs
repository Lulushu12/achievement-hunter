//! Exophase: public JSON search API + scraping of the game award pages.
use super::http;
use super::Cfg;
use crate::models::*;
use anyhow::{anyhow, Result};
use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;

pub const SOURCE: &str = "exophase";
const SEARCH_URL: &str = "https://api.exophase.com/public/archive/games";

/// Exophase platform slug -> our platform key.
pub fn map_platform(slug: &str) -> String {
    match slug {
        "xbox-360" => "xbox360",
        "xbox-one" => "xboxone",
        "xbox-series" => "xboxseries",
        "gfwl" => "gfwl",
        "windows-10" | "windows" => "windows",
        "ps3" => "ps3",
        "ps4" => "ps4",
        "ps5" => "ps5",
        "ps-vita" | "psvita" => "psvita",
        "psp" => "psp",
        "steam" => "steam",
        "retro" => "retro",
        "gog" => "gog",
        "epic" => "epic",
        "origin" | "ea" => "ea",
        "uplay" | "ubisoft" => "ubisoft",
        other => other,
    }
    .to_string()
}

#[derive(Deserialize)]
struct SearchGame {
    #[serde(default)]
    master_id: u64,
    title: String,
    #[serde(default)]
    total_awards: u32,
    #[serde(default)]
    platforms: Vec<SearchPlatform>,
    endpoint_awards: Option<String>,
    images: Option<SearchImages>,
}

#[derive(Deserialize)]
struct SearchPlatform {
    #[serde(default)]
    slug: String,
}

#[derive(Deserialize)]
struct SearchImages {
    m: Option<String>,
    l: Option<String>,
}

/// Slug from any exophase.com game/achievement/trophy URL.
pub fn slug_from_url(url: &str) -> Option<String> {
    let re = regex::Regex::new(r"(?i)exophase\.com/(?:game|achievement|trophy)/([a-z0-9][a-z0-9-]*)").ok()?;
    re.captures(url).map(|c| c[1].to_lowercase())
}

/// A search hit with the extra data suggestions need.
#[derive(Debug, Clone)]
pub struct ExoHit {
    pub result: SearchResult,
    /// Exophase's internal game id; lower means added earlier (a rough age signal).
    pub master_id: u64,
    /// All our platform keys the list covers (e.g. xboxseries + xboxone + windows).
    pub platforms: Vec<String>,
}

pub fn parse_search_hits(json: &str) -> Result<Vec<ExoHit>> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| anyhow!("Exophase search response unreadable ({e})"))?;
    if v["success"] != serde_json::Value::Bool(true) {
        return Err(anyhow!("Exophase search failed"));
    }
    // No matches comes back as `"games": false`.
    let list: Vec<SearchGame> = match v["games"].get("list") {
        Some(l) => serde_json::from_value(l.clone()).map_err(|e| anyhow!("Exophase search response unreadable ({e})"))?,
        None => vec![],
    };
    Ok(list
        .into_iter()
        .filter(|g| g.total_awards > 0)
        .filter_map(|g| {
            let url = g.endpoint_awards?;
            let slug = slug_from_url(&url)?;
            let platforms: Vec<String> = g.platforms.iter().map(|p| map_platform(&p.slug)).collect();
            Some(ExoHit {
                result: SearchResult {
                    source: SOURCE.into(),
                    source_ref: slug,
                    title: html_unescape(&g.title),
                    platform: platforms.first().cloned().unwrap_or_else(|| "unknown".into()),
                    achievement_count: Some(g.total_awards),
                    url: Some(url),
                    cover_url: g.images.and_then(|i| i.l.or(i.m)),
                },
                master_id: g.master_id,
                platforms,
            })
        })
        .collect())
}

#[cfg(test)]
pub fn parse_search(json: &str) -> Result<Vec<SearchResult>> {
    Ok(parse_search_hits(json)?.into_iter().map(|h| h.result).collect())
}

fn hit_cache() -> &'static http::TtlCache<Vec<ExoHit>> {
    static C: std::sync::OnceLock<http::TtlCache<Vec<ExoHit>>> = std::sync::OnceLock::new();
    C.get_or_init(|| http::TtlCache::new(std::time::Duration::from_secs(600)))
}

pub async fn search_hits(cfg: &Cfg, query: &str) -> Result<Vec<ExoHit>> {
    let key = query.trim().to_lowercase();
    if let Some(hit) = hit_cache().get(&key) {
        return Ok(hit);
    }
    let url = format!("{SEARCH_URL}?q={}&sort=added", urlencoding::encode(query.trim()));
    let (body, _) = http::get_text(
        &url,
        cfg.delay,
        &[("X-Requested-With", "XMLHttpRequest"), ("Referer", "https://www.exophase.com/games/")],
    )
    .await?;
    let hits = parse_search_hits(&body)?;
    hit_cache().put(&key, hits.clone());
    Ok(hits)
}

pub async fn search(cfg: &Cfg, query: &str) -> Result<Vec<SearchResult>> {
    Ok(search_hits(cfg, query).await?.into_iter().map(|h| h.result).collect())
}

pub fn page_url(slug: &str) -> String {
    // The site redirects /achievements/ to /trophies/ for PlayStation games.
    format!("https://www.exophase.com/game/{slug}/achievements/")
}

pub async fn fetch(cfg: &Cfg, slug: &str) -> Result<FetchedSet> {
    let slug = slug_from_url(slug).unwrap_or_else(|| slug.trim().trim_matches('/').to_lowercase());
    if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(anyhow!("'{slug}' is not an Exophase game id"));
    }
    let (html, _) = http::get_text(&page_url(&slug), cfg.delay, &[]).await?;
    parse_page(&html, &slug)
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("selector")
}

fn text_of(e: ElementRef) -> String {
    e.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn html_unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let frag = Html::parse_fragment(s);
    frag.root_element().text().collect()
}

fn tier_points(class: &str) -> Option<i64> {
    ["platinum", "gold", "silver", "bronze"].iter().zip([180, 90, 30, 15]).find_map(|(t, p)| {
        class.contains(&format!("exo-icon-trophy-{t}")).then_some(p)
    })
}

/// Use the full-size award icon instead of the 64px thumbnail.
fn large_icon(src: &str) -> String {
    src.replacen("/awards/s/", "/awards/l/", 1).replacen("/awards/m/", "/awards/l/", 1)
}

pub fn parse_page(html: &str, slug: &str) -> Result<FetchedSet> {
    let doc = Html::parse_document(html);

    let game_name = doc
        .select(&sel(".col-game-information h2 a"))
        .next()
        .map(|a| a.value().attr("title").map(str::to_string).unwrap_or_else(|| text_of(a)))
        .or_else(|| {
            doc.select(&sel("meta[property='og:title']")).next().and_then(|m| m.value().attr("content")).map(|t| {
                let t = t.split(" - ").next().unwrap_or(t);
                t.trim_end_matches(" Achievements").trim_end_matches(" Trophies").to_string()
            })
        })
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("Exophase page for '{slug}' has no game title — the page layout may have changed"))?;

    let cover_url = doc
        .select(&sel(".col-game-information a.image img"))
        .next()
        .and_then(|i| i.value().attr("src"))
        .or_else(|| doc.select(&sel("meta[property='og:image']")).next().and_then(|m| m.value().attr("content")))
        .map(str::to_string);

    // Platform from the award list class (`platform-xbox-360`), label from the header chip(s).
    let list_sel = sel("#awards ul.list-unordered-base");
    let platform_slug = doc
        .select(&list_sel)
        .flat_map(|ul| ul.value().classes())
        .find_map(|c| c.strip_prefix("platform-").map(str::to_string));
    let platform = platform_slug.as_deref().map(map_platform).unwrap_or_else(|| guess_platform_from_slug(slug));
    let labels: Vec<String> = doc
        .select(&sel(".col-game-information .inline-pf span"))
        .map(text_of)
        .filter(|s| !s.is_empty())
        .collect();
    let label = platform_label(&platform);
    let set_name = if label != platform || labels.is_empty() { label } else { labels.join(" / ") };

    let li_sel = sel("li.award");
    let title_sel = sel(".award-title a");
    let desc_sel = sel(".award-description");
    let img_sel = sel("img.award-image");
    let tier_sel = sel(".award-points i");

    let mut achievements: Vec<FetchedAchievement> = vec![];
    let mut seen = std::collections::HashSet::new();
    for ul in doc.select(&list_sel) {
        for li in ul.select(&li_sel) {
            let v = li.value();
            let Some(a) = li.select(&title_sel).next() else { continue };
            let name = text_of(a);
            let href = a.value().attr("href").unwrap_or_default();
            let mut id = href.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
            if id.is_empty() || id.contains('.') {
                id = v.attr("data-master").or(v.attr("id")).unwrap_or_default().to_string();
            }
            if id.is_empty() {
                continue;
            }
            if !seen.insert(id.clone()) {
                continue;
            }
            let description = li.select(&desc_sel).next().map(text_of).unwrap_or_default();
            let icon_url = li.select(&img_sel).next().and_then(|i| i.value().attr("src")).map(large_icon);
            let tier = li.select(&tier_sel).find_map(|i| tier_points(&i.value().classes().collect::<Vec<_>>().join(" ")));
            let points = tier.or_else(|| v.attr("data-points").and_then(|p| p.parse::<i64>().ok()).filter(|p| *p > 0));
            let rarity_pct = v.attr("data-average").and_then(|p| p.parse::<f64>().ok());
            let hidden = v.classes().any(|c| c == "secret");
            achievements.push(FetchedAchievement {
                id,
                name,
                description,
                icon_url,
                icon_locked_url: None,
                points,
                rarity_pct,
                hidden,
            });
        }
    }
    if achievements.is_empty() {
        return Err(anyhow!("Exophase lists no achievements for '{slug}'"));
    }
    Ok(FetchedSet {
        platform,
        source: SOURCE.into(),
        source_ref: slug.to_string(),
        name: set_name,
        game_name,
        cover_url,
        achievements,
    })
}

fn guess_platform_from_slug(slug: &str) -> String {
    for (suffix, p) in [
        ("-xbox-360", "xbox360"),
        ("-ps3", "ps3"),
        ("-ps4", "ps4"),
        ("-ps5", "ps5"),
        ("-steam", "steam"),
        ("-gfwl", "gfwl"),
        ("-retro", "retro"),
        ("-gog", "gog"),
        ("-epic", "epic"),
        ("-origin", "ea"),
        ("-uplay", "ubisoft"),
        ("-xbox", "xboxone"),
        ("-psn", "ps4"),
    ] {
        if slug.ends_with(suffix) || slug.contains(&format!("{suffix}-")) {
            return p.to_string();
        }
    }
    "unknown".into()
}

pub fn platform_label(p: &str) -> String {
    match p {
        "xbox360" => "Xbox 360",
        "xboxone" => "Xbox One",
        "xboxseries" => "Xbox Series",
        "gfwl" => "Games for Windows Live",
        "windows" => "Windows",
        "ps3" => "PlayStation 3",
        "ps4" => "PlayStation 4",
        "ps5" => "PlayStation 5",
        "psvita" => "PlayStation Vita",
        "psp" => "PSP",
        "steam" => "Steam",
        "retro" => "RetroAchievements",
        "gog" => "GOG",
        "epic" => "Epic Games",
        "ea" => "EA",
        "ubisoft" => "Ubisoft Connect",
        "stadia" => "Stadia",
        "android" => "Android",
        "apple-ios" => "iOS",
        "apple-mac" => "macOS",
        other => other,
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xbox360_page() {
        let s = parse_page(include_str!("fixtures/exophase_grid_xbox360.html"), "grid-xbox-360").unwrap();
        assert_eq!(s.game_name, "GRID");
        assert_eq!(s.platform, "xbox360");
        assert_eq!(s.name, "Xbox 360");
        assert_eq!(s.source_ref, "grid-xbox-360");
        assert!(s.cover_url.as_deref().unwrap().starts_with("https://m.exophase.com/xbox/games/"));
        // Base game (3 kept in the fixture) + a DLC pack list (3 kept).
        assert_eq!(s.achievements.len(), 6);
        assert_eq!(s.achievements[3].points, Some(25));
        let a = &s.achievements[0];
        assert_eq!(a.id, "11042-spin-win");
        assert_eq!(a.name, "Spin & Win");
        assert_eq!(a.description, "You spun your car 360º and still won the race");
        assert_eq!(a.points, Some(10));
        assert_eq!(a.rarity_pct, Some(51.52));
        assert!(!a.hidden);
        assert!(a.icon_url.as_deref().unwrap().starts_with("https://m.exophase.com/xbox/awards/l/68e38b.png"));
    }

    #[test]
    fn parses_ps3_trophies_with_tiers_secret_and_dlc() {
        let s = parse_page(include_str!("fixtures/exophase_grid2_ps3.html"), "grid-2-ps3").unwrap();
        assert_eq!(s.game_name, "GRID 2");
        assert_eq!(s.platform, "ps3");
        assert_eq!(s.name, "PlayStation 3");
        let plat = &s.achievements[0];
        assert_eq!(plat.id, "62979-every-trophy-counts");
        assert_eq!(plat.points, Some(180));
        let secret = s.achievements.iter().find(|a| a.hidden).expect("a secret trophy");
        assert_eq!(secret.name, "Here's My Number, Call Me Maybe?");
        assert_eq!(secret.points, Some(15));
        // DLC list on the same page is included.
        assert!(s.achievements.iter().any(|a| a.name == "Spa Time"));
        let ids: std::collections::HashSet<_> = s.achievements.iter().map(|a| &a.id).collect();
        assert_eq!(ids.len(), s.achievements.len());
    }

    #[test]
    fn parses_search_json() {
        let r = parse_search(include_str!("fixtures/exophase_search_grid.json")).unwrap();
        let x360 = r.iter().find(|r| r.source_ref == "grid-xbox-360").unwrap();
        assert_eq!(x360.title, "GRID");
        assert_eq!(x360.platform, "xbox360");
        assert_eq!(x360.achievement_count, Some(54));
        assert!(r.iter().any(|r| r.source_ref == "grid-psn" && r.platform == "ps4"));
        assert!(r.iter().any(|r| r.source_ref == "grid-2-ps3" && r.platform == "ps3"));
        assert!(r.iter().any(|r| r.source_ref == "gridz-keeper-xbox" && r.platform == "xboxseries"));
        assert!(r.iter().any(|r| r.source_ref == "grid-legends-deluxe-edition-origin" && r.platform == "ea"));
        // Games without awards (Nintendo) are dropped.
        assert!(!r.iter().any(|r| r.source_ref == "grid-mania-nintendo"));
        let hits = parse_search_hits(include_str!("fixtures/exophase_search_grid.json")).unwrap();
        let keeper = hits.iter().find(|h| h.result.source_ref == "gridz-keeper-xbox").unwrap();
        assert_eq!(keeper.platforms, ["xboxseries", "xboxone"]);
        assert_eq!(hits.iter().find(|h| h.result.source_ref == "grid-xbox-360").unwrap().master_id, 1422);
    }

    #[test]
    fn empty_search_is_not_an_error() {
        assert!(parse_search(r#"{"success":true,"games":false}"#).unwrap().is_empty());
    }

    #[test]
    fn slugs_from_urls() {
        assert_eq!(slug_from_url("https://www.exophase.com/game/grid-xbox-360/achievements/").as_deref(), Some("grid-xbox-360"));
        assert_eq!(slug_from_url("exophase.com/game/grid-2-ps3/trophies").as_deref(), Some("grid-2-ps3"));
        assert_eq!(slug_from_url("https://www.exophase.com/achievement/grid-xbox-360/11042-spin-win").as_deref(), Some("grid-xbox-360"));
        assert_eq!(slug_from_url("https://example.com/game/x"), None);
    }
}
