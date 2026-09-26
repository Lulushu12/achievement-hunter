//! In-game notification overlay.
//!
//! One persistent, hidden, transparent, click-through webview window (`overlay.html`).
//! The backend shows it and forwards toasts; the page queues/animates them and reports
//! back when its queue is empty so the window can be unmapped again (no GPU cost while idle).
//!
//! Events:
//! - backend → page: `overlay:show` ([`ShowPayload`]), `overlay:theme` (NotificationTheme)
//! - page → backend: `overlay:ready` (page loaded + listening), `overlay:idle` (`{ seq }`)
mod sample;
mod window;

use crate::models::*;
use crate::settings::NotificationTheme;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Listener};

pub(crate) const LABEL: &str = "overlay";
const EV_SHOW: &str = "overlay:show";
const EV_THEME: &str = "overlay:theme";
const EV_READY: &str = "overlay:ready";
const EV_IDLE: &str = "overlay:idle";
const MAX_PENDING: usize = 64;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShowPayload {
    seq: u64,
    theme: NotificationTheme,
    #[serde(skip_serializing_if = "Option::is_none")]
    event: Option<UnlockEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    info: Option<OverlayInfo>,
}

#[derive(Debug, Deserialize)]
struct IdlePayload {
    seq: u64,
}

#[derive(Default)]
struct State {
    ready: bool,
    seq: u64,
    pending: Vec<ShowPayload>,
}

static STATE: Mutex<State> = Mutex::new(State { ready: false, seq: 0, pending: Vec::new() });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn init(app: &AppHandle) -> anyhow::Result<()> {
    let theme = crate::library::settings(app).notification;
    window::create(app, &theme)?;

    let handle = app.clone();
    app.listen_any(EV_READY, move |_| {
        let pending = {
            let mut st = state();
            st.ready = true;
            std::mem::take(&mut st.pending)
        };
        let theme = crate::library::settings(&handle).notification;
        let _ = handle.emit_to(LABEL, EV_THEME, &theme);
        if !pending.is_empty() {
            window::show(&handle);
            for p in pending {
                let _ = handle.emit_to(LABEL, EV_SHOW, &p);
            }
        }
    });

    let handle = app.clone();
    app.listen_any(EV_IDLE, move |ev| {
        let Ok(idle) = serde_json::from_str::<IdlePayload>(ev.payload()) else { return };
        let st = state();
        // A toast sent after the page went idle must not be hidden by that stale idle.
        if idle.seq >= st.seq && st.pending.is_empty() {
            drop(st);
            window::hide(&handle);
        }
    });

    Ok(())
}

fn send(app: &AppHandle, theme: NotificationTheme, event: Option<UnlockEvent>, info: Option<OverlayInfo>) {
    let mut st = state();
    st.seq += 1;
    let payload = ShowPayload { seq: st.seq, theme, event, info };
    if !st.ready {
        if st.pending.len() >= MAX_PENDING {
            st.pending.remove(0);
        }
        st.pending.push(payload);
        return;
    }
    drop(st);
    window::show(app);
    if let Err(e) = app.emit_to(LABEL, EV_SHOW, &payload) {
        crate::library::log(app, "warn", "overlay", format!("could not deliver toast: {e}"));
    }
}

pub fn notify_unlock(app: &AppHandle, ev: UnlockEvent) {
    let theme = crate::library::settings(app).notification;
    if !theme.enabled {
        return;
    }
    send(app, theme, Some(ev), None);
}

pub fn notify_info(app: &AppHandle, info: OverlayInfo) {
    let theme = crate::library::settings(app).notification;
    if !theme.enabled {
        return;
    }
    send(app, theme, None, Some(info));
}

pub fn apply_settings(app: &AppHandle, theme: &NotificationTheme) {
    window::configure(app, theme);
    let _ = app.emit_to(LABEL, EV_THEME, theme);
}

/// kind: "unlock" | "rare" | "ultra_rare" | "completion" | "info"
pub fn test(app: &AppHandle, kind: &str) -> anyhow::Result<()> {
    let theme = crate::library::settings(app).notification;
    match kind {
        "info" => send(app, theme, None, Some(sample::info())),
        "unlock" | "rare" | "ultra_rare" | "completion" => {
            send(app, theme, Some(sample::event(kind)), None)
        }
        other => anyhow::bail!("unknown test notification kind: {other}"),
    }
    Ok(())
}
