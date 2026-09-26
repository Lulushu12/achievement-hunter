//! Heroic Games Launcher (Epic via legendary, GOG, sideloaded apps). Best effort.
use super::{exe_names_in, expand_home, home, humanize, path_str, Runner};
use crate::models::DiscoveredGame;
use crate::settings::Settings;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Heroic;

fn roots() -> Vec<PathBuf> {
    let h = home();
    [h.join(".config/heroic"), h.join(".var/app/com.heroicgameslauncher.hgl/config/heroic")]
        .into_iter()
        .filter(|p| p.is_dir())
        .collect()
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// appName -> wine prefix from GamesConfig/<appName>.json
fn prefixes_by_app(root: &Path) -> HashMap<String, PathBuf> {
    let mut out = HashMap::new();
    let Ok(rd) = std::fs::read_dir(root.join("GamesConfig")) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(v) = read_json(&p) else { continue };
        let Some(obj) = v.as_object() else { continue };
        for (app, cfg) in obj {
            if let Some(pfx) = cfg.get("winePrefix").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                out.insert(app.clone(), expand_home(pfx));
            }
        }
    }
    out
}

fn gog_titles(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for f in ["store_cache/gog_library.json", "gog_store/library.json"] {
        let Some(v) = read_json(&root.join(f)) else { continue };
        let games = v.get("games").and_then(Value::as_array).cloned().unwrap_or_default();
        for g in games {
            if let (Some(id), Some(t)) = (g.get("app_name").and_then(Value::as_str), g.get("title").and_then(Value::as_str)) {
                out.insert(id.to_string(), t.to_string());
            }
        }
    }
    out
}

struct Entry {
    app: String,
    title: String,
    install: Option<PathBuf>,
    exe: Option<String>,
}

fn entries(root: &Path) -> Vec<Entry> {
    let mut out = vec![];
    if let Some(v) = read_json(&root.join("legendaryConfig/legendary/installed.json")) {
        for (app, g) in v.as_object().into_iter().flatten() {
            if g.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            out.push(Entry {
                app: app.clone(),
                title: g.get("title").and_then(Value::as_str).unwrap_or(app).to_string(),
                install: g.get("install_path").and_then(Value::as_str).map(PathBuf::from),
                exe: g.get("executable").and_then(Value::as_str).map(String::from),
            });
        }
    }
    let titles = gog_titles(root);
    if let Some(v) = read_json(&root.join("gog_store/installed.json")) {
        for g in v.get("installed").and_then(Value::as_array).into_iter().flatten() {
            let Some(app) = g.get("appName").and_then(Value::as_str) else { continue };
            if g.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let install = g.get("install_path").and_then(Value::as_str).map(PathBuf::from);
            let title = titles.get(app).cloned().unwrap_or_else(|| {
                install
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| humanize(&n.to_string_lossy()))
                    .unwrap_or_else(|| app.to_string())
            });
            out.push(Entry { app: app.into(), title, install, exe: None });
        }
    }
    if let Some(v) = read_json(&root.join("sideload_apps/library.json")) {
        for g in v.get("games").and_then(Value::as_array).into_iter().flatten() {
            let Some(app) = g.get("app_name").and_then(Value::as_str) else { continue };
            let exe = g.pointer("/install/executable").and_then(Value::as_str).map(String::from);
            let install = g
                .get("folder_name")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .or_else(|| exe.as_deref().and_then(|e| Path::new(e).parent().map(Path::to_path_buf)));
            out.push(Entry {
                app: app.into(),
                title: g.get("title").and_then(Value::as_str).unwrap_or(app).to_string(),
                install,
                exe,
            });
        }
    }
    out
}

impl Runner for Heroic {
    fn id(&self) -> &'static str {
        "heroic"
    }

    fn scan(&self, _s: &Settings) -> Vec<DiscoveredGame> {
        let mut out = vec![];
        for root in roots() {
            let pfx = prefixes_by_app(&root);
            for e in entries(&root) {
                let exe_names = match e.exe.as_deref().and_then(|x| Path::new(x).file_name()) {
                    Some(n) => vec![n.to_string_lossy().into_owned()],
                    None => e.install.as_deref().map(exe_names_in).unwrap_or_default(),
                };
                let appid = e.install.as_deref().and_then(super::appid_near);
                let prefix = pfx.get(&e.app).cloned();
                let has_ach = match (appid, &prefix) {
                    (Some(a), Some(p)) => crate::detect::steam_emu::prefix_has_app(p, a),
                    _ => false,
                };
                out.push(DiscoveredGame {
                    key: format!("heroic:{}", e.app),
                    runner: "heroic".into(),
                    external_id: e.app.clone(),
                    name: e.title,
                    steam_appid: appid,
                    exe_names,
                    install_path: e.install.map(|p| path_str(&p)),
                    prefix_path: prefix.map(|p| path_str(&p)),
                    game_id: None,
                    dismissed: false,
                    has_local_achievements: has_ach,
                });
            }
        }
        out
    }

    fn prefixes(&self, _s: &Settings) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = roots().iter().flat_map(|r| prefixes_by_app(r).into_values()).collect();
        let default = home().join("Games/Heroic/Prefixes");
        if let Ok(rd) = std::fs::read_dir(default) {
            out.extend(rd.flatten().map(|e| e.path()));
        }
        out
    }
}
