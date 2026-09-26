//! Profiles, friends and file-based sharing (no server): friends exchange files directly or
//! through a synced folder. Every imported file is untrusted input.
pub mod friends;
pub mod identity;
pub mod images;
pub mod packs;
pub mod profile;

use crate::library::{self, events};
use crate::models::*;
use anyhow::{anyhow, bail, Context, Result};
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const MAX_IMPORT_BYTES: u64 = 25 * 1024 * 1024;
const RULES_FORMAT_PREFIX: &str = "achievement-hunter/rules@";
const AUTO_EXPORT_DELAY: Duration = Duration::from_secs(5);
/// Upper bound on how long a continuous burst of unlocks can postpone the export.
const AUTO_EXPORT_MAX_DELAY: Duration = Duration::from_secs(30);

// ------------------------------------------------------------------ helpers

pub(crate) fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).with_context(|| format!("can't read {}", path.display()))?;
    if !meta.is_file() {
        bail!("{} is not a file", path.display());
    }
    if meta.len() > max {
        bail!("{} is larger than {} MB", path.display(), max / 1024 / 1024);
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    std::fs::File::open(path)?.take(max + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        bail!("{} is larger than {} MB", path.display(), max / 1024 / 1024);
    }
    Ok(buf)
}

/// Write via a hidden temp file + rename so synced folders never see a half-written file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().ok_or_else(|| anyhow!("invalid file path {}", path.display()))?;
    let tmp = dir.join(format!(".{}.tmp", name.to_string_lossy()));
    std::fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

/// Trim, drop control characters (optionally keeping newlines/tabs) and cap the length in chars.
pub(crate) fn clean_text(s: &str, max_chars: usize, multiline: bool) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control() || (multiline && (*c == '\n' || *c == '\t')))
        .take(max_chars)
        .collect()
}

/// Ids that end up in file names and set ids: letters, digits, `_`, `-`.
pub(crate) fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 96 && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn emit_friends_changed(app: &AppHandle) {
    let _ = app.emit(events::FRIENDS_CHANGED, ());
    library::library_changed(app);
}

// ------------------------------------------------------------------ identity & profile

fn signing_key(app: &AppHandle) -> Result<ed25519_dalek::SigningKey> {
    identity::load_or_create(&library::state(app).paths.profile)
}

fn display_name(app: &AppHandle) -> String {
    let configured = clean_text(&library::settings(app).sharing.profile_name, 64, false);
    if !configured.is_empty() {
        return configured;
    }
    let user = clean_text(&std::env::var("USER").unwrap_or_default(), 64, false);
    if user.is_empty() { "Player".into() } else { user }
}

pub fn my_profile(app: &AppHandle) -> Result<MyProfile> {
    let key = signing_key(app)?;
    let public_key = identity::public_hex(&key);
    Ok(MyProfile { name: display_name(app), fingerprint: identity::fingerprint_hex(&public_key), public_key })
}

pub fn export_profile(app: &AppHandle, path: Option<&str>) -> Result<String> {
    let key = signing_key(app)?;
    let public_key = identity::public_hex(&key);
    let fingerprint = identity::fingerprint_hex(&public_key);
    let file_name = format!("{fingerprint}{}", profile::SUFFIX);
    let target = match path.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) if Path::new(p).is_dir() => Path::new(p).join(&file_name),
        Some(p) => PathBuf::from(p),
        None => match library::settings(app).sharing.shared_folder.filter(|f| !f.trim().is_empty()) {
            Some(folder) => {
                let dir = PathBuf::from(folder.trim());
                if !dir.is_dir() {
                    bail!("shared folder {} does not exist", dir.display());
                }
                dir.join(&file_name)
            }
            None => library::state(app).paths.profile.join(&file_name),
        },
    };
    let name = display_name(app);
    let payload = library::db(app).with(|c| profile::build(c, &public_key, &name))?;
    let file = profile::sign(&key, payload);
    write_atomic(&target, serde_json::to_string_pretty(&file)?.as_bytes())?;
    Ok(target.to_string_lossy().into_owned())
}

// ------------------------------------------------------------------ import

pub fn import_file(app: &AppHandle, path: &str) -> Result<ImportResult> {
    let path = Path::new(path);
    let bytes = read_limited(path, MAX_IMPORT_BYTES)?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| anyhow!("not a valid JSON file: {e}"))?;
    let label = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let format = v.get("format").and_then(Value::as_str).unwrap_or("");
    if format == profile::FORMAT {
        import_profile_bytes(app, &bytes)
    } else if packs::is_pack(&v) {
        packs::import_value(app, v, &label)
    } else if format.starts_with(RULES_FORMAT_PREFIX) {
        import_rules(app, &v, &bytes)
    } else if !format.is_empty() {
        bail!("unsupported file format {format:?}")
    } else {
        bail!("unrecognised file: expected an achievement pack, a profile (.ahprofile.json) or a rules file")
    }
}

