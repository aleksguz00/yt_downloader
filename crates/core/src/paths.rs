//! Системные папки и выбор папки сохранения.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::settings::DownloadSettings;

/// Системная папка «Загрузки»:
/// Linux — `XDG_DOWNLOAD_DIR` (обычно `~/Downloads` или `~/Загрузки`),
/// Windows — Known Folder «Downloads».
/// Если ОС её не сообщает — `~/Downloads`.
pub fn system_downloads_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Откуда взялась папка сохранения — UI показывает это пользователю.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OutputDirSource {
    Item,
    List,
    Settings,
    SystemDownloads,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResolvedDir {
    pub path: PathBuf,
    pub source: OutputDirSource,
}

/// Папка сохранения по цепочке приоритетов (docs/REQUIREMENTS.md, раздел DL):
/// папка элемента → папка списка/плейлиста → папка из настроек → системные «Загрузки».
pub fn resolve_output_dir(
    item: Option<&Path>,
    list: Option<&Path>,
    settings: &DownloadSettings,
) -> ResolvedDir {
    let (path, source) = if let Some(p) = item {
        (p.to_path_buf(), OutputDirSource::Item)
    } else if let Some(p) = list {
        (p.to_path_buf(), OutputDirSource::List)
    } else if let Some(p) = &settings.default_dir {
        (p.clone(), OutputDirSource::Settings)
    } else {
        (system_downloads_dir(), OutputDirSource::SystemDownloads)
    };
    ResolvedDir { path, source }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_chain() {
        let item = PathBuf::from("/item");
        let list = PathBuf::from("/list");
        let mut settings = DownloadSettings {
            default_dir: Some(PathBuf::from("/settings")),
            ..Default::default()
        };

        let r = resolve_output_dir(Some(&item), Some(&list), &settings);
        assert_eq!((r.path, r.source), (item, OutputDirSource::Item));

        let r = resolve_output_dir(None, Some(&list), &settings);
        assert_eq!((r.path, r.source), (list, OutputDirSource::List));

        let r = resolve_output_dir(None, None, &settings);
        assert_eq!(r.source, OutputDirSource::Settings);

        settings.default_dir = None;
        let r = resolve_output_dir(None, None, &settings);
        assert_eq!(r.source, OutputDirSource::SystemDownloads);
        assert_eq!(r.path, system_downloads_dir());
    }

    #[test]
    fn system_downloads_dir_is_not_empty() {
        assert!(!system_downloads_dir().as_os_str().is_empty());
    }
}
