//! `deps.json` — что именно установлено в каталог зависимостей.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::fsutil::write_atomic;

use super::{Tool, UpdateChannel};

pub const MANIFEST_FILE: &str = "deps.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub tools: BTreeMap<Tool, Installed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub version: String,
    /// Имя скачанного файла релиза.
    pub asset: String,
    /// SHA256 скачанного файла.
    pub sha256: String,
    pub channel: UpdateChannel,
    /// Unix-время установки, секунды.
    pub installed_at: u64,
    /// Предыдущая версия (лежит в `<tool>.prev/`) — для отката. Только у yt-dlp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Box<Installed>>,
}

impl Manifest {
    /// Повреждённый манифест не мешает работе: считаем, что ничего не установлено,
    /// и компоненты переустановятся.
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "deps manifest is corrupted, ignoring");
            Self::default()
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_FILE);
        let prev = Installed {
            version: "2026.11.30".into(),
            asset: "yt-dlp_linux.zip".into(),
            sha256: "aa".into(),
            channel: UpdateChannel::Stable,
            installed_at: 1,
            previous: None,
        };
        let current = Installed {
            version: "2026.12.06".into(),
            sha256: "bb".into(),
            installed_at: 2,
            previous: Some(Box::new(prev.clone())),
            ..prev
        };
        let mut m = Manifest::default();
        m.tools.insert(Tool::YtDlp, current);
        m.save(&path).unwrap();
        assert_eq!(Manifest::load(&path), m);
    }

    #[test]
    fn missing_or_corrupted_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_FILE);
        assert_eq!(Manifest::load(&path), Manifest::default());
        std::fs::write(&path, "{oops").unwrap();
        assert_eq!(Manifest::load(&path), Manifest::default());
    }
}
