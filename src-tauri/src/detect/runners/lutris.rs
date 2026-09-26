use super::{appid_near, exe_names_in, expand_home, home, humanize, is_prefix, path_str, Runner};
use crate::models::DiscoveredGame;
use crate::settings::Settings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Lutris;

#[derive(Debug, Default, Clone)]
struct PgaRow {
    name: Option<String>,
    runner: Option<String>,
    installed: Option<bool>,
    directory: Option<String>,
    service: Option<String>,
    service_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LutrisGame {
    pub configpath: String,
    pub name: String,
    pub runner: Option<String>,
    pub exe: Option<PathBuf>,
    pub prefix: Option<PathBuf>,
    pub steam_appid: Option<u32>,
}

impl Runner for Lutris {
    fn id(&self) -> &'static str {
        "lutris"
    }

    fn scan(&self, _s: &Settings) -> Vec<DiscoveredGame> {
        games()
            .into_iter()
            .filter(|g| g.runner.as_deref() != Some("steam"))
            .map(|g| {
                let install = g.exe.as_ref().and_then(|e| e.parent()).map(Path::to_path_buf);
                let mut exe_names: Vec<String> = g
                    .exe
                    .as_ref()
                    .and_then(|e| e.file_name())
                    .map(|n| vec![n.to_string_lossy().into_owned()])
                    .unwrap_or_default();
                if exe_names.is_empty() {
                    if let Some(i) = &install {
                        exe_names = exe_names_in(i);
                    }
                }
                let appid = g.steam_appid.or_else(|| install.as_deref().and_then(appid_near));
                let has_ach = match (appid, &g.prefix) {
                    (Some(a), Some(p)) => crate::detect::steam_emu::prefix_has_app(p, a),
                    _ => false,
                };
                DiscoveredGame {
                    key: format!("lutris:{}", g.configpath),
                    runner: "lutris".into(),
                    external_id: g.configpath.clone(),
                    name: g.name.clone(),
                    steam_appid: appid,
                    exe_names,
                    install_path: install.map(|p| path_str(&p)),
                    prefix_path: g.prefix.as_ref().map(|p| path_str(p)),
                    game_id: None,
                    dismissed: false,
                    has_local_achievements: has_ach,
                }
            })
            .collect()
    }

    fn prefixes(&self, _s: &Settings) -> Vec<PathBuf> {
        games().into_iter().filter_map(|g| g.prefix).collect()
    }
}

fn config_dirs() -> Vec<PathBuf> {
    let h = home();
    vec![
        h.join(".config/lutris/games"),
        h.join(".local/share/lutris/games"),
        h.join(".var/app/net.lutris.Lutris/config/lutris/games"),
        h.join(".var/app/net.lutris.Lutris/data/lutris/games"),
    ]
}

fn pga_paths() -> Vec<PathBuf> {
    let h = home();
    vec![h.join(".local/share/lutris/pga.db"), h.join(".var/app/net.lutris.Lutris/data/lutris/pga.db")]
}

fn read_pga() -> HashMap<String, PgaRow> {
    let mut out = HashMap::new();
    for p in pga_paths() {
        if !p.is_file() {
            continue;
        }
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let Ok(c) = rusqlite::Connection::open_with_flags(&p, flags) else { continue };
        let _ = c.busy_timeout(std::time::Duration::from_millis(500));
        let Ok(mut stmt) = c.prepare("SELECT * FROM games") else { continue };
        let cols: Vec<String> = stmt.column_names().into_iter().map(String::from).collect();
        let idx = |n: &str| cols.iter().position(|c| c == n);
        let (i_name, i_runner, i_cfg, i_inst, i_dir, i_svc, i_sid) = (
            idx("name"), idx("runner"), idx("configpath"), idx("installed"), idx("directory"), idx("service"), idx("service_id"),
        );
        let Ok(mut rows) = stmt.query([]) else { continue };
        while let Ok(Some(r)) = rows.next() {
            let get = |i: Option<usize>| -> Option<String> {
                let i = i?;
                match r.get_ref(i).ok()? {
                    rusqlite::types::ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
                    rusqlite::types::ValueRef::Integer(n) => Some(n.to_string()),
                    _ => None,
                }
                .filter(|s| !s.is_empty())
            };
            let Some(cfg) = get(i_cfg) else { continue };
            out.entry(cfg).or_insert(PgaRow {
                name: get(i_name),
                runner: get(i_runner),
                installed: get(i_inst).map(|v| v != "0"),
                directory: get(i_dir),
                service: get(i_svc),
                service_id: get(i_sid),
            });
        }
    }
    out
}

