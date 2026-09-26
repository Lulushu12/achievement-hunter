//! Game discovery. Each launcher/runner is a `Runner`; add new ones to `registry()`.
pub mod heroic;
pub mod lutris;
pub mod steam;
pub mod wine;

use crate::models::DiscoveredGame;
use crate::settings::Settings;
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub trait Runner: Send + Sync {
    fn id(&self) -> &'static str;
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.runners.get(self.id()).copied().unwrap_or(true)
    }
    fn scan(&self, s: &Settings) -> Vec<DiscoveredGame>;
    /// Wine prefixes (directories containing drive_c) this runner knows about.
    fn prefixes(&self, _s: &Settings) -> Vec<PathBuf> {
        vec![]
    }
}

pub fn registry() -> Vec<Box<dyn Runner>> {
    vec![
        Box::new(steam::Steam),
        Box::new(lutris::Lutris),
        Box::new(heroic::Heroic),
        Box::new(wine::Wine),
        Box::new(crate::detect::steam_emu::EmuRunner),
    ]
}

#[derive(Debug, Clone, Default)]
pub struct RunnerSummary {
    pub id: String,
    pub enabled: bool,
    pub games: usize,
    pub prefixes: usize,
}

/// Runs every enabled runner. Results are deduplicated by key (first wins).
pub fn scan_all(s: &Settings) -> (Vec<DiscoveredGame>, Vec<RunnerSummary>) {
    let mut out: Vec<DiscoveredGame> = vec![];
    let mut keys = HashSet::new();
    let mut summary = vec![];
    for r in registry() {
        let enabled = r.enabled(s);
        let mut sum = RunnerSummary { id: r.id().into(), enabled, ..Default::default() };
        if enabled {
            for g in r.scan(s) {
                if keys.insert(g.key.clone()) {
                    sum.games += 1;
                    out.push(g);
                }
            }
            sum.prefixes = r.prefixes(s).len();
        }
        summary.push(sum);
    }
    (out, summary)
}

/// All prefixes from all enabled runners, deduplicated, only real prefixes (containing drive_c).
pub fn all_prefixes(s: &Settings) -> Vec<PathBuf> {
    let mut all = vec![];
    for r in registry() {
        if r.enabled(s) {
            all.extend(r.prefixes(s));
        }
    }
    all.extend(s.detection.extra_prefixes.iter().map(|p| expand_home(p)));
    dedupe(all.into_iter().filter(|p| is_prefix(p)))
}

// ------------------------------------------------------------------ helpers

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if p == "~" => home(),
        None => PathBuf::from(p),
    }
}

pub fn is_prefix(p: &Path) -> bool {
    p.join("drive_c").is_dir()
}

pub fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn dedupe(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    paths.into_iter().map(|p| canon(&p)).filter(|p| seen.insert(p.clone())).collect()
}

pub fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// "fifa-22-1784292802" -> "Fifa 22"
pub fn humanize(stem: &str) -> String {
    static TS: OnceLock<Regex> = OnceLock::new();
    let ts = TS.get_or_init(|| Regex::new(r"-\d{6,}$").unwrap());
    let base = ts.replace(stem, "");
    base.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn junk_file() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?i)(unins|setup|install|redist|dxwebsetup|dotnet|crash|reporter|prereq|easyanticheat|eac_|battleye|beservice|updater|uploader|cleanup|touchup|uninstall|helper|diagnos|benchmark|dxsetup|cefprocess|webhelper)",
        )
        .unwrap()
    })
}

fn junk_dir() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)(redist|directx|installer|prereq|dotnet|vcredist|easyanticheat|battleye|support|__overlay|openplanet|_commonredist|shadercache)")
            .unwrap()
    })
}

/// Windows executables in `dir` (depth <= 2), junk filtered; falls back to native ELF binaries at
/// the top level for Linux-native games.
pub fn exe_names_in(dir: &Path) -> Vec<String> {
    const CAP: usize = 16;
    let mut out: Vec<String> = vec![];
    let mut queue = vec![(dir.to_path_buf(), 0usize)];
    let mut visited = 0;
    while let Some((d, depth)) = queue.pop() {
        visited += 1;
        if visited > 200 || out.len() >= CAP {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut subdirs = vec![];
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 2 && !junk_dir().is_match(&name) {
                    subdirs.push(e.path());
                }
            } else if name.to_ascii_lowercase().ends_with(".exe")
                && !junk_file().is_match(&name)
                && !out.iter().any(|x| x.eq_ignore_ascii_case(&name))
            {
                out.push(name);
            }
        }
        subdirs.sort();
        queue.extend(subdirs.into_iter().rev().map(|p| (p, depth + 1)));
    }
    out.truncate(CAP);
    if out.is_empty() {
        out = native_executables(dir);
    }
    out
}

fn native_executables(dir: &Path) -> Vec<String> {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(md) = e.metadata() else { continue };
        if !md.is_file() || md.permissions().mode() & 0o111 == 0 || name.contains(".so") || junk_file().is_match(&name) {
            continue;
        }
        let mut magic = [0u8; 4];
        if std::fs::File::open(e.path()).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == b"\x7fELF" {
            out.push(name);
        }
        if out.len() >= 8 {
            break;
        }
    }
    out.sort();
    out
}

/// Steam appid recorded next to a game's executable (Goldberg/gbe setups ship one).
pub fn appid_near(dir: &Path) -> Option<u32> {
    for f in ["steam_appid.txt", "steam_settings/steam_appid.txt"] {
        if let Ok(t) = std::fs::read_to_string(dir.join(f)) {
            if let Ok(id) = t.trim_matches(|c: char| c.is_whitespace() || c == '\0').parse::<u32>() {
                if id > 0 {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// The Wine user directory name inside a prefix ("steamuser", $USER, …), skipping Public.
pub fn wine_user(prefix: &Path) -> Option<String> {
    let users = prefix.join("drive_c").join("users");
    let me = std::env::var("USER").ok();
    if let Some(me) = &me {
        if users.join(me).is_dir() {
            return Some(me.clone());
        }
    }
    if users.join("steamuser").is_dir() {
        return Some("steamuser".into());
    }
    let mut names: Vec<String> = std::fs::read_dir(&users)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.eq_ignore_ascii_case("public"))
        .collect();
    names.sort();
    names.into_iter().next()
}

/// All real (non-Public) user dirs inside a prefix, deduplicated through symlinks.
pub fn wine_user_dirs(prefix: &Path) -> Vec<PathBuf> {
    let users = prefix.join("drive_c").join("users");
    let Ok(rd) = std::fs::read_dir(&users) else { return vec![] };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().eq_ignore_ascii_case("public"))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dedupe(dirs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanize_stems() {
        assert_eq!(humanize("fifa-22-1784292802"), "Fifa 22");
        assert_eq!(humanize("grid"), "Grid");
    }

    /// Prints what every runner finds on this machine: `cargo test scan_print -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn scan_print() {
        let s = Settings::default();
        let (games, summary) = scan_all(&s);
        for g in &games {
            println!(
                "{:<28} {:<34} appid={:<8} ach={} exe={:?}\n      install={:?}\n      prefix={:?}",
                g.key, g.name, g.steam_appid.map(|a| a.to_string()).unwrap_or("-".into()),
                g.has_local_achievements, g.exe_names, g.install_path, g.prefix_path
            );
        }
        println!("{summary:?}");
        println!("prefixes: {:?}", all_prefixes(&s));
    }
}
