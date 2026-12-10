//! Настройки приложения: модель, значения по умолчанию, хранение в JSON-файле.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::deps::{Tool, ToolSource, UpdateChannel};
use crate::fsutil::write_atomic;
use crate::{Error, Result};

pub const SETTINGS_FILE: &str = "settings.json";
pub const MIN_PARALLEL: u8 = 1;
pub const MAX_PARALLEL: u8 = 8;
pub const MAX_CHECK_INTERVAL_HOURS: u32 = 24 * 7;

/// Все настройки приложения.
///
/// `#[serde(default)]` на структурах: если в файле нет поля (старая версия
/// приложения), берётся значение по умолчанию — файл не «ломается» при обновлениях.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub downloads: DownloadSettings,
    pub dependencies: DependencySettings,
    /// Проверять при запуске, не вышла ли новая версия приложения (UPD-6).
    pub check_app_updates: bool,
    /// Системное уведомление, когда загрузки закончились, а окно приложения не активно (GEN-5).
    pub notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            theme: Theme::System,
            downloads: DownloadSettings::default(),
            dependencies: DependencySettings::default(),
            check_app_updates: true,
            notifications: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Language {
    /// Язык системы (русский, если система на русском, иначе английский).
    System,
    Ru,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DownloadSettings {
    /// Папка по умолчанию. `None` — системная папка «Загрузки» (DL-4).
    pub default_dir: Option<PathBuf>,
    /// Что скачивать по умолчанию (DL-2).
    pub mode: DownloadMode,
    /// Максимальная высота кадра, например 1080. `None` — лучшее доступное (DL-3, DL-3a).
    pub max_height: Option<u32>,
    /// Что делать, если файл уже существует (DL-7).
    pub on_file_exists: FileExistsPolicy,
    /// Сколько загрузок идёт одновременно (DL-6).
    pub max_parallel: u8,
    /// Контейнер для видео (DL-3b).
    pub container: Container,
    /// Формат для режима «Только аудио» (DL-3b).
    pub audio_format: AudioFormat,
    /// Предпочтение кодека (DL-3c).
    pub codec: CodecPreference,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            default_dir: None,
            mode: DownloadMode::VideoAudio,
            max_height: None,
            on_file_exists: FileExistsPolicy::Rename,
            max_parallel: 3,
            container: Container::Mp4,
            audio_format: AudioFormat::Mp3,
            codec: CodecPreference::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadMode {
    /// Видео со звуком.
    VideoAudio,
    /// Только аудио.
    AudioOnly,
    /// Только видеодорожка, без звука.
    VideoOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Container {
    Mp4,
    Mkv,
    Webm,
}

impl Container {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AudioFormat {
    Mp3,
    M4a,
    Opus,
    Flac,
}

impl AudioFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
            Self::Flac => "flac",
        }
    }
}

/// Какие кодеки предпочитать (DL-3c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CodecPreference {
    /// H.264, когда он есть в нужном разрешении (обычно до 1080p), иначе VP9/AV1.
    Auto,
    /// Всегда H.264 + AAC — играет везде, но обычно не выше 1080p.
    Compatibility,
    /// Лучшее сжатие (AV1/VP9) — меньше файл, нужен современный плеер.
    Quality,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FileExistsPolicy {
    /// Добавить суффикс « (1)», « (2)»…
    Rename,
    Overwrite,
    Skip,
}

/// Внешние программы: откуда брать и как обновлять (UPD-1…UPD-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DependencySettings {
    pub ytdlp_source: ToolSource,
    pub ffmpeg_source: ToolSource,
    pub deno_source: ToolSource,
    pub ytdlp_channel: UpdateChannel,
    /// Ставить обновления yt-dlp автоматически.
    pub auto_update_ytdlp: bool,
    /// Как часто проверять обновления, часы. 0 — только при запуске.
    pub check_interval_hours: u32,
}

impl Default for DependencySettings {
    fn default() -> Self {
        Self {
            ytdlp_source: ToolSource::Managed,
            ffmpeg_source: ToolSource::Managed,
            deno_source: ToolSource::Managed,
            ytdlp_channel: UpdateChannel::Stable,
            auto_update_ytdlp: true,
            check_interval_hours: 12,
        }
    }
}

impl DependencySettings {
    pub fn source(&self, tool: Tool) -> ToolSource {
        match tool {
            Tool::YtDlp => self.ytdlp_source,
            Tool::Ffmpeg => self.ffmpeg_source,
            Tool::Deno => self.deno_source,
        }
    }

    /// Канал обновлений есть только у yt-dlp; остальные — всегда последний релиз.
    pub fn channel(&self, tool: Tool) -> UpdateChannel {
        match tool {
            Tool::YtDlp => self.ytdlp_channel,
            Tool::Ffmpeg | Tool::Deno => UpdateChannel::Stable,
        }
    }
}

