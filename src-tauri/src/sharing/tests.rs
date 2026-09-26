use super::friends::{match_game, match_set, normalize_name};
use super::profile::{self, ProfileGame, ProfilePayload, ProfileSet};
use super::{identity, images, packs};
use crate::db::{self, Db};
use crate::models::{AchievementSet, Game};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use ed25519_dalek::SigningKey;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ah-sharing-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn sample_payload(k: &SigningKey) -> ProfilePayload {
    ProfilePayload {
        format: profile::FORMAT.into(),
        public_key: identity::public_hex(k),
        name: "Ana".into(),
        exported_at: "2026-09-01T10:00:00Z".into(),
        games: vec![ProfileGame {
            game_id: "grid".into(),
            name: "GRID".into(),
            steam_appid: Some(12750),
            sets: vec![ProfileSet {
                key: "steam".into(),
                platform: "steam".into(),
                source: "steam_community".into(),
                source_ref: Some("12750".into()),
                name: "Steam".into(),
                total: 10,
                unlocked: vec![("ACH_WIN".into(), "2026-08-01T12:00:00Z".into())],
            }],
        }],
    }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDRfake";

#[test]
fn sign_verify_round_trip() {
    let k = key(7);
    let file = profile::sign(&k, sample_payload(&k));
    let text = serde_json::to_string_pretty(&file).unwrap();
    let parsed = profile::parse_and_verify(text.as_bytes()).unwrap();
    assert_eq!(parsed.payload, sample_payload(&k));
    assert!(text.trim_start().starts_with("{\n  \"format\""));
}

#[test]
fn tampered_profile_rejected() {
    let k = key(7);
    let text = serde_json::to_string(&profile::sign(&k, sample_payload(&k))).unwrap();
    let tampered = text.replace("ACH_WIN", "ACH_ALL");
    assert!(profile::parse_and_verify(tampered.as_bytes()).unwrap_err().to_string().contains("signature"));

    // Someone else's key claiming the payload.
    let other = key(9);
    let mut forged = profile::sign(&other, sample_payload(&k));
    forged.payload.public_key = identity::public_hex(&k);
    let forged = serde_json::to_string(&forged).unwrap();
    assert!(profile::parse_and_verify(forged.as_bytes()).is_err());

    // Correctly signed but invalid content still rejected.
    let mut bad = sample_payload(&k);
    bad.name = "evil\u{7}".into();
    let bad = serde_json::to_string(&profile::sign(&k, bad)).unwrap();
    assert!(profile::parse_and_verify(bad.as_bytes()).is_err());
}

#[test]
fn identity_file_created_once_with_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("identity");
    let a = identity::load_or_create(&dir).unwrap();
    let b = identity::load_or_create(&dir).unwrap();
    assert_eq!(a.to_bytes(), b.to_bytes());
    let mode = std::fs::metadata(dir.join(identity::KEY_FILE)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let fp = identity::fingerprint_hex(&identity::public_hex(&a));
    assert_eq!(fp.len(), 14);
    assert!(fp.chars().all(|c| c == '-' || c.is_ascii_digit() || c.is_ascii_uppercase()));
    std::fs::write(dir.join(identity::KEY_FILE), "garbage").unwrap();
    assert!(identity::load_or_create(&dir).is_err());
}

#[test]
fn legacy_pack_parses() {
    let v = serde_json::json!({
        "game": "Halo 2",
        "game_id": "halo_2",
        "achievements": [
            { "id": "cairo_station", "name": "Cairo Station", "description": "Complete Cairo Station" },
            { "id": "cairo_station", "name": "Dup", "description": "" },
            { "id": "legend", "name": "Legend" }
        ]
    });
    assert!(packs::is_pack(&v));
    let mut msgs = vec![];
    let p = packs::parse(v, &mut msgs).unwrap();
    assert_eq!(p.game.id, "halo_2");
    assert_eq!(p.game.name, "Halo 2");
    assert_eq!(p.sets.len(), 1);
    assert_eq!(p.sets[0].key, "custom");
    assert_eq!(p.sets[0].platform, "custom");
    assert_eq!(p.sets[0].achievements.len(), 2);
    assert_eq!(msgs.len(), 1);
}

#[test]
fn bundled_example_is_a_valid_pack() {
    let dir = db::Paths::bundled_dir("achievements");
    let mut found = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(e.path()).unwrap()).unwrap();
        let mut msgs = vec![];
        let p = packs::parse(v, &mut msgs).unwrap();
        assert!(msgs.is_empty(), "{msgs:?}");
        assert!(!p.sets[0].achievements.is_empty());
        found += 1;
    }
    assert_eq!(found, 1);
}

