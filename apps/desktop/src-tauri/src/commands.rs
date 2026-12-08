//! Команды, которые вызывает интерфейс через `invoke("имя_команды", {...})`.
//! Здесь только «склейка»: проверки и логика живут в `ytd-core`.

use serde::Deserialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use ytd_core::info::{AppInfo, FolderKind};
use ytd_core::paths::resolve_output_dir;
use ytd_core::settings::Settings;
use ytd_core::{ErrorCode, ErrorPayload, paths};

use crate::state::AppState;

pub type CmdResult<T> = Result<T, ErrorPayload>;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.get()
}

#[tauri::command]
pub fn update_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    Ok(state.settings.update(settings)?)
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        config_dir: state.config_dir.clone(),
        settings_file: state.settings.path().to_path_buf(),
        log_dir: state.log_dir.clone(),
        bin_dir: state.deps.bin_dir().to_path_buf(),
        system_downloads_dir: paths::system_downloads_dir(),
    }
}

/// Открывает папку в файловом менеджере ОС (создаёт её, если её ещё нет).
#[tauri::command]
pub fn open_folder(app: AppHandle, state: State<'_, AppState>, kind: FolderKind) -> CmdResult<()> {
    let dir = match kind {
        FolderKind::Downloads => {
            resolve_output_dir(None, None, &state.settings.get().downloads).path
        }
        FolderKind::Logs => state.log_dir.clone(),
        FolderKind::Config => state.config_dir.clone(),
        FolderKind::Components => state.deps.bin_dir().to_path_buf(),
    };
    std::fs::create_dir_all(&dir).map_err(|e| ytd_core::Error::io(&dir, e))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| ErrorPayload::new(ErrorCode::Internal, e.to_string()))
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

/// Запись в общий лог из интерфейса (ошибки React, необработанные исключения).
#[tauri::command]
pub fn log_from_ui(level: UiLogLevel, message: String) {
    match level {
        UiLogLevel::Error => tracing::error!(target: "ui", "{message}"),
        UiLogLevel::Warn => tracing::warn!(target: "ui", "{message}"),
        UiLogLevel::Info => tracing::info!(target: "ui", "{message}"),
        UiLogLevel::Debug => tracing::debug!(target: "ui", "{message}"),
    }
}
