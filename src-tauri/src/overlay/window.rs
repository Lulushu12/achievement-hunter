//! The overlay's native window: gtk-layer-shell surface on Wayland, keep-above window elsewhere.
//! Every GTK call happens on the main thread.
use super::LABEL;
use crate::settings::NotificationTheme;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk_layer_shell::{Edge, Layer, LayerShell};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Transparent room around the toast for glow, shadow and the slide-in travel.
/// The page centers the toast, so the padding is split evenly on every side.
pub const PAD: i32 = 32;

static LAYER_SHELL: AtomicBool = AtomicBool::new(false);

// The `gtk-layer-shell` crate only exposes these behind its `v0_5` feature; the system
// library (>= 0.5) always has them.
extern "C" {
    fn gtk_layer_is_supported() -> gtk::glib::ffi::gboolean;
    fn gtk_layer_set_monitor(window: *mut gtk::ffi::GtkWindow, monitor: *mut gtk::gdk::ffi::GdkMonitor);
}

fn warn(app: &AppHandle, msg: impl AsRef<str>) {
    crate::library::log(app, "warn", "overlay", msg);
}

fn window_size(theme: &NotificationTheme) -> (i32, i32) {
    let scale = if theme.scale.is_finite() && theme.scale > 0.05 { theme.scale as f64 } else { 1.0 };
    let w = (theme.width.max(1) as f64 * scale).ceil() as i32;
    let h = (theme.height.max(1) as f64 * scale).ceil() as i32;
    (w + 2 * PAD, h + 2 * PAD)
}

fn on_main(app: &AppHandle, f: impl FnOnce(&AppHandle, gtk::ApplicationWindow) + Send + 'static) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(win) = handle.get_webview_window(LABEL) else { return };
        match win.gtk_window() {
            Ok(gw) => f(&handle, gw),
            Err(e) => warn(&handle, format!("overlay window unavailable: {e}")),
        }
    });
}

/// Without the gsettings schemas (e.g. a bare nix-shell) GDK on Wayland leaves the screen
/// resolution at -1 and WebKitGTK turns that into devicePixelRatio = -1/96, which collapses
/// every page layout to 0×0. Fall back to the GTK font DPI (or 96).
fn fix_screen_resolution() {
    let Some(screen) = gtk::gdk::Screen::default() else { return };
    if screen.resolution() > 0.0 {
        return;
    }
    let xft = gtk::Settings::default().map(|s| s.gtk_xft_dpi()).unwrap_or(-1);
    let dpi = if xft > 0 { xft as f64 / 1024.0 } else { 96.0 };
    screen.set_resolution(dpi);
}

pub fn create(app: &AppHandle, theme: &NotificationTheme) -> anyhow::Result<()> {
    if gtk::is_initialized_main_thread() {
        fix_screen_resolution();
    }
    let (w, h) = window_size(theme);
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Achievement Hunter overlay")
        .inner_size(w as f64, h as f64)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .visible(false)
        .build()?;

    let theme = theme.clone();
    on_main(app, move |app, gw| {
        // Tauri builds the GtkWindow but never maps it while `visible(false)`; layer-shell
        // must be attached before the first map, so undo any realization defensively.
        if gw.is_visible() {
            gw.hide();
        }
        if gw.is_realized() {
            gw.unrealize();
        }
        let supported = unsafe { gtk_layer_is_supported() } != 0;
        if supported {
            gw.init_layer_shell();
            gw.set_layer(Layer::Overlay);
            gw.set_namespace("achievement-hunter");
            gw.set_keyboard_interactivity(false);
            gw.set_exclusive_zone(-1);
            LAYER_SHELL.store(true, Ordering::SeqCst);
        } else {
            gw.set_keep_above(true);
            gw.set_type_hint(gtk::gdk::WindowTypeHint::Notification);
        }
        gw.set_accept_focus(false);
        gw.set_focus_on_map(false);
        // Stored on the widget and (re)applied on every realize: the overlay never receives
        // pointer input, so clicks always reach the game underneath.
        gw.input_shape_combine_region(Some(&gtk::cairo::Region::create()));
        // tao gives undecorated Wayland windows an empty CSD titlebar; GTK then draws
        // decoration borders/rounding around the toast. A layer surface needs none of it.
        gw.set_titlebar(None::<&gtk::Widget>);
        gw.set_decorated(false);
        apply(app, &gw, &theme);
    });
    Ok(())
}

pub fn configure(app: &AppHandle, theme: &NotificationTheme) {
    let theme = theme.clone();
    on_main(app, move |app, gw| apply(app, &gw, &theme));
}

