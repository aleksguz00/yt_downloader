use std::path::PathBuf;

use ytd_core::settings::SettingsStore;

/// Общее состояние приложения, доступное во всех командах через `State<AppState>`.
pub struct AppState {
    pub settings: SettingsStore,
    pub config_dir: PathBuf,
    pub log_dir: PathBuf,
}
