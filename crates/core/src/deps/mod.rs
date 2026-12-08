//! Менеджер зависимостей: yt-dlp, ffmpeg, Deno.
//!
//! Каталог (`bin_dir`, внутри данных приложения):
//! ```text
//! bin/
//!   deps.json        что установлено (manifest.rs)
//!   yt-dlp/          текущая версия (распакованная сборка)
//!   yt-dlp.prev/     предыдущая версия — для отката (только yt-dlp)
//!   ffmpeg/          ffmpeg + ffprobe (+ DLL на Windows)
//!   deno/            deno
//!   .tmp/            скачиваемые архивы
//! ```
//! Установка: скачать → сверить SHA256 → распаковать в `<tool>.new/` → запустить
//! `--version` → только после этого заменить текущую версию (переименованием каталогов).
//! Сломанная загрузка или неработающая сборка не трогают установленную версию.

mod archive;
mod download;
mod github;
pub mod manifest;
pub mod platform;
mod version;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::fsutil::{remove_any, set_executable, unix_now};
use crate::process::run_capture;
use crate::settings::DependencySettings;
use crate::{Error, Result};

use self::manifest::{Installed, MANIFEST_FILE, Manifest};
use self::platform::{Platform, ToolSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Tool {
    YtDlp,
    Ffmpeg,
    Deno,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::YtDlp, Tool::Ffmpeg, Tool::Deno];

    /// Имя каталога в `bin/` и имя программы в PATH.
    pub fn name(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::Ffmpeg => "ffmpeg",
            Tool::Deno => "deno",
        }
    }

    /// Хранить ли предыдущую версию для отката (UPD-4). Только yt-dlp: именно его
    /// обновления могут что-то сломать, а ffmpeg/Deno занимают много места.
    fn keeps_previous(self) -> bool {
        self == Tool::YtDlp
    }
}

