//! Очередь загрузок (DL-6): параллельность, прогресс, отмена, повтор;
//! видео плейлиста по шаблону имени (PL-4, PL-8) и склейка плейлиста в один файл (PL-5, PL-6).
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
use crate::merge;
use crate::naming::{NameTemplate, sanitize_file_name, unique_path};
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
    /// Имя файла без расширения; `None` — название видео (или имя по `name_template`).
    pub file_name: Option<String>,
    /// Имя по шаблону плейлиста (PL-4), если `file_name` не задано.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub name_template: Option<NameTemplate>,
    /// Своя политика для существующего файла; `None` — из настроек.
    /// Видео плейлиста — «Пропустить»: повторный запуск докачивает недостающее (PL-8).
    #[serde(default)]
    #[ts(optional = nullable)]
    pub on_file_exists: Option<FileExistsPolicy>,
    /// Задачи одного плейлиста: очередь показывает их вместе и подводит итог (PL-7).
    #[serde(default)]
    #[ts(optional = nullable)]
    pub group: Option<JobGroup>,
    /// Склеить эти видео в один файл (PL-5, PL-6); `url` тогда — ссылка на плейлист,
    /// `title` — его название.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub merge: Option<Vec<MergePart>>,
}

/// Видео, которое войдёт в склеенный файл (и станет в нём главой).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergePart {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct JobGroup {
    /// Свой у каждого запуска «Скачать» на странице плейлиста.
    pub id: String,
    pub title: String,
}

