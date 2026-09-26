mod commands;
mod db;
mod detect;
mod library;
mod models;
mod overlay;
mod settings;
mod sharing;
mod sources;

use library::AppState;
use std::sync::{Arc, RwLock};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

pub(crate) fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub(crate) fn apply_general_settings(app: &AppHandle, s: &settings::Settings) {
    let al = app.autolaunch();
    let enabled = al.is_enabled().unwrap_or(false);
    if s.general.autostart && !enabled {
        let _ = al.enable();
    } else if !s.general.autostart && enabled {
        let _ = al.disable();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open Achievement Hunter", true, None::<&str>)?;
    let test = MenuItem::with_id(app, "test", "Test notification", true, None::<&str>)?;
    let scan = MenuItem::with_id(app, "scan", "Rescan games", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &test, &scan, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip("Achievement Hunter")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id.as_ref() {
            "show" => show_main(app),
            "test" => {
                let _ = overlay::test(app, "unlock");
            }
            "scan" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = detect::rescan(&app);
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, .. } = ev {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let paths = db::Paths::new()?;
            let database = Arc::new(db::Db::open(&paths.db)?);
            let settings = database.with(db::load_settings)?;
            database.with(db::close_dangling_sessions)?;
            let start_hidden = settings.general.start_minimized
                || std::env::args().any(|a| a == "--minimized");
            app.manage(AppState { db: database, paths, settings: RwLock::new(settings.clone()) });

            let handle = app.handle().clone();
            build_tray(&handle)?;
            apply_general_settings(&handle, &settings);

            if start_hidden {
                if let Some(w) = handle.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            sharing::packs::load_all(&handle);
            overlay::init(&handle)?;
            detect::start(&handle);
            sharing::start(&handle);
            library::enrich_library_once(&handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && library::settings(window.app_handle()).general.close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_games,
            commands::get_game,
            commands::create_game,
            commands::update_game,
            commands::suggest_lists,
            commands::refresh_cover,
            commands::delete_game,
            commands::set_game_cover,
            commands::set_unlocked,
            commands::create_set,
            commands::delete_set,
            commands::set_primary_set,
            commands::save_achievement,
            commands::delete_achievement,
            commands::refresh_set,
            commands::search_lists,
            commands::preview_list,
            commands::attach_list,
            commands::list_discovered,
            commands::scan_now,
            commands::accept_discovered,
            commands::dismiss_discovered,
            commands::detector_status,
            commands::now_playing,
            commands::get_rules,
            commands::save_rules,
            commands::rules_template,
            commands::test_rules,
            commands::test_notification,
            commands::get_settings,
            commands::save_settings,
            commands::reset_settings_section,
            commands::import_sound,
            commands::import_image,
            commands::open_external,
            commands::list_collections,
            commands::save_collection,
            commands::delete_collection,
            commands::set_game_collection,
            commands::recent_unlocks,
            commands::activity_log,
            commands::get_stats,
            commands::data_paths,
            commands::my_profile,
            commands::export_profile,
            commands::export_pack,
            commands::import_file,
            commands::list_friends,
            commands::approve_friend,
            commands::remove_friend,
        ])
        .run(tauri::generate_context!())
        .expect("error while running application");
}
