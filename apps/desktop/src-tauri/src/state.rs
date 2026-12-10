use std::path::PathBuf;
use std::sync::Arc;

use ytd_core::account::AccountStore;
use ytd_core::deps::{DependencyManager, Tool};
use ytd_core::history::HistoryStore;
use ytd_core::jobs::DownloadQueue;
use ytd_core::settings::SettingsStore;
use ytd_core::ytdlp::ToolPaths;
use ytd_core::{Error, Result};

/// Общее состояние приложения, доступное во всех командах через `State<AppState>`.
pub struct AppState {
    pub settings: SettingsStore,
    pub deps: DependencyManager,
    pub queue: Arc<DownloadQueue>,
    /// Вход в аккаунт YouTube (этап 7).
    pub account: AccountStore,
    /// История загрузок (этап 8).
    pub history: HistoryStore,
    pub config_dir: PathBuf,
    pub log_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl AppState {
    /// Пути к программам для yt-dlp с учётом настроек (свои или системные) и вход в аккаунт:
    /// cookies получают все запуски yt-dlp — предпросмотр, поиск, плейлисты, скачивание.
    /// yt-dlp и ffmpeg обязательны; без Deno yt-dlp работает, но YouTube отдаёт меньше форматов.
    pub fn tool_paths(&self) -> Result<ToolPaths> {
        let settings = self.settings.get().dependencies;
        let find = |tool: Tool| self.deps.resolve(tool, settings.source(tool));
        let missing = |tool: Tool| Error::NotFound(format!("{} is not installed", tool.name()));
        Ok(ToolPaths {
            ytdlp: find(Tool::YtDlp).ok_or_else(|| missing(Tool::YtDlp))?,
            ffmpeg: Some(find(Tool::Ffmpeg).ok_or_else(|| missing(Tool::Ffmpeg))?),
            deno: find(Tool::Deno),
            cache_dir: Some(self.cache_dir.clone()),
            cookies: self.account.cookies(),
        })
    }
}