/// Видео, пропущенное при склейке плейлиста (PL-7).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkippedPart {
    pub title: String,
    pub reason: DownloadErrorKind,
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
    /// Текущий этап постобработки: от yt-dlp (Merger, VideoRemuxer, ExtractAudio…)
    /// или склейки плейлиста (Normalize — перекодирование части, Concat — склейка).
    pub postprocessor: Option<String>,
    /// Склейка плейлиста: какое видео сейчас (с 1) и сколько их всего.
    pub part: Option<u32>,
    pub parts: Option<u32>,
    /// Доля готовности этапа обработки при склейке, 0…1.
    pub ratio: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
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
    /// Видео плейлиста, которые не вошли в склеенный файл, — с причиной (PL-7).
    pub skipped: Vec<SkippedPart>,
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
    /// Загрузка закончилась (готово, пропущено, ошибка, отмена во время загрузки) — для истории.
    /// Вызывается без блокировки очереди: из обработчика можно обращаться к очереди.
    fn job_finished(&self, _job: &Job) {}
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
        let mut jobs = self.add_many(vec![request])?;
        Ok(jobs.remove(0))
    }

    /// Добавляет задачи в конец очереди по порядку. Одно уведомление о составе очереди
    /// на всю пачку: плейлист в сотни видео иначе прислал бы интерфейсу сотни списков.
    pub fn add_many(self: &Arc<Self>, requests: Vec<DownloadRequest>) -> Result<Vec<Job>> {
        for request in &requests {
            if request.url.trim().is_empty() {
                return Err(Error::InvalidSettings("empty URL".into()));
            }
            if request.merge.as_ref().is_some_and(Vec::is_empty) {
                return Err(Error::InvalidSettings("nothing to merge".into()));
            }
        }
        let jobs: Vec<Job> = {
            let mut inner = self.lock();
            let jobs: Vec<Job> = requests
                .into_iter()
                .map(|request| {
                    let id = inner.next_id;
                    inner.next_id += 1;
                    let job = Job {
                        id,
                        request: DownloadRequest {
                            url: request.url.trim().to_owned(),
                            ..request
                        },
                        status: JobStatus::Queued,
                        progress: JobProgress::default(),
                        output_path: None,
                        error: None,
                        skipped: Vec::new(),
                        created_at: unix_now(),
                    };
                    inner.entries.push(Entry {
                        job: job.clone(),
                        cancel: None,
                        pid: None,
                        reserved: None,
                        last_emit: None,
                    });
                    job
                })
                .collect();
            self.emit_list(&inner);
            jobs
        };
        tracing::info!(
            count = jobs.len(),
            first = jobs.first().map(|j| j.id),
            "downloads queued"
        );
        self.schedule();
        Ok(jobs)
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
            entry.job.skipped.clear();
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
        let finished = {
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
            entry.job.progress.ratio = None;
            entry.cancel = None;
            entry.pid = None;
            let job = entry.job.clone();
            if let Some(path) = entry.reserved.take() {
                inner.reserved.remove(&path);
            }
            self.env.job_changed(&job);
            job
        };
        self.env.job_finished(&finished);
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
        let tools = || {
            self.env.tool_paths().map_err(|e| Failure::Error {
                kind: DownloadErrorKind::ToolsMissing,
                message: e.to_string(),
            })
        };
        if let Some(parts) = request.merge.take() {
            return self
                .execute_merge(id, request, parts, cancel, &settings, &tools()?)
                .await;
        }

        // Без названия (ссылку добавили без предпросмотра) — узнаём его. Шаблону с {date}
        // нужна точная дата публикации: в составе плейлиста её нет.
        let own_name = request
            .file_name
            .as_deref()
            .is_some_and(|n| !n.trim().is_empty());
        let needs_title = request.title.is_none() && !own_name;
        let needs_date = !own_name
            && request
                .name_template
                .as_ref()
                .is_some_and(|t| t.uses_date() && t.upload_date.is_none());
        let mut paths = None;
        if needs_title || needs_date {
            let p = tools()?;
            let info = ytdlp::probe(&p, &request.url).await?;
            request.title = request.title.or(Some(info.title));
            request.thumbnail = request.thumbnail.or(info.thumbnail);
            request.duration = request.duration.or(info.duration);
            if let Some(t) = &mut request.name_template {
                t.upload_date = info.upload_date;
                t.channel = t.channel.take().or(info.channel);
                t.video_id = t.video_id.take().or(Some(info.id));
            }
            if let Some(entry) = self.lock().entry(id) {
                entry.job.request = request.clone();
                self.env.job_changed(&entry.job);
            }
            paths = Some(p);
        }

        let dir = prepare_dir(&request, &settings)?;
        let policy = request.on_file_exists.unwrap_or(settings.on_file_exists);
        let ext = request.options.final_ext();
        // Файл уже есть и политика «Пропустить» — компоненты даже не нужны.
        let target = match self.reserve(id, &dir, &base_name(&request), ext, policy) {
            Ok(target) => target,
            Err(existing) => return Ok(Outcome::Skipped(existing)),
        };
        let paths = match paths {
            Some(p) => p,
            None => tools()?,
        };
        let stem = file_stem(&target);

        let result = ytdlp::download(
            &paths,
            DownloadSpec {
                url: &request.url,
                options: request.options,
                dir: &dir,
                base_name: &stem,
                overwrite: policy == FileExistsPolicy::Overwrite,
            },
            cancel,
            |pid| self.set_pid(id, pid),
            |event| self.on_event(id, event),
        )
        .await;

        if result.is_err() {
            ytdlp::cleanup_partials(&dir, &stem);
        }
        result.map(Outcome::Done)
    }

    /// Выбирает итоговый путь по политике и занимает его, чтобы другая загрузка не получила
    /// то же имя. `Err(путь)` — файл уже есть (или его сейчас качают), а политика «Пропустить».
    fn reserve(
        &self,
        id: u64,
        dir: &Path,
        base: &str,
        ext: &str,
        policy: FileExistsPolicy,
    ) -> std::result::Result<PathBuf, PathBuf> {
        let mut inner = self.lock();
        let target = match policy {
            FileExistsPolicy::Rename => unique_path(dir, base, ext, &inner.reserved),
            FileExistsPolicy::Overwrite | FileExistsPolicy::Skip => {
                dir.join(format!("{base}.{ext}"))
            }
        };
        if policy == FileExistsPolicy::Skip && (target.exists() || inner.reserved.contains(&target))
        {
            return Err(target);
        }
        inner.reserved.insert(target.clone());
        if let Some(entry) = inner.entry(id) {
            entry.reserved = Some(target.clone());
        }
        Ok(target)
    }

    /// Плейлист в один файл: части по очереди скачиваются во временную папку рядом с
    /// итоговым файлом, недоступные пропускаются (PL-7), затем ffmpeg склеивает их с главами.
    /// После ошибки части остаются — «Повторить» продолжит с того же места.
    async fn execute_merge(
        &self,
        id: u64,
        request: DownloadRequest,
        parts: Vec<MergePart>,
        cancel: watch::Receiver<bool>,
        settings: &DownloadSettings,
        paths: &ToolPaths,
    ) -> std::result::Result<Outcome, Failure> {
        let ffmpeg = paths.ffmpeg.clone().ok_or_else(|| Failure::Error {
            kind: DownloadErrorKind::FfmpegMissing,
            message: "ffmpeg is not installed".into(),
        })?;
        let dir = prepare_dir(&request, settings)?;
        let policy = request.on_file_exists.unwrap_or(settings.on_file_exists);
        let ext = request.options.final_ext();
        let target = match self.reserve(id, &dir, &base_name(&request), ext, policy) {
            Ok(target) => target,
            Err(existing) => return Ok(Outcome::Skipped(existing)),
        };
        let work = dir.join(format!(".{}.parts", file_stem(&target)));
        let ctx = MergeCtx {
            id,
            request: &request,
            parts: &parts,
            paths,
            ffmpeg: &ffmpeg,
            work: &work,
            cancel,
        };
        let result = self.merge_into(&ctx, &target).await;
        if matches!(result, Ok(()) | Err(Failure::Canceled)) {
            let _ = std::fs::remove_dir_all(&work);
        }
        result.map(|()| Outcome::Done(target))
    }

    async fn merge_into(
        &self,
        ctx: &MergeCtx<'_>,
        target: &Path,
    ) -> std::result::Result<(), Failure> {
        let id = ctx.id;
        let ext = ctx.request.options.final_ext();
        let canceled = || *ctx.cancel.borrow();
        prepare_work_dir(ctx.work, &work_manifest(ctx.request, ctx.parts))
            .map_err(disk(ctx.work))?;

        // 1. Части — по одной; уже скачанные в прошлый раз берутся как есть.
        let count = u32::try_from(ctx.parts.len()).unwrap_or(u32::MAX);
        let mut files: Vec<(PathBuf, &str)> = Vec::new();
        for (part, number) in ctx.parts.iter().zip(1..) {
            if canceled() {
                return Err(Failure::Canceled);
            }
            self.patch(id, true, |job| {
                job.status = JobStatus::Downloading;
                job.progress = JobProgress {
                    part: Some(number),
                    parts: Some(count),
                    ..JobProgress::default()
                };
            });
            let base = format!("{number:04}");
            let ready = ctx.work.join(format!("{base}.{ext}"));
            if ready.is_file() {
                files.push((ready, &part.title));
                continue;
            }
            let result = ytdlp::download(
                ctx.paths,
                DownloadSpec {
                    url: &part.url,
                    options: ctx.request.options,
                    dir: ctx.work,
                    base_name: &base,
                    overwrite: true,
                },
                ctx.cancel.clone(),
                |pid| self.set_pid(id, pid),
                |event| self.on_event(id, event),
            )
            .await;
            match result {
                Ok(path) => files.push((path, &part.title)),
                Err(Failure::Error { kind, message }) if kind.skippable_in_playlist() => {
                    tracing::info!(id, ?kind, %message, "playlist video skipped");
                    ytdlp::cleanup_partials(ctx.work, &base);
                    self.patch(id, true, |job| {
                        job.skipped.push(SkippedPart {
                            title: part.title.clone(),
                            reason: kind,
                        });
                    });
                }
                Err(e) => {
                    ytdlp::cleanup_partials(ctx.work, &base);
                    return Err(e);
                }
            }
        }
        if files.is_empty() {
            return Err(Failure::Error {
                kind: DownloadErrorKind::Unavailable,
                message: "none of the playlist videos could be downloaded".into(),
            });
        }

        // 2. Одинаковые ли части: тогда склейка без перекодирования.
        let ffprobe = merge::ffprobe_path(ctx.ffmpeg);
        let mut infos = Vec::with_capacity(files.len());
        for (file, _) in &files {
            infos.push(
                merge::probe(&ffprobe, file)
                    .await
                    .map_err(|e| Failure::Error {
                        kind: DownloadErrorKind::MergeFailed,
                        message: e.to_string(),
                    })?,
            );
        }
        let inputs: Vec<PathBuf> = if merge::compatible(&infos) {
            files.iter().map(|(f, _)| f.clone()).collect()
        } else {
            tracing::info!(id, "playlist parts differ, re-encoding before merge");
            let goal = merge::Target::for_parts(&infos, ctx.request.options.mode);
            let total = u32::try_from(files.len()).unwrap_or(u32::MAX);
            let mut out = Vec::with_capacity(files.len());
            for (((file, _), info), number) in files.iter().zip(&infos).zip(1..) {
                if canceled() {
                    return Err(Failure::Canceled);
                }
                self.patch(id, true, |job| {
                    job.status = JobStatus::Processing;
                    job.progress = JobProgress {
                        postprocessor: Some("Normalize".into()),
                        part: Some(number),
                        parts: Some(total),
                        ratio: Some(0.0),
                        ..JobProgress::default()
                    };
                });
                let normalized = ctx.work.join(format!("{number:04}.norm.{ext}"));
                let args = merge::normalize_args(file, &normalized, info, &goal, ext);
                self.run_ffmpeg(ctx, &args, info.duration).await?;
                out.push(normalized);
            }
            out
        };

        // 3. Склейка с главами (название каждого видео) во временный файл, затем на место.
        let chapters: Vec<merge::Chapter> = files
            .iter()
            .zip(&infos)
            .map(|((_, title), info)| merge::Chapter {
                title,
                duration: info.duration,
            })
            .collect();
        let list = ctx.work.join("list.txt");
        let meta = ctx.work.join("chapters.txt");
        let names: Vec<String> = inputs
            .iter()
            .map(|p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        std::fs::write(&list, merge::concat_list(&names)).map_err(disk(&list))?;
        let title = ctx.request.title.as_deref().unwrap_or_default();
        std::fs::write(&meta, merge::ffmetadata(title, &chapters)).map_err(disk(&meta))?;
        if canceled() {
            return Err(Failure::Canceled);
        }
        self.patch(id, true, |job| {
            job.status = JobStatus::Processing;
            job.progress = JobProgress {
                postprocessor: Some("Concat".into()),
                ratio: Some(0.0),
                ..JobProgress::default()
            };
        });
        let merged = ctx.work.join(format!("merged.{ext}"));
        let total: f64 = infos.iter().map(|i| i.duration).sum();
        let args = merge::concat_args(&list, &meta, &merged, ext, &chapters);
        self.run_ffmpeg(ctx, &args, total).await?;
        std::fs::rename(&merged, target).map_err(disk(target))?;
        Ok(())
    }

    async fn run_ffmpeg(
        &self,
        ctx: &MergeCtx<'_>,
        args: &[std::ffi::OsString],
        duration: f64,
    ) -> std::result::Result<(), Failure> {
        merge::run_ffmpeg(
            ctx.ffmpeg,
            args,
            duration,
            ctx.cancel.clone(),
            |pid| self.set_pid(ctx.id, pid),
            |ratio| self.patch(ctx.id, false, |job| job.progress.ratio = Some(ratio)),
        )
        .await
    }

    fn set_pid(&self, id: u64, pid: u32) {
        if let Some(entry) = self.lock().entry(id) {
            entry.pid = Some(pid);
        }
    }

    /// Меняет задачу и сообщает интерфейсу — не чаще [`EMIT_EVERY`], если не `force`.
    fn patch(&self, id: u64, force: bool, change: impl FnOnce(&mut Job)) {
        let mut inner = self.lock();
        let Some(entry) = inner.entry(id) else { return };
        change(&mut entry.job);
        let due = entry.last_emit.is_none_or(|t| t.elapsed() >= EMIT_EVERY);
        if force || due {
            entry.last_emit = Some(Instant::now());
            self.env.job_changed(&entry.job);
        }
    }

    fn on_event(&self, id: u64, event: Event) {
        match event {
            Event::Progress {
                downloaded,
                total,
                speed,
                eta,
            } => self.patch(id, false, |job| {
                let p = &mut job.progress;
                p.downloaded = downloaded;
                p.total = total;
                p.speed = speed;
                p.eta = eta;
            }),
            Event::Postprocess(name) => self.patch(id, true, |job| {
                job.status = JobStatus::Processing;
                job.progress.postprocessor = Some(name);
                job.progress.speed = None;
                job.progress.eta = None;
            }),
        }
    }
}

