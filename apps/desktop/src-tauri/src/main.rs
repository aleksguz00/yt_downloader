// В релизной сборке на Windows не открывать рядом с окном консоль.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod app_update;
mod commands;
mod deps;
mod history;
mod jobs;
mod search;
mod state;

use std::sync::{Arc, Mutex};

use tauri::{Manager, RunEvent};
use ytd_core::account::AccountStore;
use ytd_core::deps::DependencyManager;
use ytd_core::history::HistoryStore;
use ytd_core::jobs::DownloadQueue;
use ytd_core::logging::{self, LogGuard};
use ytd_core::settings::SettingsStore;

use crate::state::AppState;

/// Держит буфер логов до выхода, чтобы последние строки успели записаться.
struct LogGuardSlot(Mutex<Option<LogGuard>>);

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(app_update::AppUpdateState::default())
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
            let data_dir = paths.app_local_data_dir()?;
            let deps = DependencyManager::new(data_dir.join("bin"))?;
            // Не в каталоге настроек: %LOCALAPPDATA% на Windows не синхронизируется между
            // компьютерами (в отличие от Roaming), а cookies не должны уезжать с этого.
            let account = AccountStore::open(&data_dir.join("account"));
            // Тоже не в Roaming: в истории — пути к файлам на этом компьютере.
            let history = HistoryStore::open(&data_dir);
            let queue = DownloadQueue::new(
                Arc::new(jobs::TauriJobEnv(app.handle().clone())),
                tauri::async_runtime::handle().inner().clone(),
            );
            app.manage(AppState {
                settings,
                deps,
                queue,
                account,
                history,
                config_dir,
                log_dir,
                cache_dir: paths.app_cache_dir()?.join("yt-dlp"),
            });
            deps::spawn_background_checks(app.handle().clone());
            app_update::spawn_background_checks(app.handle().clone());
            history::handle_clicks(app.handle());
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
            app_update::app_update_status,
            app_update::app_update_check,
            app_update::app_update_install,
            jobs::probe_url,
            jobs::jobs_list,
            jobs::jobs_add,
            jobs::jobs_add_many,
            jobs::playlist_plan,
            jobs::jobs_cancel,
            jobs::jobs_retry,
            jobs::jobs_remove,
            jobs::jobs_clear_finished,
            jobs::jobs_open,
            jobs::jobs_reveal,
            history::history_list,
            history::history_remove,
            history::history_clear,
            history::history_retry,
            history::history_open,
            history::history_reveal,
            history::notify,
            search::feed_page,
            account::account_status,
            account::account_browsers,
            account::account_login,
            account::account_check,
            account::account_logout,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Tauri application");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            tracing::info!("app exiting");
            // Иначе yt-dlp и ffmpeg продолжили бы качать после закрытия окна.
            if let Some(state) = app.try_state::<AppState>() {
                state.queue.kill_all();
            }
            if let Some(slot) = app.try_state::<LogGuardSlot>() {
                drop(slot.0.lock().ok().and_then(|mut g| g.take()));
            }
        }
    });
}