/// Откуда брать инструмент.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolSource {
    /// Скачанный и обновляемый приложением.
    Managed,
    /// Установленный в системе (найденный в PATH); приложение его не обновляет.
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UpdateChannel {
    Stable,
    /// Ночные сборки yt-dlp: исправления для YouTube появляются в них раньше.
    Nightly,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolStatus {
    pub tool: Tool,
    pub source: ToolSource,
    /// Инструмент готов к работе.
    pub installed: bool,
    /// Путь к исполняемому файлу, который будет использоваться.
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    /// Канал установленной версии (для встроенного yt-dlp).
    pub channel: Option<UpdateChannel>,
    /// Найденная в системе программа (показывается, даже если выбран встроенный вариант).
    pub system_path: Option<PathBuf>,
    /// Последняя версия по результатам проверки обновлений.
    pub latest_version: Option<String>,
    /// Размер скачивания последней версии, байты.
    #[ts(type = "number | null")]
    pub latest_size: Option<u64>,
    pub update_available: bool,
    /// Версия, на которую можно откатиться.
    pub previous_version: Option<String>,
    /// Проблема с инструментом или с проверкой обновлений.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DepsOverview {
    pub tools: Vec<ToolStatus>,
    /// Unix-время последней проверки обновлений, секунды.
    #[ts(type = "number | null")]
    pub last_check: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InstallPhase {
    Downloading,
    Extracting,
    Testing,
    Done,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InstallProgress {
    pub tool: Tool,
    pub phase: InstallPhase,
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
}

/// Последний релиз инструмента на GitHub.
#[derive(Debug, Clone)]
struct Latest {
    version: String,
    asset: github::Asset,
    checksums_url: Option<String>,
}

pub struct DependencyManager {
    bin_dir: PathBuf,
    platform: Platform,
    client: reqwest::Client,
    manifest: Mutex<Manifest>,
    latest: Mutex<HashMap<(Tool, UpdateChannel), Latest>>,
    check_errors: Mutex<HashMap<Tool, String>>,
    last_check: Mutex<Option<u64>>,
    /// Одна операция (установка/откат) на инструмент за раз.
    op_locks: HashMap<Tool, tokio::sync::Mutex<()>>,
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// Первый запуск свежей сборки бывает медленным (антивирус на Windows).
const TEST_TIMEOUT: Duration = Duration::from_secs(90);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl DependencyManager {
    pub fn new(bin_dir: PathBuf) -> Result<Self> {
        let platform = Platform::current()?;
        std::fs::create_dir_all(&bin_dir).map_err(|e| Error::io(&bin_dir, e))?;
        let manifest = Manifest::load(&bin_dir.join(MANIFEST_FILE));
        Ok(Self {
            platform,
            client: crate::http::client()?,
            manifest: Mutex::new(manifest),
            latest: Mutex::default(),
            check_errors: Mutex::default(),
            last_check: Mutex::default(),
            op_locks: Tool::ALL
                .into_iter()
                .map(|t| (t, tokio::sync::Mutex::new(())))
                .collect(),
            bin_dir,
        })
    }

    pub fn bin_dir(&self) -> &Path {
        &self.bin_dir
    }

    fn spec(&self, tool: Tool, channel: UpdateChannel) -> Result<ToolSpec> {
        platform::spec(tool, channel, self.platform)
    }

    fn tool_dir(&self, tool: Tool, suffix: &str) -> PathBuf {
        self.bin_dir.join(format!("{}{suffix}", tool.name()))
    }

    fn managed_exe(&self, tool: Tool) -> Option<PathBuf> {
        let spec = self.spec(tool, UpdateChannel::Stable).ok()?;
        Some(self.tool_dir(tool, "").join(spec.exe))
    }

    fn installed(&self, tool: Tool) -> Option<Installed> {
        let entry = lock(&self.manifest).tools.get(&tool).cloned()?;
        self.managed_exe(tool)?.is_file().then_some(entry)
    }

    /// Путь к исполняемому файлу инструмента с учётом выбранного источника.
    /// Его будет использовать запуск загрузок (этап 3).
    pub fn resolve(&self, tool: Tool, source: ToolSource) -> Option<PathBuf> {
        match source {
            ToolSource::Managed => self.managed_exe(tool).filter(|p| p.is_file()),
            ToolSource::System => which::which(tool.name()).ok(),
        }
    }

    /// Состояние всех инструментов для экрана «Компоненты».
    pub async fn overview(&self, settings: &DependencySettings) -> DepsOverview {
        let (a, b, c) = tokio::join!(
            self.status(Tool::YtDlp, settings),
            self.status(Tool::Ffmpeg, settings),
            self.status(Tool::Deno, settings),
        );
        DepsOverview {
            tools: vec![a, b, c],
            last_check: *lock(&self.last_check),
        }
    }

    async fn status(&self, tool: Tool, settings: &DependencySettings) -> ToolStatus {
        let source = settings.source(tool);
        let wanted_channel = settings.channel(tool);
        let system_path = which::which(tool.name()).ok();
        let latest = lock(&self.latest).get(&(tool, wanted_channel)).cloned();
        let mut status = ToolStatus {
            tool,
            source,
            installed: false,
            path: None,
            version: None,
            channel: None,
            system_path: system_path.clone(),
            latest_version: latest.as_ref().map(|l| l.version.clone()),
            latest_size: latest.as_ref().map(|l| l.asset.size),
            update_available: false,
            previous_version: None,
            error: lock(&self.check_errors).get(&tool).cloned(),
        };

        match source {
            ToolSource::Managed => {
                if let Some(inst) = self.installed(tool) {
                    status.installed = true;
                    status.path = self.managed_exe(tool);
                    status.channel = Some(inst.channel);
                    status.update_available = tool != Tool::Ffmpeg
                        && latest.as_ref().is_some_and(|l| {
                            version::is_newer(&l.version, &inst.version)
                                || inst.channel != wanted_channel
                        });
                    status.previous_version = inst
                        .previous
                        .as_ref()
                        .filter(|_| self.tool_dir(tool, ".prev").is_dir())
                        .map(|p| p.version.clone());
                    status.version = Some(inst.version);
                }
            }
            ToolSource::System => {
                // Системные инструменты не обновляем — и ошибки проверки обновлений к ним не относятся.
                status.error = None;
                status.latest_version = None;
                status.latest_size = None;
                match system_path {
                    None => status.error = Some(format!("{} not found in PATH", tool.name())),
                    Some(path) => {
                        match run_capture(&path, version::version_args(tool), PROBE_TIMEOUT).await {
                            Ok(out) => {
                                status.installed = true;
                                status.version = version::parse_probe(tool, &out);
                            }
                            Err(e) => status.error = Some(e.to_string()),
                        }
                        status.path = Some(path);
                    }
                }
            }
        }
        status
    }

    /// Узнаёт последние версии встроенных инструментов (UPD-2). Ошибки сохраняются
    /// по каждому инструменту отдельно и видны в `overview`.
    pub async fn check_updates(&self, settings: &DependencySettings) {
        let check = |tool: Tool| async move {
            if settings.source(tool) != ToolSource::Managed {
                return None;
            }
            Some(self.fetch_latest(tool, settings.channel(tool)).await)
        };
        let (a, b, c) = tokio::join!(check(Tool::YtDlp), check(Tool::Ffmpeg), check(Tool::Deno));
        for (tool, result) in [(Tool::YtDlp, a), (Tool::Ffmpeg, b), (Tool::Deno, c)] {
            match result {
                None => {}
                Some(Ok(latest)) => {
                    lock(&self.check_errors).remove(&tool);
                    lock(&self.latest).insert((tool, settings.channel(tool)), latest);
                }
                Some(Err(e)) => {
                    tracing::warn!(tool = tool.name(), error = %e, "update check failed");
                    lock(&self.check_errors).insert(tool, e.to_string());
                }
            }
        }
        *lock(&self.last_check) = Some(unix_now());
    }

    async fn fetch_latest(&self, tool: Tool, channel: UpdateChannel) -> Result<Latest> {
        let spec = self.spec(tool, channel)?;
        let release = github::latest_release(&self.client, spec.repo).await?;
        let asset = release.asset(&spec.asset).cloned().ok_or_else(|| {
            Error::UnsupportedPlatform(format!("{} ({})", tool.name(), spec.asset))
        })?;
        let version = match tool {
            Tool::YtDlp => release.tag_name.clone(),
            Tool::Deno => release.tag_name.trim_start_matches('v').to_owned(),
            // У сборок ffmpeg нет номеров версий (ежедневные сборки master) — версия = дата сборки.
            Tool::Ffmpeg => asset.updated_at.get(..10).unwrap_or("latest").to_owned(),
        };
        let checksums_url = release
            .asset(&spec.checksums_asset)
            .map(|a| a.browser_download_url.clone());
        Ok(Latest {
            version,
            asset,
            checksums_url,
        })
    }

    async fn expected_sha256(&self, latest: &Latest) -> Result<String> {
        if let Some(sha) = latest.asset.sha256() {
            return Ok(sha);
        }
        let url = latest.checksums_url.as_deref().ok_or_else(|| {
            Error::NotFound(format!("no checksum published for {}", latest.asset.name))
        })?;
        let text = github::fetch_text(&self.client, url).await?;
        github::find_checksum(&text, &latest.asset.name).ok_or_else(|| {
            Error::NotFound(format!("no checksum published for {}", latest.asset.name))
        })
    }

    /// Устанавливает (или обновляет до последней версии) встроенный инструмент.
    pub async fn install(
        &self,
        tool: Tool,
        settings: &DependencySettings,
        on_progress: &(dyn Fn(InstallProgress) + Send + Sync),
    ) -> Result<String> {
        let _op = self.op_locks[&tool]
            .try_lock()
            .map_err(|_| Error::Busy(tool.name().into()))?;
        let channel = settings.channel(tool);
        let spec = self.spec(tool, channel)?;
        let latest = self.fetch_latest(tool, channel).await?;
        lock(&self.latest).insert((tool, channel), latest.clone());
        let sha256 = self.expected_sha256(&latest).await?;
        tracing::info!(tool = tool.name(), version = %latest.version, "installing");

        let tmp_dir = self.bin_dir.join(".tmp");
        std::fs::create_dir_all(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        let archive_path = tmp_dir.join(&latest.asset.name);
        let new_dir = self.tool_dir(tool, ".new");

        let result = self
            .install_inner(
                tool,
                &spec,
                &latest,
                &sha256,
                &archive_path,
                &new_dir,
                on_progress,
            )
            .await;
        // Временные файлы удаляем в любом случае.
        let _ = remove_any(&archive_path);
        let _ = remove_any(&new_dir);

        match result {
            Ok(()) => {
                self.record_install(tool, &latest, sha256, channel)?;
                lock(&self.check_errors).remove(&tool);
                on_progress(InstallProgress {
                    tool,
                    phase: InstallPhase::Done,
                    downloaded: latest.asset.size,
                    total: Some(latest.asset.size),
                });
                tracing::info!(tool = tool.name(), version = %latest.version, "installed");
                Ok(latest.version)
            }
            Err(e) => {
                tracing::error!(tool = tool.name(), error = %e, "install failed");
                Err(e)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn install_inner(
        &self,
        tool: Tool,
        spec: &ToolSpec,
        latest: &Latest,
        sha256: &str,
        archive_path: &Path,
        new_dir: &Path,
        on_progress: &(dyn Fn(InstallProgress) + Send + Sync),
    ) -> Result<()> {
        let progress = |phase, downloaded, total| {
            on_progress(InstallProgress {
                tool,
                phase,
                downloaded,
                total,
            })
        };

        // 1. Скачать и сверить SHA256.
        download::download_verified(
            &self.client,
            &latest.asset.browser_download_url,
            archive_path,
            sha256,
            |done, total| progress(InstallPhase::Downloading, done, total),
        )
        .await?;

        // 2. Распаковать в <tool>.new/ (в отдельном потоке: это блокирующая работа).
        progress(
            InstallPhase::Extracting,
            latest.asset.size,
            Some(latest.asset.size),
        );
        remove_any(new_dir)?;
        let (archive, kind, dest) = (archive_path.to_owned(), spec.archive, new_dir.to_owned());
        let count = tokio::task::spawn_blocking(move || {
            archive::extract(&archive, kind, &dest, |entry| {
                platform::map_entry(tool, entry)
            })
        })
        .await
        .map_err(|e| Error::Archive(e.to_string()))??;
        let exe = new_dir.join(&spec.exe);
        if count == 0 || !exe.is_file() {
            return Err(Error::Archive(format!(
                "{} not found in {}",
                spec.exe, latest.asset.name
            )));
        }
        set_executable(&exe)?;
        if tool == Tool::Ffmpeg {
            set_executable(&new_dir.join(self.platform.exe("ffprobe")))?;
        }

        // 3. Убедиться, что новая версия запускается.
        progress(
            InstallPhase::Testing,
            latest.asset.size,
            Some(latest.asset.size),
        );
        run_capture(&exe, version::version_args(tool), TEST_TIMEOUT).await?;

        // 4. Заменить текущую версию.
        self.swap_in(tool, new_dir)
    }

    fn swap_in(&self, tool: Tool, new_dir: &Path) -> Result<()> {
        let current = self.tool_dir(tool, "");
        let rename =
            |from: &Path, to: &Path| std::fs::rename(from, to).map_err(|e| Error::io(from, e));
        let aside = if tool.keeps_previous() {
            self.tool_dir(tool, ".prev")
        } else {
            self.tool_dir(tool, ".old")
        };
        let had_current = current.exists();
        if had_current {
            remove_any(&aside)?;
            rename(&current, &aside)?;
        }
        if let Err(e) = rename(new_dir, &current) {
            if had_current {
                let _ = rename(&aside, &current);
            }
            return Err(e);
        }
        if !tool.keeps_previous() {
            let _ = remove_any(&aside);
        }
        Ok(())
    }

    fn record_install(
        &self,
        tool: Tool,
        latest: &Latest,
        sha256: String,
        channel: UpdateChannel,
    ) -> Result<()> {
        let mut manifest = lock(&self.manifest);
        let previous = manifest
            .tools
            .remove(&tool)
            .filter(|_| tool.keeps_previous())
            .map(|mut old| {
                old.previous = None;
                Box::new(old)
            });
        manifest.tools.insert(
            tool,
            Installed {
                version: latest.version.clone(),
                asset: latest.asset.name.clone(),
                sha256,
                channel,
                installed_at: unix_now(),
                previous,
            },
        );
        manifest.save(&self.bin_dir.join(MANIFEST_FILE))
    }

    /// Откат на предыдущую версию (UPD-4). Повторный откат возвращает новую версию обратно.
    pub async fn rollback(&self, tool: Tool) -> Result<String> {
        let _op = self.op_locks[&tool]
            .try_lock()
            .map_err(|_| Error::Busy(tool.name().into()))?;
        let current_dir = self.tool_dir(tool, "");
        let prev_dir = self.tool_dir(tool, ".prev");
        let swap_dir = self.tool_dir(tool, ".swap");

        let mut manifest = lock(&self.manifest);
        let mut current = manifest
            .tools
            .get(&tool)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("{} is not installed", tool.name())))?;
        let mut previous = current
            .previous
            .take()
            .filter(|_| prev_dir.is_dir())
            .ok_or_else(|| Error::NotFound(format!("no previous {} version", tool.name())))?;

        let rename =
            |from: &Path, to: &Path| std::fs::rename(from, to).map_err(|e| Error::io(from, e));
        remove_any(&swap_dir)?;
        rename(&current_dir, &swap_dir)?;
        if let Err(e) = rename(&prev_dir, &current_dir) {
            let _ = rename(&swap_dir, &current_dir);
            return Err(e);
        }
        rename(&swap_dir, &prev_dir)?;

        let version = previous.version.clone();
        previous.previous = Some(Box::new(current));
        manifest.tools.insert(tool, *previous);
        manifest.save(&self.bin_dir.join(MANIFEST_FILE))?;
        tracing::info!(tool = tool.name(), %version, "rolled back");
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Настоящая установка с GitHub в temp-каталог. Не запускается по умолчанию
    /// (нужна сеть, ~150 МБ): `cargo test -p ytd-core -- --ignored --nocapture`
    #[tokio::test(flavor = "current_thread")]
    #[ignore = "downloads ~150 MB from GitHub"]
    async fn real_install_check_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let mgr = DependencyManager::new(dir.path().join("bin")).unwrap();
        let settings = DependencySettings::default();
        let log = |p: InstallProgress| {
            if p.phase != InstallPhase::Downloading {
                println!("{:?} {:?}", p.tool, p.phase);
            }
        };

        for tool in Tool::ALL {
            let v = mgr.install(tool, &settings, &log).await.unwrap();
            println!("installed {} {v}", tool.name());
        }
        mgr.check_updates(&settings).await;
        let overview = mgr.overview(&settings).await;
        for s in &overview.tools {
            println!("{s:?}");
            assert!(s.installed, "{:?} not installed", s.tool);
            assert!(!s.update_available);
            assert!(s.error.is_none(), "{:?}", s.error);
        }
        // yt-dlp реально запускается из своего каталога.
        let exe = mgr.resolve(Tool::YtDlp, ToolSource::Managed).unwrap();
        let out = run_capture(&exe, ["--version"], TEST_TIMEOUT)
            .await
            .unwrap();
        assert!(!out.trim().is_empty());

        // Переход на nightly = обновление; после него можно откатиться на stable.
        let nightly = DependencySettings {
            ytdlp_channel: UpdateChannel::Nightly,
            ..settings.clone()
        };
        let stable_version = overview.tools[0].version.clone().unwrap();
        let nightly_version = mgr.install(Tool::YtDlp, &nightly, &log).await.unwrap();
        let back = mgr.rollback(Tool::YtDlp).await.unwrap();
        assert_eq!(back, stable_version);
        let again = mgr.rollback(Tool::YtDlp).await.unwrap();
        assert_eq!(again, nightly_version);
    }
}