/// Всё, что нужно склейке плейлиста, — чтобы не тащить десяток параметров.
struct MergeCtx<'a> {
    id: u64,
    request: &'a DownloadRequest,
    parts: &'a [MergePart],
    paths: &'a ToolPaths,
    ffmpeg: &'a Path,
    work: &'a Path,
    cancel: watch::Receiver<bool>,
}

fn disk(path: &Path) -> impl FnOnce(std::io::Error) -> Failure + '_ {
    move |e| Failure::Error {
        kind: DownloadErrorKind::Disk,
        message: format!("{}: {e}", path.display()),
    }
}

/// Папка задачи (своя → из настроек → «Загрузки»); создаётся, если её нет.
fn prepare_dir(
    request: &DownloadRequest,
    settings: &DownloadSettings,
) -> std::result::Result<PathBuf, Failure> {
    let dir = resolve_output_dir(request.output_dir.as_deref(), None, settings).path;
    std::fs::create_dir_all(&dir).map_err(disk(&dir))?;
    Ok(dir)
}

/// Имя файла без расширения: своё → по шаблону плейлиста → название видео.
fn base_name(request: &DownloadRequest) -> String {
    if let Some(name) = request
        .file_name
        .as_deref()
        .filter(|n| !n.trim().is_empty())
    {
        return sanitize_file_name(name);
    }
    let title = request.title.as_deref().unwrap_or("video");
    match &request.name_template {
        Some(template) => template.file_name(title),
        None => sanitize_file_name(title),
    }
}