#[test]
fn pack_normalization_rejects_hostile_ids() {
    let v = serde_json::json!({
        "format": packs::FORMAT,
        "game": { "id": "../../etc/passwd", "name": "Evil Game", "exeNames": ["ok.exe", "../x.exe"] },
        "sets": [{ "key": "a/b", "name": "S", "platform": "Steam", "source": "../x", "achievements": [] }],
        "rules": "not an object"
    });
    let mut msgs = vec![];
    let p = packs::parse(v, &mut msgs).unwrap();
    assert!(super::valid_id(&p.game.id));
    assert_eq!(p.game.exe_names, vec!["ok.exe".to_string()]);
    assert!(super::valid_id(&p.sets[0].key));
    assert_eq!(p.sets[0].platform, "steam");
    assert!(super::valid_id(p.sets[0].source.as_deref().unwrap()));
    assert!(p.rules.is_none());
    assert!(packs::parse(serde_json::json!({ "format": "achievement-hunter/pack@9", "game": {} }), &mut msgs).is_err());
}

#[test]
fn data_uri_decoding() {
    let uri = format!("data:image/png;base64,{}", B64.encode(PNG));
    let (ext, bytes) = images::decode_data_uri(&uri).unwrap();
    assert_eq!((ext, bytes.as_slice()), ("png", PNG));
    // Declared type must match the content.
    assert!(images::decode_data_uri(&format!("data:image/gif;base64,{}", B64.encode(PNG))).is_err());
    assert!(images::decode_data_uri("data:image/svg+xml;base64,PHN2Zz4=").is_err());
    assert!(images::decode_data_uri("data:text/html;base64,PGh0bWw+").is_err());
    assert!(images::decode_data_uri("data:image/png,rawtext").is_err());

    let dir = temp_dir("images");
    let stored = images::sanitize(&dir, &uri).unwrap().unwrap();
    assert!(stored.starts_with(dir.to_str().unwrap()) && stored.ends_with(".png"));
    assert_eq!(std::fs::read(&stored).unwrap(), PNG);
    // Our own cache file may be referenced; arbitrary local files may not.
    assert!(images::sanitize(&dir, &stored).unwrap().is_some());
    assert!(images::sanitize(&dir, "/etc/passwd").is_err());
    assert!(images::sanitize(&dir, &format!("{}/../../etc/passwd", dir.display())).is_err());
    assert!(images::sanitize(&dir, "file:///etc/passwd").is_err());
    assert_eq!(images::sanitize(&dir, "https://x.org/a.png").unwrap().as_deref(), Some("https://x.org/a.png"));
    // Export embeds local files back into data URIs.
    assert_eq!(images::embed(&stored).as_deref(), Some(uri.as_str()));
}

fn game(id: &str, name: &str, appid: Option<u32>) -> Game {
    Game { id: id.into(), name: name.into(), steam_appid: appid, ..Default::default() }
}

fn set(game_id: &str, key: &str, platform: &str, source_ref: Option<&str>) -> AchievementSet {
    AchievementSet {
        id: db::set_id(game_id, key),
        game_id: game_id.into(),
        set_key: key.into(),
        name: key.into(),
        platform: platform.into(),
        source: "exophase".into(),
        source_ref: source_ref.map(Into::into),
        fetched_at: None,
        is_primary: false,
    }
}

fn pset(key: &str, platform: &str, source_ref: Option<&str>) -> ProfileSet {
    ProfileSet {
        key: key.into(),
        platform: platform.into(),
        source: "exophase".into(),
        source_ref: source_ref.map(Into::into),
        name: key.into(),
        total: 1,
        unlocked: vec![],
    }
}

