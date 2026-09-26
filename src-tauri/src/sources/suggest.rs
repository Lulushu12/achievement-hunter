//! List suggestions and cover lookup for games that have no achievement list yet.
use super::{exophase, steam, Cfg};
use crate::models::*;
use crate::settings::Sources;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub result: SearchResult,
    /// 0..1. 1.0 only for an exact (normalized) title match that is the single best candidate.
    pub confidence: f32,
    pub reason: String,
}

/// Title key for matching: case, ™®©, punctuation and the word "the" are ignored; & == and.
pub fn norm_title(s: &str) -> String {
    s.to_lowercase()
        .replace('&', " and ")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|w| *w != "the")
        .collect::<Vec<_>>()
        .join(" ")
}

/// PC first: steam > gfwl > windows > PC stores > xbox360 > xbox one/series > ps3 > ps4 > ps5 > others.
pub fn platform_rank(p: &str) -> u32 {
    match p {
        "steam" => 0,
        "gfwl" => 1,
        "windows" => 2,
        "ubisoft" | "ea" | "gog" | "epic" => 3,
        "xbox360" => 4,
        "xboxone" | "xboxseries" => 5,
        "ps3" => 6,
        "ps4" => 7,
        "ps5" => 8,
        "psvita" | "psp" => 9,
        "retro" => 10,
        p if is_mobile(p) => 30,
        _ => 20,
    }
}

fn is_mobile(p: &str) -> bool {
    p == "android" || p.starts_with("apple")
}

/// The install folder's name when it is a more specific form of the game name
/// (e.g. "Race Driver - GRID" for "GRID"); None when it adds nothing or is unrelated.
pub fn folder_hint(game: &Game) -> Option<String> {
    let path = game.install_path.as_deref()?.trim_end_matches(['/', '\\']);
    let folder = path.rsplit(['/', '\\']).next()?.trim();
    let (f, n) = (norm_title(folder), norm_title(&game.name));
    if f.is_empty() || n.is_empty() || f == n {
        return None;
    }
    let words: Vec<&str> = f.split(' ').collect();
    n.split(' ').all(|w| words.contains(&w)).then(|| folder.to_string())
}

#[derive(Debug, Clone)]
struct Cand {
    result: SearchResult,
    exact: bool,
    /// Title similarity 0..1 (1 for exact).
    sim: f64,
    count: u32,
    /// Exophase master id (lower = older); Steam store entries have none.
    age: Option<u64>,
    rank: u32,
    mobile: bool,
}

fn label(p: &str) -> String {
    exophase::platform_label(p)
}

fn similarity(titles: &[String], title: &str) -> (bool, f64) {
    let t = norm_title(title);
    let mut best = 0.0f64;
    for h in titles {
        if *h == t {
            return (true, 1.0);
        }
        best = best.max(strsim::normalized_levenshtein(h, &t));
    }
    (false, best)
}

fn exo_cand(hit: exophase::ExoHit, titles: &[String]) -> Cand {
    let (exact, sim) = similarity(titles, &hit.result.title);
    let rank = hit.platforms.iter().map(|p| platform_rank(p)).min().unwrap_or(20);
    let mobile = !hit.platforms.is_empty() && hit.platforms.iter().all(|p| is_mobile(p));
    Cand { count: hit.result.achievement_count.unwrap_or(0), result: hit.result, exact, sim, age: Some(hit.master_id), rank, mobile }
}

fn steam_result(appid: u32, title: &str, count: usize, cover: Option<String>) -> SearchResult {
    SearchResult {
        source: steam::SOURCE.into(),
        source_ref: appid.to_string(),
        title: title.to_string(),
        platform: "steam".into(),
        achievement_count: Some(count as u32),
        url: Some(format!("https://store.steampowered.com/app/{appid}/")),
        cover_url: cover,
    }
}

/// Group exact candidates into "probably the same game" families by achievement count:
/// ports of one game have near-identical counts, different games sharing a title usually don't.
fn families(mut exact: Vec<Cand>) -> Vec<Vec<Cand>> {
    exact.sort_by(|a, b| b.count.cmp(&a.count));
    let mut out: Vec<Vec<Cand>> = vec![];
    for c in exact {
        match out.last_mut() {
            Some(f) if c.count as f64 >= f[0].count as f64 * 0.8 => f.push(c),
            _ => out.push(vec![c]),
        }
    }
    out
}

