//! Game discovery (runners) and unlock detection (detectors), driven by one supervisor thread
//! (inotify watchers, debounced) plus a /proc poller for "now playing".
pub mod ea_emu;
pub mod kv;
pub mod process;
pub mod rules;
pub mod runners;
pub mod steam_client;
pub mod steam_emu;
pub mod xenia;

use crate::db::{self, now_iso, Db};
use crate::library::{self, events};
use crate::models::*;
use crate::settings::Settings;
use notify_debouncer_full::notify::event::{AccessKind, AccessMode};
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer_opt, DebounceEventResult, Debouncer, NoCache};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

// ------------------------------------------------------------------ plug-in points

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Request {
    #[default]
    None,
    Reload,
    Rescan,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WatchSpec {
    pub path: PathBuf,
    pub recursive: bool,
}

/// Snapshot handed to detectors: settings, library and environment at the last (re)load.
pub struct Ctx {
    pub app: AppHandle,
    pub settings: Settings,
    pub games: Vec<Game>,
    /// Appids with a Steam achievement list in the library (safe targets for `UnlockTarget::Steam`).
    pub steam_appids: HashSet<u32>,
    pub stats_dirs: Vec<PathBuf>,
    pub prefixes: Vec<PathBuf>,
    pub rules_dir: PathBuf,
}

impl Ctx {
    fn build(app: &AppHandle) -> Ctx {
        let settings = library::settings(app);
        let (games, refs) = library::db(app)
            .with(|c| {
                let games = db::all_games(c)?;
                let mut stmt = c.prepare(
                    "SELECT DISTINCT s.source_ref FROM achievement_sets s JOIN games g ON g.id = s.game_id
                      WHERE s.source LIKE 'steam%' AND s.source_ref IS NOT NULL",
                )?;
                let refs: Vec<String> = stmt.query_map([], |r| r.get(0))?.flatten().collect();
                Ok((games, refs))
            })
            .unwrap_or_default();
        let steam_appids = refs.iter().filter_map(|r| r.parse().ok()).collect();
        let mut prefixes = runners::all_prefixes(&settings);
        prefixes.extend(games.iter().filter_map(|g| g.prefix_path.as_deref()).map(PathBuf::from).filter(|p| runners::is_prefix(p)));
        Ctx {
            stats_dirs: runners::steam::stats_dirs(&settings),
            prefixes: runners::dedupe(prefixes),
            rules_dir: library::state(app).paths.rules.clone(),
            app: app.clone(),
            settings,
            games,
            steam_appids,
        }
    }

    pub fn db(&self) -> Arc<Db> {
        library::db(&self.app)
    }

    pub fn report(&self, target: UnlockTarget, unlocked_at: Option<i64>, source: &str, silent: bool) {
        let r = UnlockReport { target, unlocked_at, source: source.into(), silent };
        if let Err(e) = library::report_unlock(&self.app, r) {
            self.log("warn", format!("Couldn't record an unlock from {source}: {e}"));
        }
    }

    pub fn log(&self, level: &str, msg: impl AsRef<str>) {
        library::log(&self.app, level, "detect", msg);
    }
}

/// An unlock source. Owned by the supervisor thread; add new ones to `detectors()`.
pub trait Detector: Send {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn enabled(&self, s: &Settings) -> bool;
    /// Paths to watch. Missing paths are fine: their nearest existing ancestor is watched until they appear.
    fn watches(&mut self, ctx: &Ctx) -> Vec<WatchSpec>;
    /// Re-read everything and report unlocks.
    fn sync(&mut self, ctx: &Ctx, silent: bool);
    /// Debounced filesystem changes under this detector's watches.
    fn changed(&mut self, ctx: &Ctx, paths: &[PathBuf]);
    fn game_event(&mut self, _ctx: &Ctx, _game_id: &str, _started: bool) {}
    /// Called about once a minute with the ids of running games.
    fn tick(&mut self, _ctx: &Ctx, _playing: &[String]) {}
    /// Called after a reload (watches rebuilt without a full sync).
    fn reloaded(&mut self, _ctx: &Ctx) {}
    /// ("ok" | "idle" | "error", human detail)
    fn state(&self) -> (&'static str, String);
    fn take_request(&mut self) -> Request {
        Request::None
    }
}

pub fn detectors() -> Vec<Box<dyn Detector>> {
    vec![
        Box::new(steam_client::SteamClient::default()),
        Box::new(steam_emu::SteamEmu::default()),
        Box::new(ea_emu::EaEmu::default()),
        Box::new(xenia::Xenia::default()),
        Box::new(rules::Rules::default()),
    ]
}

// ------------------------------------------------------------------ shared state

enum Msg {
    Reload,
    Resync,
    Fs(Vec<PathBuf>),
    FsError(String),
    Game { game_id: String, started: bool },
    Status,
}

#[derive(Default)]
struct ProcStatus {
    enabled: bool,
    detail: String,
    last_event_at: Option<String>,
}

#[derive(Default)]
struct Shared {
    tx: Mutex<Option<Sender<Msg>>>,
    status: Mutex<Vec<DetectorStatus>>,
    runners: Mutex<(Vec<runners::RunnerSummary>, Option<String>)>,
    playing: Mutex<Vec<NowPlaying>>,
    proc: Mutex<ProcStatus>,
    scan_lock: Mutex<()>,
    last_scan_count: Mutex<Option<usize>>,
    matcher_gen: AtomicU64,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(Shared::default)
}

fn send(msg: Msg) -> bool {
    match shared().tx.lock().ok().and_then(|t| t.clone()) {
        Some(tx) => tx.send(msg).is_ok(),
        None => false,
    }
}

// ------------------------------------------------------------------ public API

/// Start background discovery, watchers and the process monitor.
pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    {
        let mut slot = shared().tx.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return;
        }
        *slot = Some(tx.clone());
    }
    let a = app.clone();
    let _ = std::thread::Builder::new().name("ah-detect".into()).spawn(move || supervisor(a, rx, tx));
    let a = app.clone();
    let _ = std::thread::Builder::new().name("ah-process".into()).spawn(move || process_loop(a));
}

