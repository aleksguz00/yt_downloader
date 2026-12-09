//! Очередь загрузок (DL-6): параллельность, прогресс, отмена, повтор.
//!
//! Не зависит от Tauri: всё, что нужно снаружи (настройки, пути к программам,
//! отправка событий в интерфейс), приходит через [`JobEnv`].

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use ts_rs::TS;

use crate::fsutil::unix_now;
use crate::naming::{sanitize_file_name, unique_path};
use crate::paths::resolve_output_dir;
use crate::settings::{DownloadSettings, FileExistsPolicy};
use crate::ytdlp::errors::DownloadErrorKind;
use crate::ytdlp::format::FormatOptions;
use crate::ytdlp::{self, DownloadSpec, Event, Failure, ToolPaths};
use crate::{Error, Result};

/// Не чаще одного обновления прогресса задачи за этот интервал — интерфейсу хватает.
const EMIT_EVERY: Duration = Duration::from_millis(250);

/// Что хочет скачать пользователь.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadRequest {
    pub url: String,
    /// Из предпросмотра; если нет — узнаём перед скачиванием.
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub options: FormatOptions,
    /// `None` — папка по умолчанию из настроек или системные «Загрузки».
    pub output_dir: Option<PathBuf>,
    /// Имя файла без расширения; `None` — название видео.
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum JobStatus {
    Queued,
    Downloading,
    /// Склейка, конвертация, перепаковка (ffmpeg).
    Processing,
    Done,
    /// Файл уже существовал, а в настройках — «Пропустить».
    Skipped,
    Failed,
    Canceled,
}

impl JobStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Downloading | Self::Processing)
    }

    fn is_running(self) -> bool {
        matches!(self, Self::Downloading | Self::Processing)
    }
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct JobProgress {
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
    /// Байт в секунду.
    pub speed: Option<f64>,
    /// Секунд до конца.
    #[ts(type = "number | null")]
    pub eta: Option<u64>,
    /// Текущий этап постобработки yt-dlp: Merger, VideoRemuxer, ExtractAudio…
    pub postprocessor: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct JobError {
    pub kind: DownloadErrorKind,
    /// Исходный текст ошибки (англ.) — для «Подробнее».
    pub message: String,
    /// Предложить «Обновить yt-dlp и повторить» (UPD-5).
    pub suggest_update: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Job {
    #[ts(type = "number")]
    pub id: u64,
    pub request: DownloadRequest,
    pub status: JobStatus,
    pub progress: JobProgress,
    pub output_path: Option<PathBuf>,
    pub error: Option<JobError>,
    #[ts(type = "number")]
    pub created_at: u64,
}

/// Связь очереди с приложением.
pub trait JobEnv: Send + Sync + 'static {
    fn download_settings(&self) -> DownloadSettings;
    /// Пути к yt-dlp/ffmpeg/Deno; ошибка — если чего-то не хватает.
    fn tool_paths(&self) -> Result<ToolPaths>;
    /// Задача изменилась (статус, прогресс).
    fn job_changed(&self, job: &Job);
    /// Изменился состав очереди (добавление, удаление).
    fn list_changed(&self, jobs: &[Job]);
}

struct Entry {
    job: Job,
    cancel: Option<watch::Sender<bool>>,
    pid: Option<u32>,
    reserved: Option<PathBuf>,
    last_emit: Option<Instant>,
}

#[derive(Default)]
struct Inner {
    entries: Vec<Entry>,
    next_id: u64,
    /// Пути, занятые идущими загрузками: две загрузки не получат одно имя.
    reserved: HashSet<PathBuf>,
    /// Пока > 0, новые загрузки не стартуют (идёт обновление компонентов).
    holds: usize,
}

impl Inner {
    fn entry(&mut self, id: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.job.id == id)
    }

    fn running(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.job.status.is_running())
            .count()
    }
}

pub struct DownloadQueue {
    env: Arc<dyn JobEnv>,
    /// Рантайм для задач загрузки: методы очереди можно вызывать из любого потока.
    rt: tokio::runtime::Handle,
    inner: Mutex<Inner>,
}

/// Пока жив, очередь не запускает новые загрузки. См. [`DownloadQueue::hold`].
pub struct QueueHold(Arc<DownloadQueue>);

impl Drop for QueueHold {
    fn drop(&mut self) {
        self.0.lock().holds -= 1;
        self.0.schedule();
    }
}