fn by_platform(v: &mut [Cand]) {
    v.sort_by(|a, b| {
        a.rank.cmp(&b.rank).then((a.result.source != steam::SOURCE).cmp(&(b.result.source != steam::SOURCE)))
    });
}

/// Rank candidates. `pinned` is a list known to belong to this game (its own Steam list).
fn rank(cands: Vec<Cand>, folder: Option<&str>, name: &str, pinned: Option<Cand>) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = vec![];
    let has_pinned = pinned.is_some();
    if let Some(p) = pinned {
        out.push(Suggestion {
            reason: format!("Steam lists {} achievements for this app", p.count),
            result: p.result,
            confidence: 1.0,
        });
    }

    let (exact, fuzzy): (Vec<Cand>, Vec<Cand>) = cands.into_iter().partition(|c| c.exact);
    let (mobile, exact): (Vec<Cand>, Vec<Cand>) = exact.into_iter().partition(|c| c.mobile);
    let mut fams = families(exact);
    for f in &mut fams {
        by_platform(f);
    }
    let ambiguous = fams.len() > 1;
    let folder_norm = folder.map(norm_title);

    // Pick the family that is most likely this game.
    let mut why_family = String::new();
    if ambiguous {
        let folder_exact = folder_norm
            .as_ref()
            .and_then(|f| fams.iter().position(|fam| fam.iter().any(|c| norm_title(&c.result.title) == *f)));
        let chosen = if let Some(i) = folder_exact {
            why_family = format!("matches the install folder \"{}\"", folder.unwrap_or_default());
            i
        } else if let Some(folder) = folder {
            // A longer folder title that no current listing uses points to the original release.
            why_family = format!("several games are called \"{name}\"; the install folder \"{folder}\" suggests the original release");
            (0..fams.len()).min_by_key(|&i| fams[i].iter().filter_map(|c| c.age).min().unwrap_or(u64::MAX)).unwrap_or(0)
        } else {
            why_family = format!("several different games are called \"{name}\"; PC version preferred");
            (0..fams.len()).min_by_key(|&i| fams[i][0].rank).unwrap_or(0)
        };
        let f = fams.remove(chosen);
        fams.insert(0, f);
    }

    for (fi, fam) in fams.into_iter().enumerate() {
        for (ci, c) in fam.into_iter().enumerate() {
            let (confidence, reason) = match (ambiguous, fi, ci) {
                _ if has_pinned => (0.5, format!("Same title on {}", label(&c.result.platform))),
                (false, 0, 0) => (1.0, format!("Exact title match on {}", label(&c.result.platform))),
                (false, _, _) => (0.85, format!("Same game on {}", label(&c.result.platform))),
                (true, 0, 0) => (0.7, format!("Exact title match — {why_family}")),
                (true, 0, _) => (0.6, format!("Same game on {}", label(&c.result.platform))),
                (true, _, _) => (0.4, format!("Different game with the same title ({} achievements)", c.count)),
            };
            out.push(Suggestion { result: c.result, confidence, reason });
        }
    }
    for c in mobile {
        out.push(Suggestion { reason: format!("Mobile version on {}", label(&c.result.platform)), result: c.result, confidence: 0.3 });
    }
    let mut fuzzy: Vec<Cand> = fuzzy.into_iter().filter(|c| c.sim >= 0.6 && !c.mobile).collect();
    fuzzy.sort_by(|a, b| b.sim.partial_cmp(&a.sim).unwrap_or(std::cmp::Ordering::Equal).then(a.rank.cmp(&b.rank)));
    for c in fuzzy {
        out.push(Suggestion {
            reason: format!("Similar title ({:.0}% match)", c.sim * 100.0),
            confidence: (c.sim * 0.6) as f32,
            result: c.result,
        });
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert((s.result.source.clone(), s.result.source_ref.clone())));
    out.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(10);
    out
}