impl Settings {
    /// Проверка настроек, пришедших из UI. Ошибка — если значение недопустимо.
    pub fn validate(&self) -> Result<()> {
        let d = &self.downloads;
        if !(MIN_PARALLEL..=MAX_PARALLEL).contains(&d.max_parallel) {
            return Err(Error::InvalidSettings(format!(
                "maxParallel must be in {MIN_PARALLEL}..={MAX_PARALLEL}, got {}",
                d.max_parallel
            )));
        }
        if let Some(dir) = &d.default_dir
            && !dir.is_absolute()
        {
            return Err(Error::InvalidSettings(format!(
                "defaultDir must be an absolute path, got {}",
                dir.display()
            )));
        }
        if d.max_height == Some(0) {
            return Err(Error::InvalidSettings("maxHeight must be > 0".into()));
        }
        if self.dependencies.check_interval_hours > MAX_CHECK_INTERVAL_HOURS {
            return Err(Error::InvalidSettings(format!(
                "checkIntervalHours must be <= {MAX_CHECK_INTERVAL_HOURS}"
            )));
        }
        Ok(())
    }

    /// Исправляет недопустимые значения из файла (файл могли отредактировать руками),
    /// вместо того чтобы отказываться запускаться.
    fn normalized(mut self) -> Self {
        let d = &mut self.downloads;
        d.max_parallel = d.max_parallel.clamp(MIN_PARALLEL, MAX_PARALLEL);
        if d.default_dir.as_deref().is_some_and(|p| !p.is_absolute()) {
            d.default_dir = None;
        }
        if d.max_height == Some(0) {
            d.max_height = None;
        }
        let deps = &mut self.dependencies;
        deps.check_interval_hours = deps.check_interval_hours.min(MAX_CHECK_INTERVAL_HOURS);
        self
    }
}

/// Хранилище настроек: держит актуальную копию в памяти и сохраняет в JSON.
/// Потокобезопасно — можно разделять между командами Tauri.
#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    current: RwLock<Settings>,
}

impl SettingsStore {
    /// Открывает (или создаёт) хранилище в каталоге настроек приложения.
    /// Повреждённый файл не роняет приложение: он переименовывается в
    /// `settings.corrupted.json`, а настройки сбрасываются на значения по умолчанию.
    pub fn open(config_dir: &Path) -> Result<Self> {
        fs::create_dir_all(config_dir).map_err(|e| Error::io(config_dir, e))?;
        let path = config_dir.join(SETTINGS_FILE);
        let settings = Self::load(&path);
        Ok(Self {
            path,
            current: RwLock::new(settings),
        })
    }

    fn load(path: &Path) -> Settings {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::info!("settings file not found, using defaults");
                return Settings::default();
            }
            Err(e) => {
                tracing::warn!(error = %e, "cannot read settings file, using defaults");
                return Settings::default();
            }
        };
        match serde_json::from_str::<Settings>(&raw) {
            Ok(settings) => settings.normalized(),
            Err(e) => {
                let backup = path.with_file_name("settings.corrupted.json");
                tracing::warn!(error = %e, backup = %backup.display(), "settings file is corrupted, resetting to defaults");
                if let Err(e) = fs::rename(path, &backup) {
                    tracing::warn!(error = %e, "cannot back up corrupted settings file");
                }
                Settings::default()
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn get(&self) -> Settings {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Проверяет, сохраняет на диск и только потом применяет новые настройки.
    pub fn update(&self, new: Settings) -> Result<Settings> {
        new.validate()?;
        let mut current = self.current.write().unwrap_or_else(|e| e.into_inner());
        write_atomic(&self.path, &serde_json::to_vec_pretty(&new)?)?;
        *current = new.clone();
        tracing::info!("settings saved");
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abs_dir() -> PathBuf {
        std::env::temp_dir().join("ytd-test")
    }

    #[test]
    fn defaults_are_valid() {
        Settings::default().validate().unwrap();
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(dir.path()).unwrap();
        assert_eq!(store.get(), Settings::default());
    }

    #[test]
    fn update_persists_between_opens() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(dir.path()).unwrap();
        let mut s = store.get();
        s.theme = Theme::Dark;
        s.downloads.default_dir = Some(abs_dir());
        s.downloads.max_height = Some(1080);
        store.update(s.clone()).unwrap();

        let reopened = SettingsStore::open(dir.path()).unwrap();
        assert_eq!(reopened.get(), s);
    }

    #[test]
    fn invalid_update_is_rejected_and_not_applied() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(dir.path()).unwrap();
        let mut s = store.get();
        s.downloads.max_parallel = 0;
        assert!(matches!(store.update(s), Err(Error::InvalidSettings(_))));

        let mut s = store.get();
        s.downloads.default_dir = Some(PathBuf::from("relative/dir"));
        assert!(store.update(s).is_err());

        assert_eq!(store.get(), Settings::default());
    }

    #[test]
    fn corrupted_file_is_backed_up_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(SETTINGS_FILE), "{ not json").unwrap();
        let store = SettingsStore::open(dir.path()).unwrap();
        assert_eq!(store.get(), Settings::default());
        assert!(dir.path().join("settings.corrupted.json").exists());
    }

    #[test]
    fn partial_file_fills_missing_fields_and_normalizes() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(SETTINGS_FILE),
            r#"{ "theme": "light", "downloads": { "maxParallel": 99 } }"#,
        )
        .unwrap();
        let s = SettingsStore::open(dir.path()).unwrap().get();
        assert_eq!(s.theme, Theme::Light);
        assert_eq!(s.language, Language::System);
        assert_eq!(s.downloads.max_parallel, MAX_PARALLEL);
        assert_eq!(s.downloads.mode, DownloadMode::VideoAudio);
    }
}