/// Scan all enabled runners now and pass results to `library::on_discovered`. Blocking.
pub fn rescan(app: &AppHandle) -> anyhow::Result<()> {
    let sh = shared();
    let _guard = sh.scan_lock.lock().unwrap_or_else(|e| e.into_inner());
    let s = library::settings(app);
    let (found, summary) = runners::scan_all(&s);
    let n = found.len();
    library::on_discovered(app, found)?;
    let parts: Vec<String> = summary.iter().filter(|r| r.enabled && r.games > 0).map(|r| format!("{} {}", r.id, r.games)).collect();
    if let Ok(mut r) = sh.runners.lock() {
        *r = (summary, Some(now_iso()));
    }
    let mut last = sh.last_scan_count.lock().unwrap_or_else(|e| e.into_inner());
    if *last != Some(n) {
        library::log(app, "info", "detect", format!("Game scan: {n} found ({})", if parts.is_empty() { "none".into() } else { parts.join(", ") }));
        *last = Some(n);
    }
    drop(last);
    sh.matcher_gen.fetch_add(1, Ordering::Relaxed);
    send(Msg::Reload);
    Ok(())
}

/// Re-read all local achievement data (Steam cache, emulator files, rules) and report unlocks
/// silently. Non-blocking.
pub fn resync(_app: &AppHandle) {
    shared().matcher_gen.fetch_add(1, Ordering::Relaxed);
    send(Msg::Resync);
}

/// Settings, games or rules changed — rebuild watchers. Non-blocking.
pub fn reload(_app: &AppHandle) {
    shared().matcher_gen.fetch_add(1, Ordering::Relaxed);
    send(Msg::Reload);
}

