// В релизной сборке на Windows не открывать рядом с окном консоль.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod deps;
mod state;

use std::sync::Mutex;

use tauri::{Manager, RunEvent};
use ytd_core::deps::DependencyManager;
use ytd_core::logging::{self, LogGuard};
use ytd_core::settings::SettingsStore;

use crate::state::AppState;

/// Держит буфер логов до выхода, чтобы последние строки успели записаться.
struct LogGuardSlot(Mutex<Option<LogGuard>>);

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = app.path();
            let config_dir = paths.app_config_dir()?;
            let log_dir = paths.app_log_dir()?;

            // Без логов приложение работать может — не падаем, а сообщаем в stderr.
            let guard = logging::init(&log_dir)
                .inspect_err(|e| eprintln!("logging disabled: {e}"))
                .ok();
            app.manage(LogGuardSlot(Mutex::new(guard)));

            tracing::info!(
                version = env!("CARGO_PKG_VERSION"),
                os = std::env::consts::OS,
                arch = std::env::consts::ARCH,
                "app starting"
            );

            let settings = SettingsStore::open(&config_dir)?;
            let deps = DependencyManager::new(paths.app_local_data_dir()?.join("bin"))?;
            app.manage(AppState {
                settings,
                deps,
                config_dir,
                log_dir,
            });
            deps::spawn_background_checks(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::update_settings,
            commands::get_app_info,
            commands::open_folder,
            commands::log_from_ui,
            deps::deps_overview,
            deps::deps_check_updates,
            deps::deps_install,
            deps::deps_install_missing,
            deps::deps_rollback,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Tauri application");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            tracing::info!("app exiting");
            if let Some(slot) = app.try_state::<LogGuardSlot>() {
                drop(slot.0.lock().ok().and_then(|mut g| g.take()));
            }
        }
    });
}
