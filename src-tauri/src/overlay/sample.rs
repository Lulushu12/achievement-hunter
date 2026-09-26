//! Fake data for test toasts (mirrors `src/overlay/sample.ts`).
use crate::models::{Achievement, OverlayInfo, UnlockEvent};

fn icon(from: &str, to: &str, glyph: &str) -> String {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{from}"/><stop offset="1" stop-color="{to}"/></linearGradient></defs><rect width="64" height="64" rx="10" fill="url(#g)"/><text x="32" y="43" font-size="30" text-anchor="middle" font-family="sans-serif" font-weight="700" fill="#fff">{glyph}</text></svg>"##
    );
    format!("data:image/svg+xml;utf8,{}", urlencoding::encode(&svg))
}

pub fn event(kind: &str) -> UnlockEvent {
    let (id, name, desc, points, rarity, tier, from, to, glyph) = match kind {
        "rare" => ("le_mans", "Endurance Legend", "Win a 24-hour endurance race without pitting for repairs.", 30, 7.8, "rare", "#1e88e5", "#0d2c54", "★"),
        "ultra_rare" => ("flawless", "Flawless Season", "Win every race of a Pro season without using a flashback.", 100, 1.2, "ultra_rare", "#ffb300", "#6d3b00", "♛"),
        "completion" => ("world_champion", "World Champion", "Finish the career mode as season champion.", 50, 9.4, "rare", "#b0bec5", "#37474f", "♚"),
        _ => ("pole_position", "Pole Position", "Start a race from the front of the grid.", 10, 63.5, "common", "#43a047", "#1b3d1f", "1"),
    };
    let completion = kind == "completion";
    let total = 50;
    UnlockEvent {
        game_id: "sample".into(),
        game_name: "GRID".into(),
        game_cover: None,
        set_id: "sample:xbox360".into(),
        set_name: "Xbox 360".into(),
        platform: "xbox360".into(),
        achievement: Achievement {
            set_id: "sample:xbox360".into(),
            id: id.into(),
            name: name.into(),
            description: desc.into(),
            icon: Some(icon(from, to, glyph)),
            icon_locked: None,
            points: Some(points),
            rarity_pct: Some(rarity),
            hidden: false,
            sort_order: 0,
            custom: false,
            unlocked_at: Some(chrono::Utc::now().to_rfc3339()),
            unlock_source: Some("test".into()),
        },
        rarity_tier: tier.into(),
        unlocked_count: if completion { total } else { 23 },
        total_count: total,
        is_completion: completion,
        is_test: true,
    }
}

pub fn info() -> OverlayInfo {
    OverlayInfo { title: "Tracking achievements".into(), body: "GRID — 23 / 50 unlocked".into(), icon: None }
}
