use super::{canon, dedupe, exe_names_in, expand_home, home, path_str, Runner};
use crate::detect::kv::{self, Kv};
use crate::models::DiscoveredGame;
use crate::settings::Settings;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub struct Steam;

impl Runner for Steam {
    fn id(&self) -> &'static str {
        "steam"
    }

    fn scan(&self, s: &Settings) -> Vec<DiscoveredGame> {
        let libs = library_dirs(s);
        let stats = stats_dirs(s);
        let mut seen = HashSet::new();
        let mut out = vec![];
        for m in manifests_in(&libs) {
            if is_tool(m.appid, &m.name, &m.installdir) || !seen.insert(m.appid) {
                continue;
            }
            let install = m.install_path();
            if !install.is_dir() {
                continue;
            }
            let prefix = libs
                .iter()
                .map(|l| l.join("steamapps/compatdata").join(m.appid.to_string()).join("pfx"))
                .find(|p| p.is_dir());
            // Some re-releases run under another appid's stats (e.g. CS:GO legacy -> 730).
            let stats_appid = super::appid_near(&install)
                .filter(|&a| a != m.appid && (has_user_stats(&stats, a) || has_schema(&stats, a)))
                .unwrap_or(m.appid);
            out.push(DiscoveredGame {
                key: format!("steam:{}", m.appid),
                runner: "steam".into(),
                external_id: m.appid.to_string(),
                name: m.name.clone(),
                steam_appid: Some(stats_appid),
                exe_names: exe_names_in(&install),
                install_path: Some(path_str(&install)),
                prefix_path: prefix.map(|p| path_str(&p)),
                game_id: None,
                dismissed: false,
                has_local_achievements: has_user_stats(&stats, stats_appid),
            });
        }
        out
    }

    fn prefixes(&self, s: &Settings) -> Vec<PathBuf> {
        let mut out = vec![];
        for lib in library_dirs(s) {
            if let Ok(rd) = std::fs::read_dir(lib.join("steamapps/compatdata")) {
                out.extend(rd.flatten().map(|e| e.path().join("pfx")).filter(|p| p.is_dir()));
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct Manifest {
    pub appid: u32,
    pub name: String,
    pub installdir: String,
    pub library: PathBuf,
}

impl Manifest {
    pub fn install_path(&self) -> PathBuf {
        self.library.join("steamapps/common").join(&self.installdir)
    }
}

pub fn is_tool(appid: u32, name: &str, installdir: &str) -> bool {
    const TOOL_APPIDS: &[u32] = &[228980, 1070560, 1391110, 1628350, 4183110, 1493710, 2180100, 1826330, 1161040, 1887720, 2348590, 2805730, 3658110];
    let n = name.to_ascii_lowercase();
    TOOL_APPIDS.contains(&appid)
        || n.starts_with("proton")
        || n.starts_with("steam linux runtime")
        || n.starts_with("steamworks common redistributables")
        || n.starts_with("steamvr")
        || installdir.eq_ignore_ascii_case("Steamworks Shared")
        || installdir.starts_with("SteamLinuxRuntime")
}

/// Steam client installations (dirs with steamapps/ or appcache/).
pub fn client_roots(s: &Settings) -> Vec<PathBuf> {
    let h = home();
    let mut cands = vec![
        h.join(".local/share/Steam"),
        h.join(".steam/steam"),
        h.join(".steam/root"),
        h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        h.join(".var/app/com.valvesoftware.Steam/data/Steam"),
    ];
    cands.extend(s.detection.extra_steam_roots.iter().map(|p| normalize_root(&expand_home(p))));
    dedupe(cands.into_iter().filter(|p| p.join("steamapps").is_dir() || p.join("appcache").is_dir()))
}

fn normalize_root(p: &Path) -> PathBuf {
    if p.file_name().is_some_and(|n| n == "steamapps") {
        p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.to_path_buf())
    } else {
        p.to_path_buf()
    }
}

/// Every Steam library folder (the ones containing `steamapps/`).
pub fn library_dirs(s: &Settings) -> Vec<PathBuf> {
    let mut libs = vec![];
    for root in client_roots(s) {
        libs.push(root.clone());
        for f in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let Ok(txt) = std::fs::read_to_string(root.join(f)) else { continue };
            let doc = kv::parse_text(&txt);
            let Some(lf) = doc.get("libraryfolders") else { continue };
            for (_, v) in lf.entries() {
                let p = match v {
                    Kv::Map(_) => v.str_at("path"),
                    other => other.as_str().filter(|s| s.starts_with('/')),
                };
                if let Some(p) = p {
                    libs.push(PathBuf::from(p));
                }
            }
        }
    }
    for p in &s.detection.extra_steam_roots {
        libs.push(normalize_root(&expand_home(p)));
    }
    dedupe(libs.into_iter().filter(|p| p.join("steamapps").is_dir()))
}

pub fn stats_dirs(s: &Settings) -> Vec<PathBuf> {
    dedupe(client_roots(s).into_iter().map(|r| r.join("appcache/stats")).filter(|p| p.is_dir()))
}

pub fn manifests_in(libs: &[PathBuf]) -> Vec<Manifest> {
    let mut out = vec![];
    for lib in libs {
        let Ok(rd) = std::fs::read_dir(lib.join("steamapps")) else { continue };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                n.starts_with("appmanifest_") && n.ends_with(".acf")
            })
            .collect();
        files.sort();
        for f in files {
            if let Some(m) = read_manifest(&f, lib) {
                out.push(m);
            }
        }
    }
    out
}

fn read_manifest(f: &Path, lib: &Path) -> Option<Manifest> {
    let txt = std::fs::read_to_string(f).ok()?;
    let doc = kv::parse_text(&txt);
    let st = doc.get("AppState")?;
    Some(Manifest {
        appid: st.get("appid")?.as_i64()? as u32,
        name: st.str_at("name").unwrap_or_default(),
        installdir: st.str_at("installdir").unwrap_or_default(),
        library: canon(lib),
    })
}

pub fn manifest_name(s: &Settings, appid: u32) -> Option<String> {
    let libs = library_dirs(s);
    for lib in &libs {
        let f = lib.join(format!("steamapps/appmanifest_{appid}.acf"));
        if let Some(m) = read_manifest(&f, lib) {
            if !m.name.is_empty() {
                return Some(m.name);
            }
        }
    }
    None
}

/// `UserGameStats_<account>_<appid>.bin` files for an appid.
pub fn user_stats_files(stats_dirs: &[PathBuf], appid: u32) -> Vec<PathBuf> {
    let suffix = format!("_{appid}.bin");
    let mut out = vec![];
    for d in stats_dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("UserGameStats_") && !n.starts_with("UserGameStatsSchema_") && n.ends_with(&suffix) {
                // Guard against "_1730.bin" matching appid 730: the account id sits between.
                if n.trim_start_matches("UserGameStats_").trim_end_matches(&suffix).chars().all(|c| c.is_ascii_digit()) {
                    out.push(e.path());
                }
            }
        }
    }
    out
}

pub fn has_user_stats(stats_dirs: &[PathBuf], appid: u32) -> bool {
    !user_stats_files(stats_dirs, appid).is_empty()
}

pub fn schema_file(stats_dirs: &[PathBuf], appid: u32) -> Option<PathBuf> {
    stats_dirs.iter().map(|d| d.join(format!("UserGameStatsSchema_{appid}.bin"))).find(|p| p.is_file())
}

fn has_schema(stats_dirs: &[PathBuf], appid: u32) -> bool {
    schema_file(stats_dirs, appid).is_some()
}