#[test]
fn friend_matching() {
    let theirs = vec![
        ProfileGame { game_id: "grid_2".into(), name: "Race Driver: GRID".into(), steam_appid: Some(12750), sets: vec![pset("steam", "steam", Some("12750"))] },
        ProfileGame {
            game_id: "fable".into(),
            name: "Fable TLC".into(),
            steam_appid: None,
            sets: vec![pset("x360", "xbox360", Some("fable-xbox-360")), pset("custom", "custom", None)],
        },
        ProfileGame { game_id: "halo".into(), name: "HALO 2!".into(), steam_appid: None, sets: vec![pset("custom", "custom", None)] },
    ];

    // By Steam appid, despite different names/ids.
    let g = game("grid", "GRID", Some(12750));
    assert_eq!(match_game(&g, &[], &theirs).unwrap().game_id, "grid_2");

    // By (platform, sourceRef).
    let g = game("fable_the_lost_chapters", "Fable: The Lost Chapters", None);
    let sets = vec![set(&g.id, "xbox360", "xbox360", Some("fable-xbox-360")), set(&g.id, "custom", "custom", None)];
    let m = match_game(&g, &sets, &theirs).unwrap();
    assert_eq!(m.game_id, "fable");
    assert_eq!(match_set(&sets[0], m).unwrap().key, "x360");
    assert_eq!(match_set(&sets[1], m).unwrap().key, "custom");
    // Same ref on a different platform is not a match.
    assert!(match_set(&set(&g.id, "ps3", "ps3", Some("fable-xbox-360")), m).is_none());

    // By normalized name.
    assert_eq!(normalize_name("Halo 2!"), "halo2");
    let g = game("halo_2", "Halo 2", None);
    assert_eq!(match_game(&g, &[], &theirs).unwrap().game_id, "halo");

    assert!(match_game(&game("doom", "DOOM", Some(1)), &[], &theirs).is_none());
}

#[test]
fn pack_apply_keeps_user_fields_and_unlocks() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with(|c| {
        db::insert_game(c, &Game { cover: Some("/my/cover.png".into()), notes: "mine".into(), favorite: true, ..game("halo_2", "Halo 2 (mine)", None) })?;
        Ok(())
    })
    .unwrap();
    let v = serde_json::json!({
        "format": packs::FORMAT,
        "game": { "id": "halo_2", "name": "Halo 2", "cover": "https://x.org/c.png", "exeNames": ["halo2.exe"] },
        "sets": [{ "key": "custom", "name": "Custom", "platform": "custom",
                   "achievements": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }] }]
    });
    let mut msgs = vec![];
    let pack = packs::parse(v, &mut msgs).unwrap();
    let applied = db.with_tx(|c| packs::apply_to_db(c, &pack)).unwrap();
    assert!(!applied.game_created);
    assert_eq!(applied.game_id, "halo_2");
    db.with(|c| db::insert_unlock(c, "halo_2:custom", "a", "2026-01-01T00:00:00Z", "manual")).unwrap();

    // Reload with a changed list: unlock survives, user fields untouched, exe names filled.
    let mut pack2 = pack.clone();
    pack2.sets[0].achievements.pop();
    db.with_tx(|c| packs::apply_to_db(c, &pack2)).unwrap();
    db.with(|c| {
        let g = db::get_game(c, "halo_2")?.unwrap();
        assert_eq!(g.name, "Halo 2 (mine)");
        assert_eq!(g.cover.as_deref(), Some("/my/cover.png"));
        assert!(g.favorite && g.notes == "mine");
        assert_eq!(g.exe_names, vec!["halo2.exe".to_string()]);
        let achs = db::achievements_for_set(c, "halo_2:custom")?;
        assert_eq!(achs.len(), 1);
        assert!(achs[0].unlocked_at.is_some());
        let s = db::get_set(c, "halo_2:custom")?.unwrap();
        assert_eq!(s.source, "pack");

        // Profile snapshot includes the unlock and skips hidden games.
        let p = profile::build(c, "00", "me")?;
        assert_eq!(p.games.len(), 1);
        assert_eq!(p.games[0].sets[0].unlocked.len(), 1);
        c.execute("UPDATE games SET hidden = 1", [])?;
        assert!(profile::build(c, "00", "me")?.games.is_empty());
        Ok(())
    })
    .unwrap();
}