async fn exo_hits(cfg: &Cfg, s: &Sources, queries: &[String]) -> Vec<exophase::ExoHit> {
    let mut out = vec![];
    if !s.exophase {
        return out;
    }
    for q in queries {
        if let Ok(h) = exophase::search_hits(cfg, q).await {
            out.extend(h);
        }
    }
    out
}

/// Exact Steam store matches for the titles, with their achievement counts (0 = none).
async fn steam_exact(cfg: &Cfg, s: &Sources, queries: &[String], titles: &[String]) -> Vec<(SearchResult, usize)> {
    let mut out: Vec<(SearchResult, usize)> = vec![];
    if !s.steam {
        return out;
    }
    for q in queries {
        let Ok(results) = steam::search(cfg, q).await else { continue };
        for r in results.into_iter().filter(|r| titles.contains(&norm_title(&r.title))).take(2) {
            if out.iter().any(|(o, _)| o.source_ref == r.source_ref) {
                continue;
            }
            let Ok(appid) = r.source_ref.parse::<u32>() else { continue };
            let count = steam::achievement_count(cfg, appid).await.unwrap_or(0);
            out.push((r, count));
        }
    }
    out
}

/// Search queries: trademark symbols make both sites' searches miss ("eFootball™" finds nothing).
fn dedupe(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for x in v {
        let x: String = x.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect::<String>().trim().to_string();
        if !x.trim().is_empty() && !out.iter().any(|o| norm_title(o) == norm_title(&x)) {
            out.push(x);
        }
    }
    out
}

/// Suggestions, plus (for covers) exact Steam matches that have no achievements.
async fn analyze(cfg: &Cfg, s: &Sources, game: &Game, for_cover: bool) -> Result<Vec<Suggestion>> {
    let folder = folder_hint(game);

    if let Some(appid) = game.steam_appid {
        let (count, art) = tokio::join!(steam::achievement_count(cfg, appid), steam::store_app(cfg, appid));
        let art = art.unwrap_or_default();
        let store_name = art.name.clone().unwrap_or_else(|| game.name.clone());
        let queries = dedupe(vec![store_name.clone(), game.name.clone()]);
        let titles: Vec<String> = queries.iter().map(|q| norm_title(q)).collect();
        let count = count.unwrap_or(0);
        let pinned = (count > 0).then(|| Cand {
            result: steam_result(appid, &store_name, count, art.portrait.clone().or(art.header.clone())),
            exact: true,
            sim: 1.0,
            count: count as u32,
            age: None,
            rank: 0,
            mobile: false,
        });
        let cands: Vec<Cand> = exo_hits(cfg, s, &queries)
            .await
            .into_iter()
            .map(|h| exo_cand(h, &titles))
            .filter(|c| !(pinned.is_some() && c.result.platform == "steam"))
            .collect();
        return Ok(rank(cands, folder.as_deref(), &store_name, pinned));
    }

    let queries = dedupe([Some(game.name.clone()), folder.clone()].into_iter().flatten().collect());
    let titles: Vec<String> = queries.iter().map(|q| norm_title(q)).collect();
    let (steam_hits, exo) = tokio::join!(steam_exact(cfg, s, &queries, &titles), exo_hits(cfg, s, &queries));
    let mut cands: Vec<Cand> = exo.into_iter().map(|h| exo_cand(h, &titles)).collect();
    let steam_listed = steam_hits.iter().any(|(_, n)| *n > 0);
    if steam_listed {
        // The Steam store entry is the same list as Exophase's Steam mirror; keep the direct one.
        cands.retain(|c| !(c.exact && c.result.platform == "steam"));
    }
    for (r, n) in steam_hits {
        if n == 0 && !for_cover {
            continue;
        }
        let (exact, sim) = similarity(&titles, &r.title);
        cands.push(Cand {
            result: SearchResult { achievement_count: Some(n as u32), ..r },
            exact,
            sim,
            count: n as u32,
            age: None,
            rank: 0,
            mobile: false,
        });
    }
    Ok(rank(cands, folder.as_deref(), &game.name, None))
}

pub async fn suggest(cfg: &Cfg, s: &Sources, game: &Game) -> Result<Vec<Suggestion>> {
    let mut v = analyze(cfg, s, game, false).await?;
    v.retain(|x| x.result.achievement_count.unwrap_or(0) > 0);
    Ok(v)
}