/// Что лежит во временной папке склейки: части пронумерованы, поэтому от другого набора
/// видео или другого формата старые части не годятся.
fn work_manifest(request: &DownloadRequest, parts: &[MergePart]) -> String {
    let urls: Vec<&str> = parts.iter().map(|p| p.url.as_str()).collect();
    serde_json::json!({ "options": request.options, "urls": urls }).to_string()
}

fn prepare_work_dir(work: &Path, manifest: &str) -> std::io::Result<()> {
    let file = work.join("parts.json");
    if work.is_dir() && std::fs::read_to_string(&file).ok().as_deref() != Some(manifest) {
        std::fs::remove_dir_all(work)?;
    }
    std::fs::create_dir_all(work)?;
    std::fs::write(file, manifest)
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
        lists: Mutex<usize>,
        finished: Mutex<Vec<(u64, JobStatus)>>,
    }

    fn env(dir: &Path, tools: Option<ToolPaths>) -> Arc<TestEnv> {
        Arc::new(TestEnv {
            dir: dir.into(),
            tools,
            events: Mutex::default(),
            lists: Mutex::default(),
            finished: Mutex::default(),
        })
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
        fn list_changed(&self, _jobs: &[Job]) {
            *self.lists.lock().unwrap() += 1;
        }
        fn job_finished(&self, job: &Job) {
            self.finished.lock().unwrap().push((job.id, job.status));
        }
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
            name_template: None,
            on_file_exists: None,
            group: None,
            merge: None,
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
        let env = env(dir.path(), None);
        let queue = DownloadQueue::new(env.clone(), tokio::runtime::Handle::current());
        let job = queue.add(request("https://youtu.be/x")).unwrap();
        let job = wait_until(&queue, job.id, |s| !s.is_active()).await;
        assert_eq!(job.status, JobStatus::Failed);
        assert_eq!(job.error.unwrap().kind, DownloadErrorKind::ToolsMissing);
        // Повтор ставит задачу обратно в очередь.
        queue.retry(job.id).unwrap();
        wait_until(&queue, job.id, |s| s == JobStatus::Failed).await;
        // Каждое завершение (и после повтора) сообщается истории — уже с итоговым статусом.
        for _ in 0..50 {
            if env.finished.lock().unwrap().len() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            *env.finished.lock().unwrap(),
            vec![(job.id, JobStatus::Failed), (job.id, JobStatus::Failed)]
        );
    }

    #[tokio::test]
    async fn queued_job_can_be_canceled_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let env = env(dir.path(), None);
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
        let env = env(dir.path(), None);
        let queue = DownloadQueue::new(env, tokio::runtime::Handle::current());
        assert!(queue.add(request("   ")).is_err());
    }

    #[tokio::test]
    async fn batch_is_added_in_order_with_one_list_update() {
        let dir = tempfile::tempdir().unwrap();
        let env = env(dir.path(), None);
        let queue = DownloadQueue::new(env.clone(), tokio::runtime::Handle::current());
        let hold = queue.hold().unwrap();
        let jobs = queue
            .add_many(vec![
                request("https://youtu.be/a"),
                request("https://youtu.be/b"),
            ])
            .unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(*env.lists.lock().unwrap(), 1);
        let urls: Vec<String> = queue.list().into_iter().map(|j| j.request.url).collect();
        assert_eq!(urls, ["https://youtu.be/a", "https://youtu.be/b"]);
        drop(hold);

        // Пустая ссылка в пачке — ошибка, и в очередь не попадает ничего.
        let before = queue.list().len();
        assert!(
            queue
                .add_many(vec![request("https://youtu.be/c"), request(" ")])
                .is_err()
        );
        assert_eq!(queue.list().len(), before);
    }

    /// PL-8: видео плейлиста, которое уже лежит в папке под тем же именем, пропускается —
    /// без запуска yt-dlp (здесь его и нет).
    #[tokio::test]
    async fn playlist_video_already_on_disk_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let env = env(dir.path(), None);
        let queue = DownloadQueue::new(env, tokio::runtime::Handle::current());
        std::fs::write(dir.path().join("03 - Test.mp4"), b"done").unwrap();
        let template = |n| NameTemplate {
            template: "{n} - {title}".into(),
            number: n,
            width: 2,
            playlist: "P".into(),
            channel: None,
            video_id: None,
            upload_date: None,
        };
        let mut have = request("https://youtu.be/a");
        have.name_template = Some(template(3));
        have.on_file_exists = Some(FileExistsPolicy::Skip);
        let mut missing = have.clone();
        missing.name_template = Some(template(4));

        let jobs = queue.add_many(vec![have, missing]).unwrap();
        let a = wait_until(&queue, jobs[0].id, |s| !s.is_active()).await;
        let b = wait_until(&queue, jobs[1].id, |s| !s.is_active()).await;
        assert_eq!(a.status, JobStatus::Skipped);
        assert_eq!(a.output_path.unwrap(), dir.path().join("03 - Test.mp4"));
        // Второго файла нет — дошло до компонентов, которых в тесте нет.
        assert_eq!(b.status, JobStatus::Failed);
        assert_eq!(b.error.unwrap().kind, DownloadErrorKind::ToolsMissing);
    }

    fn managed_tool(tool: crate::deps::Tool) -> Option<PathBuf> {
        let bin = dirs::data_local_dir()?
            .join("io.github.ytdownloader.desktop")
            .join("bin");
        crate::deps::DependencyManager::new(bin)
            .ok()?
            .resolve(tool, crate::deps::ToolSource::Managed)
    }

    /// Склейка через настоящий ffmpeg (установленный приложением), без сети: части уже
    /// «скачаны» во временную папку — так же продолжается склейка после ошибки.
    /// Части разного размера кадра → перекодирование; главы — названия видео.
    /// Запуск: `cargo test -p ytd-core real_merge -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs ffmpeg installed by the app"]
    async fn real_merge_of_prepared_parts() {
        let ffmpeg = managed_tool(crate::deps::Tool::Ffmpeg).expect("install components first");
        let dir = tempfile::tempdir().unwrap();
        let tools = ToolPaths {
            ytdlp: PathBuf::from("yt-dlp-is-not-needed"),
            ffmpeg: Some(ffmpeg.clone()),
            deno: None,
            cache_dir: None,
            cookies: None,
        };
        let env = env(dir.path(), Some(tools));
        let queue = DownloadQueue::new(env, tokio::runtime::Handle::current());

        let mut req = request("https://www.youtube.com/playlist?list=PL");
        req.title = Some("Плейлист: тест".into());
        req.merge = Some(vec![
            MergePart {
                url: "https://youtu.be/a".into(),
                title: "Первое".into(),
            },
            MergePart {
                url: "https://youtu.be/b".into(),
                title: "Второе = 2".into(),
            },
        ]);
        let work = dir.path().join(".Плейлист- тест.parts");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(
            work.join("parts.json"),
            work_manifest(&req, req.merge.as_deref().unwrap()),
        )
        .unwrap();
        for (name, size) in [("0001.mp4", "320x240"), ("0002.mp4", "640x360")] {
            let ok = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-f", "lavfi", "-i"])
                .arg(format!("testsrc=d=2:s={size}:r=30"))
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=d=2:r=44100",
                    "-shortest",
                    "-pix_fmt",
                    "yuv420p",
                ])
                .arg(work.join(name))
                .status()
                .unwrap()
                .success();
            assert!(ok);
        }

        let job = queue.add(req).unwrap();
        let job = wait_until(&queue, job.id, |s| !s.is_active()).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        let out = job.output_path.unwrap();
        assert_eq!(out, dir.path().join("Плейлист- тест.mp4"));
        assert!(!work.exists(), "temporary parts are removed");

        let info = merge::probe(&merge::ffprobe_path(&ffmpeg), &out)
            .await
            .unwrap();
        assert!(
            (info.duration - 4.0).abs() < 0.3,
            "duration {}",
            info.duration
        );
        let v = info.video.unwrap();
        assert_eq!((v.width, v.height), (640, 360));
        let chapters = std::process::Command::new(merge::ffprobe_path(&ffmpeg))
            .args(["-v", "error", "-show_chapters", "-of", "csv"])
            .arg(&out)
            .output()
            .unwrap();
        let chapters = String::from_utf8_lossy(&chapters.stdout);
        println!("{chapters}");
        assert!(chapters.contains("Первое") && chapters.contains("Второе = 2"));
    }

    /// Плейлист целиком через настоящий yt-dlp: состав по ссылке, имя по шаблону с {date}
    /// (точную дату очередь узнаёт сама), повторный запуск ничего не качает (PL-8),
    /// склейка двух частей в один mp3 с главами (PL-6).
    /// Запуск: `cargo test -p ytd-core real_playlist -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs installed components and network"]
    async fn real_playlist_files_and_merge() {
        use crate::deps::Tool;
        use crate::ytdlp::LinkInfo;

        let tools = ToolPaths {
            ytdlp: managed_tool(Tool::YtDlp).expect("install components in the app first"),
            ffmpeg: Some(managed_tool(Tool::Ffmpeg).expect("install components in the app first")),
            deno: managed_tool(Tool::Deno),
            cache_dir: None,
            cookies: None,
        };
        // «Uploads from jawed»: одно 19-секундное видео «Me at the zoo» (2005-04-24).
        let url = "https://www.youtube.com/playlist?list=UU4QobU6STFB0P71PMvOGN5A";
        let LinkInfo::Playlist(pl) = ytdlp::probe_link(&tools, url).await.unwrap() else {
            panic!("expected a playlist");
        };
        println!("{} — {} entries", pl.title, pl.entries.len());
        let entry = pl.entries.first().expect("playlist is not empty").clone();
        assert_eq!(entry.id, "jNQXAC9IVRw");
        assert!(
            entry.approx_timestamp.is_some(),
            "approximate date requested"
        );

        let dir = tempfile::tempdir().unwrap();
        let env = env(dir.path(), Some(tools.clone()));
        let queue = DownloadQueue::new(env, tokio::runtime::Handle::current());
        let video = || {
            let mut r = request(&entry.url);
            r.title = Some(entry.title.clone());
            r.name_template = Some(NameTemplate {
                template: "{n} {date} {title}".into(),
                number: 1,
                width: 0,
                playlist: pl.title.clone(),
                channel: entry.channel.clone(),
                video_id: Some(entry.id.clone()),
                upload_date: None,
            });
            r.on_file_exists = Some(FileExistsPolicy::Skip);
            r
        };
        let a = queue.add_many(vec![video()]).unwrap().remove(0);
        let a = wait_until(&queue, a.id, |s| !s.is_active()).await;
        assert_eq!(a.status, JobStatus::Done, "{:?}", a.error);
        let expected = dir.path().join("1 2005-04-24 Me at the zoo.mp4");
        assert_eq!(a.output_path.as_deref(), Some(expected.as_path()));

        // Второй запуск того же плейлиста в ту же папку — уже скачано.
        let b = queue.add_many(vec![video()]).unwrap().remove(0);
        let b = wait_until(&queue, b.id, |s| !s.is_active()).await;
        assert_eq!(b.status, JobStatus::Skipped);

        // Склейка: одно видео дважды → mp3 с двумя главами.
        let mut merged = request(url);
        merged.title = Some(pl.title.clone());
        merged.options.mode = DownloadMode::AudioOnly;
        merged.merge = Some(vec![
            MergePart {
                url: entry.url.clone(),
                title: "Часть 1".into(),
            },
            MergePart {
                url: entry.url.clone(),
                title: "Часть 2".into(),
            },
        ]);
        let c = queue.add(merged).unwrap();
        let c = wait_until(&queue, c.id, |s| !s.is_active()).await;
        assert_eq!(c.status, JobStatus::Done, "{:?}", c.error);
        let out = c.output_path.unwrap();
        println!("merged: {}", out.display());
        let ffmpeg = tools.ffmpeg.unwrap();
        let info = merge::probe(&merge::ffprobe_path(&ffmpeg), &out)
            .await
            .unwrap();
        assert!(
            (info.duration - 38.0).abs() < 2.0,
            "duration {}",
            info.duration
        );
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".parts"))
            .collect();
        assert!(leftovers.is_empty(), "leftovers: {leftovers:?}");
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
            cookies: None,
        };
        println!("{tools:#?}");
        let dir = tempfile::tempdir().unwrap();
        let env = env(dir.path(), Some(tools));
        let queue = DownloadQueue::new(env.clone(), tokio::runtime::Handle::current());
        // «Me at the zoo» (2005) — 19 секунд, первое видео YouTube, от его сооснователя.
        // Для настоящих тестов — только такие видео или под свободной лицензией.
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
        // «Big Buck Bunny» от Blender Foundation — лицензия CC BY.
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