pub fn games() -> Vec<LutrisGame> {
    let pga = read_pga();
    let mut out: Vec<LutrisGame> = vec![];
    for dir in config_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "yml" || x == "yaml"))
            .collect();
        files.sort();
        for f in files {
            let stem = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if out.iter().any(|g| g.configpath == stem) {
                continue;
            }
            let row = pga.get(&stem).cloned().unwrap_or_default();
            if row.installed == Some(false) {
                continue;
            }
            let Ok(txt) = std::fs::read_to_string(&f) else { continue };
            let y = parse_yaml(&txt);
            let base_dir = y
                .get("game.working_dir")
                .map(|d| expand_home(d))
                .or_else(|| row.directory.as_deref().map(expand_home));
            let exe = y
                .get("game.exe")
                .or_else(|| y.get("game.main_file"))
                .map(|e| resolve(e, base_dir.as_deref()));
            let runner = row.runner.clone().or_else(|| guess_runner(&y));
            let mut prefix = y.get("game.prefix").map(|p| resolve(p, base_dir.as_deref()));
            if prefix.is_none() && runner.as_deref() == Some("wine") {
                prefix = Some(home().join(".wine")).filter(|p| is_prefix(p));
            }
            let steam_appid = match (row.service.as_deref(), &row.service_id) {
                (Some("steam"), Some(id)) => id.parse().ok(),
                _ => y.get("game.appid").and_then(|a| a.parse().ok()),
            };
            out.push(LutrisGame {
                name: row.name.clone().unwrap_or_else(|| humanize(&stem)),
                configpath: stem,
                runner,
                exe,
                prefix,
                steam_appid,
            });
        }
    }
    out
}

fn guess_runner(y: &HashMap<String, String>) -> Option<String> {
    ["wine", "linux", "steam", "dosbox", "scummvm"]
        .iter()
        .find(|r| y.keys().any(|k| k.starts_with(&format!("{r}."))))
        .map(|s| s.to_string())
}

fn resolve(p: &str, base: Option<&Path>) -> PathBuf {
    let pb = expand_home(p);
    match base {
        Some(b) if pb.is_relative() => b.join(pb),
        _ => pb,
    }
}

// ------------------------------------------------------------------ minimal YAML

/// Flattens the simple YAML Lutris writes into dotted keys ("game.exe" -> value).
/// Supports block maps, inline `{ a: b, c: d }` maps, quoted scalars and comments. Lists are skipped.
pub fn parse_yaml(src: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut stack: Vec<(usize, String)> = vec![];
    for raw in src.lines() {
        let line = strip_comment(raw);
        if line.trim().is_empty() || line.trim_start().starts_with('-') || line.trim() == "---" {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let Some((k, v)) = split_kv(line.trim()) else { continue };
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let prefix: Vec<&str> = stack.iter().map(|(_, k)| k.as_str()).collect();
        let full = if prefix.is_empty() { k.clone() } else { format!("{}.{}", prefix.join("."), k) };
        let v = v.trim();
        if v.is_empty() {
            stack.push((indent, k));
        } else if v.starts_with('{') && v.ends_with('}') {
            for part in split_top(&v[1..v.len() - 1]) {
                if let Some((ik, iv)) = split_kv(part.trim()) {
                    out.insert(format!("{full}.{ik}"), unquote(iv.trim()));
                }
            }
        } else {
            out.insert(full, unquote(v));
        }
    }
    out
}

fn strip_comment(line: &str) -> &str {
    let (mut sq, mut dq) = (false, false);
    let b = line.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'\'' if !dq => sq = !sq,
            b'"' if !sq => dq = !dq,
            b'#' if !sq && !dq && (i == 0 || b[i - 1].is_ascii_whitespace()) => return &line[..i],
            _ => {}
        }
    }
    line
}

fn split_kv(s: &str) -> Option<(String, &str)> {
    let (sq, dq) = (s.starts_with('\''), s.starts_with('"'));
    let key_end = if sq || dq {
        let q = if sq { '\'' } else { '"' };
        s[1..].find(q).map(|i| i + 2)?
    } else {
        0
    };
    let rel = s[key_end..].find(": ").map(|i| i + key_end).or_else(|| s.ends_with(':').then(|| s.len() - 1))?;
    let key = unquote(s[..rel].trim());
    Some((key, &s[rel + 1..]))
}

fn split_top(s: &str) -> Vec<&str> {
    let mut parts = vec![];
    let (mut depth, mut sq, mut dq, mut start) = (0i32, false, false, 0);
    for (i, c) in s.char_indices() {
        match c {
            '\'' if !dq => sq = !sq,
            '"' if !sq => dq = !dq,
            '{' | '[' if !sq && !dq => depth += 1,
            '}' | ']' if !sq && !dq => depth -= 1,
            ',' if !sq && !dq && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut out = String::new();
        let mut it = inner.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                match it.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(o) => out.push(o),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    v.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_block_and_inline() {
        let y = parse_yaml(
            "game:\n  args: gamescope -f --\n  exe: /home/radu/Downloads/Race Driver - GRID/GRID.exe\n  prefix: '/home/radu/.wine'\nsystem:\n  env:\n    DXVK_ASYNC: '1'\nwine:\n  version: ge-proton # comment\n",
        );
        assert_eq!(y["game.exe"], "/home/radu/Downloads/Race Driver - GRID/GRID.exe");
        assert_eq!(y["game.prefix"], "/home/radu/.wine");
        assert_eq!(y["system.env.DXVK_ASYNC"], "1");
        assert_eq!(y["wine.version"], "ge-proton");
        let y = parse_yaml("game: { args: gamescope -f --, exe: \"/a b/GRID.exe\", prefix: /home/radu/.wine }\nwine: { version: ge-proton }");
        assert_eq!(y["game.exe"], "/a b/GRID.exe");
        assert_eq!(y["game.prefix"], "/home/radu/.wine");
        assert_eq!(y["wine.version"], "ge-proton");
    }
}