/// Remote cover URLs to try, best first. Only confident title matches are used for games
/// without a Steam appid.
pub async fn cover_candidates(cfg: &Cfg, s: &Sources, game: &Game) -> Result<Vec<String>> {
    let mut out = vec![];
    if let Some(c) = game.cover.as_deref().filter(|c| super::images::is_remote(c)) {
        out.push(c.to_string());
    }
    if let Some(appid) = game.steam_appid {
        out.extend(steam::cover_candidates(cfg, appid).await);
        return Ok(out);
    }
    let best = analyze(cfg, s, game, true).await?.into_iter().next().filter(|b| b.confidence >= 0.7);
    if let Some(b) = best {
        if b.result.source == steam::SOURCE {
            if let Ok(appid) = b.result.source_ref.parse() {
                out.extend(steam::cover_candidates(cfg, appid).await);
            }
        } else if let Some(c) = b.result.cover_url {
            out.push(c);
        }
    }
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exo(slug: &str, title: &str, platform: &str, count: u32, age: u64) -> Cand {
        Cand {
            result: SearchResult {
                source: "exophase".into(),
                source_ref: slug.into(),
                title: title.into(),
                platform: platform.into(),
                achievement_count: Some(count),
                url: None,
                cover_url: None,
            },
            exact: norm_title(title) == "grid",
            sim: if norm_title(title) == "grid" { 1.0 } else { 0.5 },
            count,
            age: Some(age),
            rank: platform_rank(platform),
            mobile: is_mobile(platform),
        }
    }

    #[test]
    fn normalizes_titles() {
        assert_eq!(norm_title("eFootball™"), norm_title("eFootball"));
        assert_eq!(norm_title("The Witcher®: Enhanced Edition"), "witcher enhanced edition");
        assert_eq!(norm_title("Tom Clancy's H.A.W.X"), "tom clancy s h a w x");
        assert_eq!(norm_title("Race Driver - GRID"), "race driver grid");
        assert_eq!(dedupe(vec!["eFootball™".into(), "eFootball".into()]), ["eFootball"]);
    }

    #[test]
    fn folder_hints() {
        let mut g = Game { name: "GRID".into(), install_path: Some("/games/Race Driver - GRID/".into()), ..Default::default() };
        assert_eq!(folder_hint(&g).as_deref(), Some("Race Driver - GRID"));
        g.install_path = Some("/games/grid".into());
        assert_eq!(folder_hint(&g), None);
        g.install_path = Some("C:\\Games\\drive_c".into());
        assert_eq!(folder_hint(&g), None);
    }

    #[test]
    fn ambiguous_title_uses_folder_hint_for_original_release() {
        let cands = vec![
            exo("grid-steam", "GRID", "steam", 38, 190172),
            exo("grid-xbox", "GRID", "xboxone", 38, 329177),
            exo("grid-psn", "GRID", "ps4", 39, 331327),
            exo("grid-xbox-360", "GRID", "xbox360", 54, 1422),
            exo("grid-2-xbox", "GRID 2", "xbox360", 60, 4941),
        ];
        let with_folder = rank(cands.clone(), Some("Race Driver - GRID"), "GRID", None);
        assert_eq!(with_folder[0].result.source_ref, "grid-xbox-360");
        assert!(with_folder[0].confidence < 1.0);
        let without = rank(cands, None, "GRID", None);
        assert_eq!(without[0].result.source_ref, "grid-steam");
        assert!(without[0].confidence < 1.0);
    }

    #[test]
    fn single_family_is_confident_and_pc_first() {
        let mut a = exo("fifa-22-psn", "GRID", "ps4", 38, 5);
        let mut b = exo("fifa-22-xbox", "GRID", "xboxone", 37, 6);
        let mut c = exo("fifa-22-origin", "GRID", "ea", 37, 7);
        for x in [&mut a, &mut b, &mut c] {
            x.age = Some(1);
        }
        let r = rank(vec![a, b, c], None, "GRID", None);
        assert_eq!(r[0].result.source_ref, "fifa-22-origin");
        assert_eq!(r[0].confidence, 1.0);
        assert!(r[1].confidence < 1.0);
    }
}
