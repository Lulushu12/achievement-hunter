//! RetroAchievements Web API (needs the user's username + web API key).
use super::http;
use super::Cfg;
use crate::models::*;
use anyhow::{anyhow, Result};
use serde_json::Value;

pub const SOURCE: &str = "retroachievements";
const MEDIA: &str = "https://media.retroachievements.org";

pub fn id_from(q: &str) -> Option<u32> {
    let re = regex::Regex::new(r"(?i)retroachievements\.org/game/(\d+)").ok()?;
    re.captures(q).and_then(|c| c[1].parse().ok())
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn media(path: &str) -> Option<String> {
    let p = path.trim();
    if p.is_empty() || p.ends_with("/000001.png") {
        None
    } else if p.starts_with("http") {
        Some(p.to_string())
    } else {
        Some(format!("{MEDIA}/{}", p.trim_start_matches('/')))
    }
}

pub fn parse_extended(json: &str, game_id: u32) -> Result<FetchedSet> {
    let v: Value = serde_json::from_str(json).map_err(|e| anyhow!("RetroAchievements response unreadable ({e})"))?;
    let title = v["Title"].as_str().filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("RetroAchievements has no game with id {game_id}"))?;
    let players = num(&v["NumDistinctPlayers"])
        .or_else(|| num(&v["NumDistinctPlayersCasual"]))
        .filter(|p| *p > 0.0);

    // "Achievements" is an object keyed by id, or an empty array when the set has none.
    let mut list: Vec<(i64, i64, FetchedAchievement)> = vec![];
    let entries: Vec<&Value> = match &v["Achievements"] {
        Value::Object(m) => m.values().collect(),
        Value::Array(a) => a.iter().collect(),
        _ => vec![],
    };
    for a in entries {
        let Some(id) = num(&a["ID"]).map(|n| n as i64) else { continue };
        let badge = a["BadgeName"].as_str().map(str::to_string).or_else(|| num(&a["BadgeName"]).map(|n| format!("{:05}", n as i64)));
        let awarded = num(&a["NumAwarded"]);
        let order = num(&a["DisplayOrder"]).map(|n| n as i64).unwrap_or(0);
        list.push((
            order,
            id,
            FetchedAchievement {
                id: id.to_string(),
                name: a["Title"].as_str().unwrap_or_default().to_string(),
                description: a["Description"].as_str().unwrap_or_default().to_string(),
                icon_url: badge.as_ref().map(|b| format!("{MEDIA}/Badge/{b}.png")),
                icon_locked_url: badge.as_ref().map(|b| format!("{MEDIA}/Badge/{b}_lock.png")),
                points: num(&a["Points"]).map(|n| n as i64),
                rarity_pct: match (awarded, players) {
                    (Some(n), Some(p)) => Some(((n / p * 100.0) * 100.0).round() / 100.0),
                    _ => None,
                },
                hidden: false,
            },
        ));
    }
    if list.is_empty() {
        return Err(anyhow!("RetroAchievements has no achievements for \"{title}\""));
    }
    list.sort_by_key(|(order, id, _)| (*order, *id));
    let console = v["ConsoleName"].as_str().filter(|c| !c.is_empty()).unwrap_or("RetroAchievements").to_string();
    Ok(FetchedSet {
        platform: "retro".into(),
        source: SOURCE.into(),
        source_ref: game_id.to_string(),
        name: console,
        game_name: title.to_string(),
        cover_url: v["ImageBoxArt"].as_str().and_then(media).or_else(|| v["ImageIcon"].as_str().and_then(media)),
        achievements: list.into_iter().map(|(_, _, a)| a).collect(),
    })
}

pub async fn fetch(cfg: &Cfg, game_id: u32) -> Result<FetchedSet> {
    if cfg.ra_api_key.trim().is_empty() {
        return Err(anyhow!("RetroAchievements needs your web API key (Settings → Sources)"));
    }
    let mut url = format!(
        "https://retroachievements.org/API/API_GetGameExtended.php?i={game_id}&y={}",
        urlencoding::encode(cfg.ra_api_key.trim())
    );
    if !cfg.ra_username.trim().is_empty() {
        url.push_str(&format!("&z={}", urlencoding::encode(cfg.ra_username.trim())));
    }
    let (body, _) = http::get_text(&url, cfg.delay, &[]).await?;
    parse_extended(&body, game_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_game_extended() {
        let s = parse_extended(include_str!("fixtures/ra_game_extended.json"), 1).unwrap();
        assert_eq!(s.game_name, "Sonic the Hedgehog");
        assert_eq!(s.name, "Genesis/Mega Drive");
        assert_eq!(s.platform, "retro");
        assert_eq!(s.cover_url.as_deref(), Some("https://media.retroachievements.org/Images/051872.png"));
        let ids: Vec<_> = s.achievements.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["2", "9", "10"]);
        let a = &s.achievements[0];
        assert_eq!(a.points, Some(1));
        assert_eq!(a.rarity_pct, Some(50.0));
        assert_eq!(a.icon_url.as_deref(), Some("https://media.retroachievements.org/Badge/250337.png"));
        assert_eq!(a.icon_locked_url.as_deref(), Some("https://media.retroachievements.org/Badge/250337_lock.png"));
        assert_eq!(s.achievements[2].points, Some(25));
        assert_eq!(s.achievements[2].rarity_pct, Some(0.0));
    }

    #[test]
    fn ids_from_urls() {
        assert_eq!(id_from("https://retroachievements.org/game/1"), Some(1));
        assert_eq!(id_from("retroachievements.org/game/12345/hashes"), Some(12345));
        assert_eq!(id_from("1"), None);
    }

    #[test]
    fn empty_set_is_an_error() {
        let json = r#"{"Title":"Nothing","ConsoleName":"NES","Achievements":[]}"#;
        assert!(parse_extended(json, 5).is_err());
    }
}
