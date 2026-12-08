//! Сведения о приложении для экрана «О программе».

use std::path::PathBuf;

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppInfo {
    pub version: String,
    /// `linux`, `windows`, `macos`.
    pub os: String,
    /// `x86_64`, `aarch64`…
    pub arch: String,
    pub config_dir: PathBuf,
    pub settings_file: PathBuf,
    pub log_dir: PathBuf,
    /// Каталог скачанных компонентов (yt-dlp, ffmpeg, Deno).
    pub bin_dir: PathBuf,
    /// Системная папка «Загрузки» — используется, если папка по умолчанию не задана.
    pub system_downloads_dir: PathBuf,
}

/// Папки, которые UI может попросить открыть в файловом менеджере.
/// Перечисление вместо произвольного пути — чтобы UI не мог открыть что угодно.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FolderKind {
    /// Папка загрузок по умолчанию (из настроек или системная).
    Downloads,
    Logs,
    Config,
    /// Каталог компонентов (yt-dlp, ffmpeg, Deno).
    Components,
}