pub fn show(app: &AppHandle) {
    on_main(app, |_, gw| {
        if !gw.is_visible() {
            gw.show_all();
        }
    });
}

pub fn hide(app: &AppHandle) {
    on_main(app, |_, gw| gw.hide());
}

fn plug_name(screen: &gtk::gdk::Screen, index: i32) -> Option<String> {
    #[allow(deprecated)]
    unsafe {
        let ptr = gtk::gdk::ffi::gdk_screen_get_monitor_plug_name(screen.to_glib_none().0, index);
        if ptr.is_null() {
            return None;
        }
        let s = std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned();
        gtk::glib::ffi::g_free(ptr as *mut _);
        Some(s)
    }
}

/// Match `theme.monitor` against connector ("DP-1"), model, "make model" or index.
fn find_monitor(app: &AppHandle, display: &gtk::gdk::Display, wanted: Option<&str>) -> Option<gtk::gdk::Monitor> {
    let wanted = wanted.map(str::trim).filter(|s| !s.is_empty())?;
    let screen = display.default_screen();
    let norm = wanted.to_lowercase();
    for i in 0..display.n_monitors() {
        let Some(m) = display.monitor(i) else { continue };
        let model = m.model().map(|s| s.to_string()).unwrap_or_default();
        let make = m.manufacturer().map(|s| s.to_string()).unwrap_or_default();
        let candidates = [
            plug_name(&screen, i).unwrap_or_default(),
            model.clone(),
            format!("{make} {model}"),
            i.to_string(),
        ];
        if candidates.iter().any(|c| !c.trim().is_empty() && c.trim().to_lowercase() == norm) {
            return Some(m);
        }
    }
    warn(app, format!("monitor \"{wanted}\" not found, using the default monitor"));
    None
}

fn apply(app: &AppHandle, gw: &gtk::ApplicationWindow, theme: &NotificationTheme) {
    let (w, h) = window_size(theme);
    gw.set_size_request(w, h);
    gw.resize(w, h);

    let display = gw.display();
    let chosen = find_monitor(app, &display, theme.monitor.as_deref());
    let monitor = chosen
        .clone()
        .or_else(|| display.primary_monitor())
        .or_else(|| display.monitor(0));
    let (top, left, right) = match theme.position.as_str() {
        "top-left" => (true, true, false),
        "top-center" => (true, false, false),
        "top-right" => (true, false, true),
        "bottom-left" => (false, true, false),
        "bottom-right" => (false, false, true),
        _ => (false, false, false),
    };
    let mx = (theme.offset_x - PAD).max(0);
    let my = (theme.offset_y - PAD).max(0);

    if LAYER_SHELL.load(Ordering::SeqCst) {
        unsafe {
            let m: *mut gtk::gdk::ffi::GdkMonitor = match &chosen {
                Some(m) => m.to_glib_none().0,
                None => std::ptr::null_mut(),
            };
            gtk_layer_set_monitor(gw.upcast_ref::<gtk::Window>().to_glib_none().0, m);
        }
        gw.set_anchor(Edge::Top, top);
        gw.set_anchor(Edge::Bottom, !top);
        gw.set_layer_shell_margin(Edge::Top, if top { my } else { 0 });
        gw.set_layer_shell_margin(Edge::Bottom, if top { 0 } else { my });
        let centered = !left && !right;
        if centered && theme.offset_x != 0 {
            // No anchor = centered, which can't carry an offset; anchor left instead.
            let mon_w = monitor.as_ref().map(|m| m.geometry().width()).unwrap_or(1920);
            gw.set_anchor(Edge::Left, true);
            gw.set_anchor(Edge::Right, false);
            gw.set_layer_shell_margin(Edge::Left, ((mon_w - w) / 2 + theme.offset_x).max(0));
            gw.set_layer_shell_margin(Edge::Right, 0);
        } else {
            gw.set_anchor(Edge::Left, left);
            gw.set_anchor(Edge::Right, right);
            gw.set_layer_shell_margin(Edge::Left, if left { mx } else { 0 });
            gw.set_layer_shell_margin(Edge::Right, if right { mx } else { 0 });
        }
    } else if let Some(m) = monitor {
        let area = m.geometry();
        let x = if left {
            area.x() + mx
        } else if right {
            area.x() + area.width() - w - mx
        } else {
            area.x() + (area.width() - w) / 2 + theme.offset_x
        };
        let y = if top { area.y() + my } else { area.y() + area.height() - h - my };
        gw.move_(x, y);
    }
}