fn import_rules(app: &AppHandle, v: &Value, bytes: &[u8]) -> Result<ImportResult> {
    let game_id = v
        .get("gameId")
        .or_else(|| v.get("game_id"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("rules file has no gameId"))?;
    if !valid_id(game_id) {
        bail!("rules file has an invalid gameId");
    }
    let exists = library::db(app).with(|c| crate::db::get_game(c, game_id))?.is_some();
    if !exists {
        bail!("no game with id {game_id:?} in your library — add the game (or import its pack) first");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| anyhow!("rules file is not UTF-8"))?;
    crate::detect::rules::save_text(app, game_id, text)?;
    crate::detect::reload(app);
    library::log(app, "info", "sharing", format!("Imported detection rules for {game_id}"));
    Ok(ImportResult { kind: "rules".into(), messages: vec![format!("Rules saved for {game_id}")], ..Default::default() })
}

fn import_profile_bytes(app: &AppHandle, bytes: &[u8]) -> Result<ImportResult> {
    let file = profile::parse_and_verify(bytes)?;
    let own = identity::public_hex(&signing_key(app)?);
    if file.payload.public_key == own {
        return Ok(ImportResult {
            kind: "profile".into(),
            messages: vec!["This is your own profile — nothing to import".into()],
            ..Default::default()
        });
    }
    let (outcome, stored) = library::db(app).with(|c| {
        let outcome = friends::upsert(c, &file)?;
        Ok((outcome, friends::get(c, &file.payload.public_key)?))
    })?;
    let friend = stored.map(|f| f.to_model());
    let fp = identity::fingerprint_hex(&file.payload.public_key);
    let mut messages = vec![];
    match outcome {
        friends::Upsert::New => {
            let msg = format!(
                "Friend request from {} ({fp}) — verify the fingerprint with them before approving",
                file.payload.name
            );
            library::log(app, "info", "sharing", &msg);
            messages.push(msg);
        }
        friends::Upsert::Updated => messages.push(format!("Updated {} ({fp})", file.payload.name)),
        friends::Upsert::Stale => messages.push(format!("Already have a newer profile from {} ({fp})", file.payload.name)),
    }
    if !matches!(outcome, friends::Upsert::Stale) {
        emit_friends_changed(app);
    }
    Ok(ImportResult { kind: "profile".into(), friend, messages, ..Default::default() })
}

// ------------------------------------------------------------------ friends

pub fn list_friends(app: &AppHandle) -> Result<Vec<Friend>> {
    let list = library::db(app).with(friends::all)?;
    Ok(list.iter().map(friends::StoredFriend::to_model).collect())
}

pub fn approve_friend(app: &AppHandle, key: &str, approved: bool) -> Result<()> {
    if !library::db(app).with(|c| friends::set_approved(c, key, approved))? {
        bail!("unknown friend");
    }
    emit_friends_changed(app);
    Ok(())
}

pub fn remove_friend(app: &AppHandle, key: &str) -> Result<()> {
    if !library::db(app).with(|c| friends::remove(c, key))? {
        bail!("unknown friend");
    }
    emit_friends_changed(app);
    Ok(())
}

pub fn friend_progress(app: &AppHandle, game_id: &str) -> Result<Vec<FriendProgress>> {
    library::db(app).with(|c| {
        let Some(game) = crate::db::get_game(c, game_id)? else { return Ok(vec![]) };
        let approved: Vec<_> = friends::all(c)?.into_iter().filter(|f| f.approved).collect();
        if approved.is_empty() {
            return Ok(vec![]);
        }
        let sets = crate::db::sets_for_game(c, game_id)?;
        let mut out = vec![];
        for set in &sets {
            // Ids are stable per source, but emulators disagree on case for Steam API names.
            let our_ids: HashMap<String, String> = crate::db::achievements_for_set(c, &set.id)?
                .into_iter()
                .map(|a| (a.id.to_lowercase(), a.id))
                .collect();
            for f in &approved {
                let Some(p) = &f.profile else { continue };
                let Some(their_game) = friends::match_game(&game, &sets, &p.games) else { continue };
                let Some(their_set) = friends::match_set(set, their_game) else { continue };
                let unlocked = their_set
                    .unlocked
                    .iter()
                    .filter_map(|(id, at)| our_ids.get(&id.to_lowercase()).map(|ours| (ours.clone(), at.clone())))
                    .collect();
                out.push(FriendProgress {
                    public_key: f.public_key.clone(),
                    name: f.name.clone(),
                    set_id: set.id.clone(),
                    unlocked,
                });
            }
        }
        Ok(out)
    })
}

// ------------------------------------------------------------------ shared folder

struct SharedWatch {
    folder: Option<PathBuf>,
    _debouncer: Option<Debouncer<RecommendedWatcher, RecommendedCache>>,
}

static SHARED: Mutex<Option<SharedWatch>> = Mutex::new(None);

fn shared_folder(app: &AppHandle) -> Option<PathBuf> {
    library::settings(app)
        .sharing
        .shared_folder
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .map(PathBuf::from)
}

fn is_profile_path(p: &Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(profile::SUFFIX) && !n.starts_with('.'))
        && p.is_file()
}

