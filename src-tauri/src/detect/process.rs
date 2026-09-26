//! Cheap /proc polling to know which library game is running.
use crate::models::Game;
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// What identifies a library game's processes.
#[derive(Default)]
pub struct Matcher {
    by_exe: HashMap<String, Vec<String>>,
    by_comm: HashMap<String, Vec<String>>,
    by_appid: HashMap<u32, String>,
    installs: Vec<(String, String)>,
}

fn basename(arg: &str) -> &str {
    arg.rsplit(['/', '\\']).next().unwrap_or(arg)
}

impl Matcher {
    /// `appid_links`: extra appid -> game id links (e.g. discovered "steam:<appid>" entries).
    pub fn new(games: &[Game], appid_links: &[(u32, String)]) -> Self {
        let mut m = Matcher::default();
        for g in games {
            for exe in &g.exe_names {
                let e = exe.trim().to_lowercase();
                if e.is_empty() {
                    continue;
                }
                let comm: String = e.chars().take(15).collect();
                m.by_comm.entry(comm).or_default().push(g.id.clone());
                m.by_exe.entry(e).or_default().push(g.id.clone());
            }
            if let Some(a) = g.steam_appid {
                m.by_appid.entry(a).or_insert_with(|| g.id.clone());
            }
            if let Some(i) = g.install_path.as_deref().filter(|i| i.len() > 1) {
                m.installs.push((i.trim_end_matches('/').to_lowercase(), g.id.clone()));
            }
        }
        for (a, gid) in appid_links {
            m.by_appid.insert(*a, gid.clone());
        }
        m
    }

    pub fn is_empty(&self) -> bool {
        self.by_exe.is_empty() && self.by_appid.is_empty()
    }

    fn pick(&self, cands: &[String], args: &[String]) -> Option<String> {
        if cands.len() <= 1 {
            return cands.first().cloned();
        }
        // Ambiguous exe name: prefer the game whose install path appears in the command line.
        for a in args {
            let unix = unix_path(a);
            if let Some((_, gid)) = self.installs.iter().find(|(i, g)| cands.contains(g) && unix.starts_with(i.as_str())) {
                return Some(gid.clone());
            }
        }
        cands.first().cloned()
    }

    fn looks_like_game(&self, args: &[String]) -> bool {
        args.iter().any(|a| {
            let l = a.to_lowercase();
            l.ends_with(".exe") || {
                let u = unix_path(a);
                self.installs.iter().any(|(i, _)| u.starts_with(i.as_str()))
            }
        })
    }

    /// Classify one process. `environ` is only read when the command line looks like a game.
    pub fn classify(&self, comm: &str, args: &[String], environ: impl FnOnce() -> Option<Vec<u8>>) -> Option<String> {
        for a in args {
            let b = basename(a).to_lowercase();
            if let Some(c) = self.by_exe.get(&b) {
                return self.pick(c, args);
            }
        }
        if let Some(c) = self.by_comm.get(&comm.to_lowercase()) {
            return self.pick(c, args);
        }
        if !self.by_appid.is_empty() && self.looks_like_game(args) {
            let env = environ()?;
            for kv in env.split(|&b| b == 0) {
                let s = String::from_utf8_lossy(kv);
                let v = s.strip_prefix("SteamAppId=").or_else(|| s.strip_prefix("STEAM_COMPAT_APP_ID="));
                if let Some(a) = v.and_then(|v| v.trim().parse::<u32>().ok()).filter(|a| *a > 0) {
                    if let Some(g) = self.by_appid.get(&a) {
                        return Some(g.clone());
                    }
                }
            }
        }
        None
    }
}

/// "Z:\home\radu\x" / "C:\..." -> lowercase unix-ish path for prefix comparisons.
fn unix_path(a: &str) -> String {
    let s = a.replace('\\', "/");
    let s = if s.len() > 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].eq_ignore_ascii_case(&b'z') { s[2..].to_string() } else { s };
    s.to_lowercase()
}