pub fn status(_app: &AppHandle) -> Vec<DetectorStatus> {
    shared().status.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn now_playing(_app: &AppHandle) -> Vec<NowPlaying> {
    shared().playing.lock().map(|p| p.clone()).unwrap_or_default()
}

// ------------------------------------------------------------------ supervisor

const DEBOUNCE: Duration = Duration::from_millis(1500);
const RELOAD_DELAY: Duration = Duration::from_millis(700);
const TICK: Duration = Duration::from_secs(60);
const TICK_RATE: Duration = Duration::from_millis(750);

struct Resolved {
    spec: WatchSpec,
    /// Target doesn't exist yet; an ancestor is watched instead.
    pending: bool,
}

struct Sup {
    app: AppHandle,
    tx: Sender<Msg>,
    detectors: Vec<Box<dyn Detector>>,
    enabled: Vec<bool>,
    specs: Vec<Vec<Resolved>>,
    ctx: Ctx,
    watcher: Option<Debouncer<RecommendedWatcher, NoCache>>,
    watched: Vec<(PathBuf, bool)>,
    watch_error: Option<String>,
    last_event: HashMap<&'static str, String>,
    reload_at: Option<Instant>,
    resync_at: Option<Instant>,
    rescan_at: Instant,
    tick_at: Instant,
    last_status: String,
}

fn supervisor(app: AppHandle, rx: Receiver<Msg>, tx: Sender<Msg>) {
    if let Err(e) = rescan(&app) {
        library::log(&app, "warn", "detect", format!("Game scan failed: {e}"));
    }
    let n = detectors().len();
    let mut sup = Sup {
        ctx: Ctx::build(&app),
        app,
        tx,
        detectors: detectors(),
        enabled: vec![false; n],
        specs: (0..n).map(|_| vec![]).collect(),
        watcher: None,
        watched: vec![],
        watch_error: None,
        last_event: HashMap::new(),
        reload_at: None,
        resync_at: None,
        rescan_at: Instant::now(),
        tick_at: Instant::now() + TICK,
        last_status: String::new(),
    };
    sup.schedule_rescan();
    sup.rebuild(Some(true));
    // The initial rescan queued a Reload that the rebuild above already covers.
    while let Ok(m) = rx.try_recv() {
        if !matches!(m, Msg::Reload) {
            sup.handle(m);
        }
    }
    loop {
        let now = Instant::now();
        let next = [sup.reload_at, sup.resync_at, Some(sup.rescan_at), Some(sup.tick_at)].into_iter().flatten().min().unwrap_or(now + TICK);
        match rx.recv_timeout(next.saturating_duration_since(now)) {
            Ok(m) => sup.handle(m),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        sup.run_due();
    }
}

fn relevant(kind: &EventKind) -> bool {
    match kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true,
        EventKind::Access(_) => false,
        _ => true,
    }
}

impl Sup {
    fn schedule_rescan(&mut self) {
        let m = self.ctx.settings.detection.rescan_minutes;
        self.rescan_at = Instant::now() + if m == 0 { Duration::from_secs(365 * 86400) } else { Duration::from_secs(m as u64 * 60) };
    }

    fn handle(&mut self, m: Msg) {
        let soon = Instant::now() + RELOAD_DELAY;
        match m {
            Msg::Reload => self.reload_at = Some(self.reload_at.map_or(soon, |t| t.min(soon))),
            Msg::Resync => self.resync_at = Some(self.resync_at.map_or(soon, |t| t.min(soon))),
            Msg::Fs(paths) => self.on_fs(paths),
            Msg::FsError(e) => {
                if self.watch_error.as_deref() != Some(e.as_str()) {
                    library::log(&self.app, "warn", "detect", format!("File watcher: {e}"));
                    self.watch_error = Some(e);
                }
            }
            Msg::Status => self.publish_status(),
            Msg::Game { game_id, started } => {
                for i in 0..self.detectors.len() {
                    if self.enabled[i] {
                        self.detectors[i].game_event(&self.ctx, &game_id, started);
                    }
                }
                self.after_work();
            }
        }
    }

    fn run_due(&mut self) {
        let now = Instant::now();
        if self.rescan_at <= now {
            self.schedule_rescan();
            if let Err(e) = rescan(&self.app) {
                library::log(&self.app, "warn", "detect", format!("Game scan failed: {e}"));
            }
        }
        if self.resync_at.is_some_and(|t| t <= now) {
            self.resync_at = None;
            self.reload_at = None;
            self.rebuild(Some(true));
        } else if self.reload_at.is_some_and(|t| t <= now) {
            self.reload_at = None;
            self.rebuild(None);
        }
        if self.tick_at <= now {
            self.tick_at = now + TICK;
            let playing: Vec<String> = now_playing(&self.app).into_iter().map(|p| p.game_id).collect();
            if !playing.is_empty() {
                for i in 0..self.detectors.len() {
                    if self.enabled[i] {
                        self.detectors[i].tick(&self.ctx, &playing);
                    }
                }
                self.after_work();
            }
        }
    }

    /// Refresh the context, re-resolve watches and (optionally) run a full sync.
    fn rebuild(&mut self, sync: Option<bool>) {
        self.ctx = Ctx::build(&self.app);
        let mut appeared: Vec<(usize, Vec<PathBuf>)> = vec![];
        let mut newly_enabled = vec![];
        for i in 0..self.detectors.len() {
            let on = self.detectors[i].enabled(&self.ctx.settings);
            if on && !self.enabled[i] {
                newly_enabled.push(i);
            }
            self.enabled[i] = on;
            let specs = if on { self.detectors[i].watches(&self.ctx) } else { vec![] };
            let resolved: Vec<Resolved> = specs.into_iter().map(|s| Resolved { pending: !s.path.exists(), spec: s }).collect();
            let was_pending: HashSet<&PathBuf> = self.specs[i].iter().filter(|r| r.pending).map(|r| &r.spec.path).collect();
            let now_there: Vec<PathBuf> =
                resolved.iter().filter(|r| !r.pending && was_pending.contains(&r.spec.path)).map(|r| r.spec.path.clone()).collect();
            if !now_there.is_empty() {
                appeared.push((i, now_there));
            }
            self.specs[i] = resolved;
        }
        self.apply_watches();
        match sync {
            Some(silent) => {
                for i in 0..self.detectors.len() {
                    if self.enabled[i] {
                        self.detectors[i].sync(&self.ctx, silent);
                    }
                }
            }
            None => {
                for i in newly_enabled {
                    self.detectors[i].sync(&self.ctx, true);
                }
                for (i, paths) in appeared {
                    self.detectors[i].changed(&self.ctx, &paths);
                    self.last_event.insert(self.detectors[i].id(), now_iso());
                }
                for i in 0..self.detectors.len() {
                    if self.enabled[i] {
                        self.detectors[i].reloaded(&self.ctx);
                    }
                }
            }
        }
        self.after_work();
    }

    fn apply_watches(&mut self) {
        let mut want: Vec<(PathBuf, bool)> = vec![];
        for r in self.specs.iter().flatten() {
            let (p, rec) = if r.pending {
                match r.spec.path.ancestors().skip(1).find(|a| a.is_dir()) {
                    Some(a) if a.parent().is_some() => (a.to_path_buf(), false),
                    _ => continue,
                }
            } else {
                (r.spec.path.clone(), r.spec.recursive && r.spec.path.is_dir())
            };
            match want.iter_mut().find(|(w, _)| *w == p) {
                Some(e) => e.1 |= rec,
                None => want.push((p, rec)),
            }
        }
        let covered: Vec<(PathBuf, bool)> = want.clone();
        want.retain(|(p, _)| !covered.iter().any(|(q, rec)| *rec && q != p && p.starts_with(q)));
        want.sort();
        if want == self.watched && self.watcher.is_some() {
            return;
        }
        self.watcher = None;
        self.watched = want.clone();
        if want.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        let handler = move |res: DebounceEventResult| match res {
            Ok(events) => {
                let paths: Vec<PathBuf> = events.iter().filter(|e| relevant(&e.kind)).flat_map(|e| e.paths.iter().cloned()).collect();
                if !paths.is_empty() {
                    let _ = tx.send(Msg::Fs(paths));
                }
            }
            Err(errs) => {
                let _ = tx.send(Msg::FsError(errs.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")));
            }
        };
        let mut deb = match new_debouncer_opt::<_, RecommendedWatcher, NoCache>(DEBOUNCE, Some(TICK_RATE), handler, NoCache, Default::default()) {
            Ok(d) => d,
            Err(e) => {
                library::log(&self.app, "error", "detect", format!("Couldn't start the file watcher: {e}"));
                return;
            }
        };
        let mut failed = vec![];
        for (p, rec) in &want {
            let mode = if *rec { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
            if let Err(e) = deb.watch(p, mode) {
                failed.push(format!("{}: {e}", p.display()));
            }
        }
        if !failed.is_empty() {
            let msg = format!("Couldn't watch {} path(s): {}", failed.len(), failed.join("; "));
            if self.watch_error.as_deref() != Some(msg.as_str()) {
                library::log(&self.app, "warn", "detect", &msg);
                self.watch_error = Some(msg);
            }
        } else {
            self.watch_error = None;
        }
        self.watcher = Some(deb);
    }

    fn on_fs(&mut self, mut paths: Vec<PathBuf>) {
        paths.sort();
        paths.dedup();
        let soon = Instant::now() + RELOAD_DELAY;
        let mut need_reload = false;
        for i in 0..self.detectors.len() {
            if !self.enabled[i] {
                continue;
            }
            let mut mine = vec![];
            for p in &paths {
                for r in &self.specs[i] {
                    if r.pending {
                        if r.spec.path.starts_with(p) {
                            need_reload = true;
                        }
                    } else if p.starts_with(&r.spec.path) {
                        if *p == r.spec.path && !p.exists() {
                            need_reload = true;
                        }
                        mine.push(p.clone());
                        break;
                    }
                }
            }
            if !mine.is_empty() {
                self.last_event.insert(self.detectors[i].id(), now_iso());
                self.detectors[i].changed(&self.ctx, &mine);
            }
        }
        if need_reload {
            self.reload_at = Some(self.reload_at.map_or(soon, |t| t.min(soon)));
        }
        self.after_work();
    }

    fn after_work(&mut self) {
        let soon = Instant::now() + RELOAD_DELAY;
        for i in 0..self.detectors.len() {
            match self.detectors[i].take_request() {
                Request::None => {}
                Request::Reload => self.reload_at = Some(self.reload_at.map_or(soon, |t| t.min(soon))),
                Request::Rescan => self.rescan_at = self.rescan_at.min(soon),
            }
        }
        self.publish_status();
    }

    fn publish_status(&mut self) {
        let mut out = vec![];
        for (i, d) in self.detectors.iter().enumerate() {
            let (state, detail) = d.state();
            let enabled = self.enabled[i];
            out.push(DetectorStatus {
                kind: d.id().into(),
                label: d.label().into(),
                enabled,
                state: if enabled { state.into() } else { "disabled".into() },
                detail: if enabled { detail } else { "Turned off in settings".into() },
                watched_paths: self.specs[i]
                    .iter()
                    .map(|r| {
                        let p = r.spec.path.display().to_string();
                        if r.pending { format!("{p} (not created yet)") } else { p }
                    })
                    .collect(),
                last_event_at: self.last_event.get(d.id()).cloned(),
            });
        }
        if let Some(e) = &self.watch_error {
            if let Some(first) = out.first_mut() {
                first.detail = format!("{} — {e}", first.detail);
            }
        }
        {
            let p = shared().proc.lock().unwrap_or_else(|e| e.into_inner());
            out.push(DetectorStatus {
                kind: "process".into(),
                label: "Running games".into(),
                enabled: p.enabled,
                state: if p.enabled { "ok".into() } else { "disabled".into() },
                detail: if p.enabled { p.detail.clone() } else { "Turned off in settings".into() },
                watched_paths: vec!["/proc".into()],
                last_event_at: p.last_event_at.clone(),
            });
        }
        {
            let (summary, at) = shared().runners.lock().map(|r| r.clone()).unwrap_or_default();
            let detail = summary
                .iter()
                .map(|r| {
                    if !r.enabled {
                        format!("{}: off", r.id)
                    } else if r.id == "wine" {
                        format!("wine: {} prefix(es)", r.prefixes)
                    } else {
                        format!("{}: {} game(s)", r.id, r.games)
                    }
                })
                .collect::<Vec<_>>()
                .join(" · ");
            out.push(DetectorStatus {
                kind: "runners".into(),
                label: "Game discovery".into(),
                enabled: true,
                state: if summary.is_empty() { "idle".into() } else { "ok".into() },
                detail,
                watched_paths: self.ctx.prefixes.iter().map(|p| p.display().to_string()).collect(),
                last_event_at: at,
            });
        }
        let key = serde_json::to_string(&out).unwrap_or_default();
        if key != self.last_status {
            self.last_status = key;
            if let Ok(mut s) = shared().status.lock() {
                *s = out.clone();
            }
            let _ = self.app.emit(events::DETECTOR_STATUS, &out);
        }
    }
}


// ------------------------------------------------------------------ process monitor

struct Active {
    session: Option<i64>,
    info: NowPlaying,
    misses: u8,
}

fn build_matcher(app: &AppHandle) -> process::Matcher {
    let (games, links) = library::db(app)
        .with(|c| {
            let games = db::all_games(c)?;
            let mut stmt = c.prepare("SELECT key, game_id FROM discovered WHERE game_id IS NOT NULL")?;
            let links: Vec<(u32, String)> = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .flatten()
                .filter_map(|(k, g)| {
                    let (runner, id) = k.split_once(':')?;
                    matches!(runner, "steam" | "steam_emu").then(|| id.parse().ok().map(|a| (a, g)))?
                })
                .collect();
            Ok((games, links))
        })
        .unwrap_or_default();
    process::Matcher::new(&games, &links)
}

fn process_loop(app: AppHandle) {
    let mut scanner = process::Scanner::new();
    let mut matcher: Option<process::Matcher> = None;
    let mut seen_gen = u64::MAX;
    let mut built_at = Instant::now();
    let mut active: HashMap<String, Active> = HashMap::new();
    let mut was_enabled: Option<bool> = None;
    loop {
        let s = library::settings(&app);
        let enabled = s.detection.process_watch;
        let mut changed = false;
        if !enabled {
            for (_, a) in active.drain() {
                if let Some(sid) = a.session {
                    library::game_stopped(&app, sid);
                }
                changed = true;
            }
        } else {
            let gen = shared().matcher_gen.load(Ordering::Relaxed);
            // Periodic refresh too, since not every library edit triggers a reload.
            if gen != seen_gen || matcher.is_none() || built_at.elapsed() >= TICK {
                matcher = Some(build_matcher(&app));
                scanner.clear();
                seen_gen = gen;
                built_at = Instant::now();
            }
            let m = matcher.as_ref().expect("matcher built above");
            let found = if m.is_empty() { HashMap::new() } else { scanner.scan(m) };
            for (gid, pid) in &found {
                match active.get_mut(gid) {
                    Some(a) => {
                        a.misses = 0;
                        a.info.pid = *pid;
                    }
                    None => {
                        let name = library::db(&app).with(|c| db::get_game(c, gid)).ok().flatten().map(|g| g.name).unwrap_or_else(|| gid.clone());
                        let session = library::game_started(&app, gid);
                        active.insert(
                            gid.clone(),
                            Active { session, misses: 0, info: NowPlaying { game_id: gid.clone(), game_name: name, started_at: now_iso(), pid: *pid } },
                        );
                        send(Msg::Game { game_id: gid.clone(), started: true });
                        changed = true;
                    }
                }
            }
            let gone: Vec<String> = active
                .iter_mut()
                .filter(|(g, _)| !found.contains_key(*g))
                .filter_map(|(g, a)| {
                    a.misses += 1;
                    (a.misses >= 2).then(|| g.clone())
                })
                .collect();
            for g in gone {
                if let Some(a) = active.remove(&g) {
                    if let Some(sid) = a.session {
                        library::game_stopped(&app, sid);
                    }
                    library::log(&app, "info", "detect", format!("Stopped playing: {}", a.info.game_name));
                    send(Msg::Game { game_id: g, started: false });
                    changed = true;
                }
            }
        }
        if changed || was_enabled != Some(enabled) {
            was_enabled = Some(enabled);
            let list: Vec<NowPlaying> = active.values().map(|a| a.info.clone()).collect();
            if let Ok(mut p) = shared().playing.lock() {
                *p = list.clone();
            }
            if changed {
                let _ = app.emit(events::NOW_PLAYING, &list);
            }
            if let Ok(mut p) = shared().proc.lock() {
                p.enabled = enabled;
                p.detail = if list.is_empty() {
                    format!("Polling every {}s — nothing running", s.detection.process_poll_secs.max(1))
                } else {
                    format!("Playing: {}", list.iter().map(|n| n.game_name.as_str()).collect::<Vec<_>>().join(", "))
                };
                if changed {
                    p.last_event_at = Some(now_iso());
                }
            }
            send(Msg::Status);
        }
        let secs = if enabled { s.detection.process_poll_secs.clamp(1, 300) } else { 5 };
        std::thread::sleep(Duration::from_secs(secs as u64));
    }
}