fn import_shared(app: &AppHandle, path: &Path, own_file: &str) {
    if path.file_name().and_then(|n| n.to_str()) == Some(own_file) {
        return;
    }
    let result = read_limited(path, MAX_IMPORT_BYTES).and_then(|b| import_profile_bytes(app, &b));
    if let Err(e) = result {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        library::log(app, "warn", "sharing", format!("Ignored {name} in the shared folder: {e:#}"));
    }
}

fn own_profile_file(app: &AppHandle) -> String {
    my_profile(app).map(|p| format!("{}{}", p.fingerprint, profile::SUFFIX)).unwrap_or_default()
}

fn start_shared_watch(app: &AppHandle, folder: &Path) -> Result<Debouncer<RecommendedWatcher, RecommendedCache>> {
    let app2 = app.clone();
    let own = own_profile_file(app);
    let mut debouncer = new_debouncer(Duration::from_secs(2), None, move |res: DebounceEventResult| {
        let Ok(events) = res else { return };
        let changed: BTreeSet<PathBuf> = events
            .iter()
            .filter(|e| !matches!(e.kind, EventKind::Remove(_) | EventKind::Access(_)))
            .flat_map(|e| e.paths.iter().cloned())
            .filter(|p| is_profile_path(p))
            .collect();
        for p in changed {
            import_shared(&app2, &p, &own);
        }
    })?;
    debouncer.watch(folder, RecursiveMode::NonRecursive)?;
    Ok(debouncer)
}

/// (Re)configure the shared-folder watcher for the current settings. Blocking.
fn apply_shared_folder(app: &AppHandle, force: bool) {
    let wanted = shared_folder(app);
    let Ok(mut guard) = SHARED.lock() else { return };
    if !force && guard.as_ref().is_some_and(|w| w.folder == wanted) {
        return;
    }
    *guard = None;
    let Some(folder) = wanted.clone() else {
        *guard = Some(SharedWatch { folder: None, _debouncer: None });
        return;
    };
    if !folder.is_dir() {
        library::log(app, "warn", "sharing", format!("Shared folder {} does not exist", folder.display()));
        *guard = Some(SharedWatch { folder: wanted, _debouncer: None });
        return;
    }
    let debouncer = match start_shared_watch(app, &folder) {
        Ok(d) => Some(d),
        Err(e) => {
            library::log(app, "warn", "sharing", format!("Can't watch shared folder {}: {e}", folder.display()));
            None
        }
    };
    *guard = Some(SharedWatch { folder: wanted, _debouncer: debouncer });
    drop(guard);

    let own = own_profile_file(app);
    if let Ok(entries) = std::fs::read_dir(&folder) {
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| is_profile_path(p)).collect();
        files.sort();
        for f in files {
            import_shared(app, &f, &own);
        }
    }
    if library::settings(app).sharing.auto_export {
        if let Err(e) = export_profile(app, None) {
            library::log(app, "warn", "sharing", format!("Profile export failed: {e:#}"));
        }
    }
}

/// Ensure our identity exists, import friends' profiles from the shared folder and watch it.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = signing_key(&app) {
            library::log(&app, "error", "sharing", format!("Identity unavailable: {e:#}"));
            return;
        }
        apply_shared_folder(&app, true);
    });
}

/// Settings changed: restart the watcher only when the shared folder changed.
pub fn reload(app: &AppHandle) {
    let wanted = shared_folder(app);
    let unchanged = SHARED.lock().ok().is_some_and(|g| g.as_ref().is_some_and(|w| w.folder == wanted));
    if unchanged {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || apply_shared_folder(&app, false));
}

// ------------------------------------------------------------------ auto-export

struct PendingExport {
    first: Option<Instant>,
    deadline: Option<Instant>,
    worker: bool,
}

static PENDING: Mutex<PendingExport> = Mutex::new(PendingExport { first: None, deadline: None, worker: false });

/// Called after every new unlock. Coalesces bursts and exports ~5 s after the last one.
pub fn on_unlock(app: &AppHandle) {
    let s = library::settings(app).sharing;
    if !s.auto_export || s.shared_folder.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return;
    }
    let Ok(mut p) = PENDING.lock() else { return };
    let now = Instant::now();
    let first = *p.first.get_or_insert(now);
    p.deadline = Some((now + AUTO_EXPORT_DELAY).min(first + AUTO_EXPORT_MAX_DELAY));
    if p.worker {
        return;
    }
    p.worker = true;
    let app = app.clone();
    std::thread::spawn(move || loop {
        let wait = {
            let Ok(mut p) = PENDING.lock() else { return };
            match p.deadline {
                None => {
                    p.worker = false;
                    return;
                }
                Some(d) if d > Instant::now() => d.saturating_duration_since(Instant::now()).max(Duration::from_millis(1)),
                Some(_) => {
                    p.deadline = None;
                    p.first = None;
                    Duration::ZERO
                }
            }
        };
        if wait.is_zero() {
            if let Err(e) = export_profile(&app, None) {
                library::log(&app, "warn", "sharing", format!("Profile auto-export failed: {e:#}"));
            }
        } else {
            std::thread::sleep(wait);
        }
    });
}

#[cfg(test)]
mod tests;