enum Outcome {
    Done(PathBuf),
    Skipped(PathBuf),
}

impl DownloadQueue {
    pub fn new(env: Arc<dyn JobEnv>, rt: tokio::runtime::Handle) -> Arc<Self> {
        Arc::new(Self {
            env,
            rt,
            inner: Mutex::new(Inner {
                next_id: 1,
                ..Default::default()
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<Job> {
        self.lock().entries.iter().map(|e| e.job.clone()).collect()
    }

    /// Загрузки в очереди или в работе.
    pub fn active_count(&self) -> usize {
        self.lock()
            .entries
            .iter()
            .filter(|e| e.job.status.is_active())
            .count()
    }

    fn emit_list(&self, inner: &Inner) {
        let jobs: Vec<Job> = inner.entries.iter().map(|e| e.job.clone()).collect();
        self.env.list_changed(&jobs);
    }

    pub fn add(self: &Arc<Self>, request: DownloadRequest) -> Result<Job> {
        let url = request.url.trim();
        if url.is_empty() {
            return Err(Error::InvalidSettings("empty URL".into()));
        }
        let job = {
            let mut inner = self.lock();
            let id = inner.next_id;
            inner.next_id += 1;
            let job = Job {
                id,
                request: DownloadRequest {
                    url: url.to_owned(),
                    ..request
                },
                status: JobStatus::Queued,
                progress: JobProgress::default(),
                output_path: None,
                error: None,
                created_at: unix_now(),
            };
            inner.entries.push(Entry {
                job: job.clone(),
                cancel: None,
                pid: None,
                reserved: None,
                last_emit: None,
            });
            self.emit_list(&inner);
            job
        };
        tracing::info!(id = job.id, "download queued");
        self.schedule();
        Ok(job)
    }

    pub fn cancel(self: &Arc<Self>, id: u64) -> Result<()> {
        let mut inner = self.lock();
        let entry = inner
            .entry(id)
            .ok_or_else(|| Error::NotFound(format!("job {id}")))?;
        match entry.job.status {
            JobStatus::Queued => {
                entry.job.status = JobStatus::Canceled;
                self.env.job_changed(&entry.job);
            }
            s if s.is_running() => {
                if let Some(cancel) = &entry.cancel {
                    let _ = cancel.send(true);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn retry(self: &Arc<Self>, id: u64) -> Result<()> {
        {
            let mut inner = self.lock();
            let entry = inner
                .entry(id)
                .ok_or_else(|| Error::NotFound(format!("job {id}")))?;
            if entry.job.status.is_active() {
                return Ok(());
            }
            entry.job.status = JobStatus::Queued;
            entry.job.progress = JobProgress::default();
            entry.job.error = None;
            entry.job.output_path = None;
            self.env.job_changed(&entry.job);
        }
        self.schedule();
        Ok(())
    }

    /// Убирает завершённую задачу из списка (файл не трогает).
    pub fn remove(&self, id: u64) -> Result<()> {
        let mut inner = self.lock();
        let pos = inner
            .entries
            .iter()
            .position(|e| e.job.id == id)
            .ok_or_else(|| Error::NotFound(format!("job {id}")))?;
        if inner.entries[pos].job.status.is_active() {
            return Err(Error::Busy(format!("job {id} is active")));
        }
        inner.entries.remove(pos);
        self.emit_list(&inner);
        Ok(())
    }

    /// Убирает из списка готовые, пропущенные и отменённые (ошибки остаются).
    pub fn clear_finished(&self) {
        let mut inner = self.lock();
        inner.entries.retain(|e| {
            !matches!(
                e.job.status,
                JobStatus::Done | JobStatus::Skipped | JobStatus::Canceled
            )
        });
        self.emit_list(&inner);
    }

    pub fn output_path(&self, id: u64) -> Option<PathBuf> {
        self.lock().entry(id)?.job.output_path.clone()
    }

    /// Пауза запуска новых загрузок — например, на время обновления yt-dlp
    /// (на Windows файлы запущенной программы нельзя заменить).
    /// `None`, если сейчас есть активные загрузки.
    pub fn hold(self: &Arc<Self>) -> Option<QueueHold> {
        let mut inner = self.lock();
        let active = inner.entries.iter().any(|e| e.job.status.is_active());
        if active {
            return None;
        }
        inner.holds += 1;
        Some(QueueHold(Arc::clone(self)))
    }

    /// Немедленно завершает все процессы загрузок (при выходе из приложения).
    pub fn kill_all(&self) {
        for entry in &self.lock().entries {
            if let Some(pid) = entry.pid {
                crate::process::kill_tree(pid);
            }
        }
    }

    /// Запускает задачи из очереди, пока не достигнут лимит параллельных загрузок.
    fn schedule(self: &Arc<Self>) {
        let max = usize::from(self.env.download_settings().max_parallel.max(1));
        let mut inner = self.lock();
        if inner.holds > 0 {
            return;
        }
        let mut free = max.saturating_sub(inner.running());
        for entry in inner.entries.iter_mut() {
            if free == 0 {
                break;
            }
            if entry.job.status != JobStatus::Queued {
                continue;
            }
            let (tx, rx) = watch::channel(false);
            entry.cancel = Some(tx);
            entry.job.status = JobStatus::Downloading;
            self.env.job_changed(&entry.job);
            let queue = Arc::clone(self);
            let id = entry.job.id;
            self.rt.spawn(async move { queue.run(id, rx).await });
            free -= 1;
        }
    }

    async fn run(self: Arc<Self>, id: u64, cancel: watch::Receiver<bool>) {
        let result = self.execute(id, cancel).await;
        {
            let mut inner = self.lock();
            let Some(entry) = inner.entry(id) else { return };
            match result {
                Ok(Outcome::Done(path)) => {
                    tracing::info!(id, "download finished");
                    entry.job.status = JobStatus::Done;
                    if let Ok(meta) = std::fs::metadata(&path) {
                        entry.job.progress.total = Some(meta.len());
                        entry.job.progress.downloaded = meta.len();
                    }
                    entry.job.output_path = Some(path);
                }
                Ok(Outcome::Skipped(path)) => {
                    entry.job.status = JobStatus::Skipped;
                    entry.job.output_path = Some(path);
                }
                Err(Failure::Canceled) => {
                    tracing::info!(id, "download canceled");
                    entry.job.status = JobStatus::Canceled;
                }
                Err(Failure::Error { kind, message }) => {
                    tracing::warn!(id, ?kind, %message, "download failed");
                    entry.job.status = JobStatus::Failed;
                    entry.job.error = Some(JobError {
                        kind,
                        message,
                        suggest_update: kind.suggests_update(),
                    });
                }
            }
            entry.job.progress.speed = None;
            entry.job.progress.eta = None;
            entry.job.progress.postprocessor = None;
            entry.cancel = None;
            entry.pid = None;
            let job = entry.job.clone();
            if let Some(path) = entry.reserved.take() {
                inner.reserved.remove(&path);
            }
            self.env.job_changed(&job);
        }
        self.schedule();
    }

    async fn execute(
        &self,
        id: u64,
        cancel: watch::Receiver<bool>,
    ) -> std::result::Result<Outcome, Failure> {
        let Some(mut request) = self.lock().entry(id).map(|e| e.job.request.clone()) else {
            return Err(Failure::Canceled);
        };
        let settings = self.env.download_settings();
        let paths = self.env.tool_paths().map_err(|e| Failure::Error {
            kind: DownloadErrorKind::ToolsMissing,
            message: e.to_string(),
        })?;

        // Без названия (ссылку добавили без предпросмотра) — узнаём его.
        if request.title.is_none() && request.file_name.is_none() {
            let info = ytdlp::probe(&paths, &request.url).await?;
            request.title = Some(info.title);
            request.thumbnail = info.thumbnail;
            request.duration = info.duration;
            if let Some(entry) = self.lock().entry(id) {
                entry.job.request = request.clone();
                self.env.job_changed(&entry.job);
            }
        }

        let dir = resolve_output_dir(request.output_dir.as_deref(), None, &settings).path;
        std::fs::create_dir_all(&dir).map_err(|e| Failure::Error {
            kind: DownloadErrorKind::Disk,
            message: format!("{}: {e}", dir.display()),
        })?;

        let base = sanitize_file_name(
            request
                .file_name
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .or(request.title.as_deref())
                .unwrap_or("video"),
        );
        let ext = request.options.final_ext();
        let target = {
            let mut inner = self.lock();
            let target = match settings.on_file_exists {
                FileExistsPolicy::Rename => unique_path(&dir, &base, ext, &inner.reserved),
                FileExistsPolicy::Overwrite | FileExistsPolicy::Skip => {
                    dir.join(format!("{base}.{ext}"))
                }
            };
            if settings.on_file_exists == FileExistsPolicy::Skip && target.exists() {
                return Ok(Outcome::Skipped(target));
            }
            inner.reserved.insert(target.clone());
            if let Some(entry) = inner.entry(id) {
                entry.reserved = Some(target.clone());
            }
            target
        };
        let stem = file_stem(&target);

        let result = ytdlp::download(
            &paths,
            DownloadSpec {
                url: &request.url,
                options: request.options,
                dir: &dir,
                base_name: &stem,
                overwrite: settings.on_file_exists == FileExistsPolicy::Overwrite,
            },
            cancel,
            |pid| {
                if let Some(entry) = self.lock().entry(id) {
                    entry.pid = Some(pid);
                }
            },
            |event| self.on_event(id, event),
        )
        .await;

        if result.is_err() {
            ytdlp::cleanup_partials(&dir, &stem);
        }
        result.map(Outcome::Done)
    }

    fn on_event(&self, id: u64, event: Event) {
        let mut inner = self.lock();
        let Some(entry) = inner.entry(id) else { return };
        let force = match event {
            Event::Progress {
                downloaded,
                total,
                speed,
                eta,
            } => {
                let p = &mut entry.job.progress;
                p.downloaded = downloaded;
                p.total = total;
                p.speed = speed;
                p.eta = eta;
                false
            }
            Event::Postprocess(name) => {
                entry.job.status = JobStatus::Processing;
                entry.job.progress.postprocessor = Some(name);
                entry.job.progress.speed = None;
                entry.job.progress.eta = None;
                true
            }
        };
        let due = entry.last_emit.is_none_or(|t| t.elapsed() >= EMIT_EVERY);
        if force || due {
            entry.last_emit = Some(Instant::now());
            self.env.job_changed(&entry.job);
        }
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{AudioFormat, CodecPreference, Container, DownloadMode};

    struct TestEnv {
        dir: PathBuf,
        tools: Option<ToolPaths>,
        events: Mutex<Vec<(u64, JobStatus)>>,
    }

    impl JobEnv for TestEnv {
        fn download_settings(&self) -> DownloadSettings {
            DownloadSettings {
                default_dir: Some(self.dir.clone()),
                max_parallel: 1,
                ..Default::default()
            }
        }
        fn tool_paths(&self) -> Result<ToolPaths> {
            self.tools
                .clone()
                .ok_or_else(|| Error::NotFound("yt-dlp is not installed".into()))
        }
        fn job_changed(&self, job: &Job) {
            self.events.lock().unwrap().push((job.id, job.status));
        }
        fn list_changed(&self, _jobs: &[Job]) {}
    }

    fn request(url: &str) -> DownloadRequest {
        DownloadRequest {
            url: url.into(),
            title: Some("Test".into()),
            thumbnail: None,
            duration: None,
            options: FormatOptions {
                mode: DownloadMode::VideoAudio,
                max_height: Some(144),
                container: Container::Mp4,
                audio_format: AudioFormat::Mp3,
                codec: CodecPreference::Auto,
            },
            output_dir: None,
            file_name: None,
        }
    }

    async fn wait_until(queue: &DownloadQueue, id: u64, done: impl Fn(JobStatus) -> bool) -> Job {
        for _ in 0..600 {
            let job = queue.list().into_iter().find(|j| j.id == id).unwrap();
            if done(job.status) {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("job {id} did not finish in time");
    }

    #[tokio::test]
    async fn missing_tools_fail_the_job_with_clear_reason() {
        let dir = tempfile::tempdir().unwrap();
        let env = Arc::new(TestEnv {
            dir: dir.path().into(),
            tools: None,
            events: Mutex::default(),
        });
        let queue = DownloadQueue::new(env.clone(), tokio::runtime::Handle::current());
        let job = queue.add(request("https://youtu.be/x")).unwrap();
        let job = wait_until(&queue, job.id, |s| !s.is_active()).await;
        assert_eq!(job.status, JobStatus::Failed);
        assert_eq!(job.error.unwrap().kind, DownloadErrorKind::ToolsMissing);
        // Повтор ставит задачу обратно в очередь.
        queue.retry(job.id).unwrap();
        wait_until(&queue, job.id, |s| s == JobStatus::Failed).await;
    }

    #[tokio::test]
    async fn queued_job_can_be_canceled_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let env = Arc::new(TestEnv {
            dir: dir.path().into(),
            tools: None,
            events: Mutex::default(),
        });
        let queue = DownloadQueue::new(env, tokio::runtime::Handle::current());
        // Пока держим паузу, задача не стартует.
        let hold = queue.hold().unwrap();
        let job = queue.add(request("https://youtu.be/x")).unwrap();
        assert!(queue.hold().is_none(), "no hold while jobs are active");
        queue.cancel(job.id).unwrap();
        drop(hold);
        assert_eq!(queue.list()[0].status, JobStatus::Canceled);
        queue.remove(job.id).unwrap();
        assert!(queue.list().is_empty());
    }

    #[tokio::test]
    async fn empty_url_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let env = Arc::new(TestEnv {
            dir: dir.path().into(),
            tools: None,
            events: Mutex::default(),
        });
        let queue = DownloadQueue::new(env, tokio::runtime::Handle::current());
        assert!(queue.add(request("   ")).is_err());
    }

    /// Настоящее скачивание (19-секундное видео, 144p) через компоненты, установленные
    /// приложением (Linux: `~/.local/share/…`, Windows: `%LOCALAPPDATA%\…`).
    /// Запуск: `cargo test -p ytd-core real_download -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs installed components and network"]
    async fn real_download_rename_and_cancel() {
        use crate::deps::{DependencyManager, Tool, ToolSource};

        // Тот же каталог, что у приложения: Tauri app_local_data_dir()/bin.
        let bin = dirs::data_local_dir()
            .unwrap()
            .join("io.github.ytdownloader.desktop")
            .join("bin");
        let deps = DependencyManager::new(bin).unwrap();
        let find = |tool: Tool| deps.resolve(tool, ToolSource::Managed);
        let tools = ToolPaths {
            ytdlp: find(Tool::YtDlp).expect("install components in the app first"),
            ffmpeg: Some(find(Tool::Ffmpeg).expect("install components in the app first")),
            deno: find(Tool::Deno),
            cache_dir: None,
        };
        println!("{tools:#?}");
        let dir = tempfile::tempdir().unwrap();
        let env = Arc::new(TestEnv {
            dir: dir.path().into(),
            tools: Some(tools),
            events: Mutex::default(),
        });
        let queue = DownloadQueue::new(env.clone(), tokio::runtime::Handle::current());
        let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

        // Два одинаковых задания: второе получает имя «Test (1).mp4».
        let a = queue.add(request(url)).unwrap();
        let b = queue.add(request(url)).unwrap();
        let a = wait_until(&queue, a.id, |s| !s.is_active()).await;
        let b = wait_until(&queue, b.id, |s| !s.is_active()).await;
        println!("{a:#?}\n{b:#?}");
        assert_eq!(a.status, JobStatus::Done, "{:?}", a.error);
        assert_eq!(b.status, JobStatus::Done, "{:?}", b.error);
        assert_eq!(a.output_path.unwrap(), dir.path().join("Test.mp4"));
        assert_eq!(b.output_path.unwrap(), dir.path().join("Test (1).mp4"));

        // Аудио в mp3; кириллица и спецсимволы в имени и в папке (на Windows путь
        // из вывода yt-dlp раньше портился — кодировка консоли).
        let mut audio = request(url);
        audio.options.mode = DownloadMode::AudioOnly;
        audio.title = Some("Тест: «кириллица» 100%?".into());
        let cyr_dir = dir.path().join("Папка загрузок");
        audio.output_dir = Some(cyr_dir.clone());
        let c = queue.add(audio).unwrap();
        let c = wait_until(&queue, c.id, |s| !s.is_active()).await;
        assert_eq!(c.status, JobStatus::Done, "{:?}", c.error);
        let path = c.output_path.unwrap();
        assert_eq!(path, cyr_dir.join("Тест- «кириллица» 100%.mp3"));
        assert!(path.is_file(), "{path:?} must exist");

        // Отмена большого видео во время скачивания: процесс завершён, мусора нет.
        let mut big = request("https://www.youtube.com/watch?v=aqz-KE-bpKQ");
        big.title = Some("Big".into());
        big.options.max_height = Some(1080);
        let d = queue.add(big).unwrap();
        wait_until(&queue, d.id, |s| s == JobStatus::Downloading).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        queue.cancel(d.id).unwrap();
        let d = wait_until(&queue, d.id, |s| !s.is_active()).await;
        assert_eq!(d.status, JobStatus::Canceled);
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("Big"))
            .collect();
        assert!(leftovers.is_empty(), "leftovers: {leftovers:?}");
    }
}