#[derive(Default)]
pub struct Scanner {
    cache: HashMap<u32, (String, Option<String>)>,
    uid: Option<u32>,
    me: u32,
}

impl Scanner {
    pub fn new() -> Self {
        Scanner {
            cache: HashMap::new(),
            uid: std::fs::metadata("/proc/self").ok().map(|m| m.uid()),
            me: std::process::id(),
        }
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// game id -> lowest matching pid.
    pub fn scan(&mut self, m: &Matcher) -> HashMap<String, u32> {
        let mut found: HashMap<String, u32> = HashMap::new();
        let mut alive = HashSet::new();
        let Ok(rd) = std::fs::read_dir("/proc") else { return found };
        for e in rd.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
            if pid == self.me {
                continue;
            }
            let dir = e.path();
            let Ok(comm) = std::fs::read_to_string(dir.join("comm")) else { continue };
            let comm = comm.trim_end().to_string();
            alive.insert(pid);
            let game = match self.cache.get(&pid) {
                Some((c, g)) if *c == comm => g.clone(),
                _ => {
                    let g = self.inspect(&dir, &comm, m);
                    self.cache.insert(pid, (comm, g.clone()));
                    g
                }
            };
            if let Some(g) = game {
                let e = found.entry(g).or_insert(pid);
                *e = (*e).min(pid);
            }
        }
        self.cache.retain(|p, _| alive.contains(p));
        found
    }

    fn inspect(&self, dir: &Path, comm: &str, m: &Matcher) -> Option<String> {
        if let Some(uid) = self.uid {
            if std::fs::metadata(dir).map(|md| md.uid()).ok() != Some(uid) {
                return None;
            }
        }
        let raw = std::fs::read(dir.join("cmdline")).ok()?;
        if raw.is_empty() {
            return None;
        }
        let args: Vec<String> =
            raw.split(|&b| b == 0).filter(|a| !a.is_empty()).take(64).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
        m.classify(comm, &args, || std::fs::read(dir.join("environ")).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn games() -> Vec<Game> {
        vec![
            Game {
                id: "grid".into(),
                exe_names: vec!["GRID.exe".into()],
                install_path: Some("/home/radu/Downloads/Race Driver - GRID".into()),
                ..Default::default()
            },
            Game { id: "csgo".into(), steam_appid: Some(730), exe_names: vec!["csgo_linux64".into()], ..Default::default() },
            Game { id: "tm".into(), steam_appid: Some(2225070), ..Default::default() },
        ]
    }

    #[test]
    fn matches_wine_paths_comm_and_env() {
        let m = Matcher::new(&games(), &[(4465480, "csgo".into())]);
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(m.classify("GRID.exe", &args(&["Z:\\home\\radu\\Downloads\\Race Driver - GRID\\GRID.exe"]), || None).as_deref(), Some("grid"));
        assert_eq!(m.classify("x", &args(&["C:\\Games\\grid.EXE", "-fullscreen"]), || None).as_deref(), Some("grid"));
        assert_eq!(m.classify("csgo_linux64", &args(&["./csgo_linux64"]), || None).as_deref(), Some("csgo"));
        let env = b"FOO=1\0SteamAppId=2225070\0".to_vec();
        assert_eq!(m.classify("Trackmania.exe", &args(&["C:\\x\\Trackmania.exe"]), || Some(env.clone())).as_deref(), Some("tm"));
        let env2 = b"SteamAppId=4465480\0".to_vec();
        assert_eq!(m.classify("foo.exe", &args(&["foo.exe"]), || Some(env2)).as_deref(), Some("csgo"));
        assert_eq!(m.classify("bash", &args(&["bash"]), || panic!("environ must not be read")), None);
    }

    #[test]
    fn scan_proc_runs() {
        let mut s = Scanner::new();
        let m = Matcher::new(&games(), &[]);
        let _ = s.scan(&m);
        assert!(!s.cache.is_empty());
    }
}
