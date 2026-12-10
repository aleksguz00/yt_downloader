//! История загрузок (GEN-3): что, когда и куда скачано; повтор неудачных.
//!
//! Хранится в JSON-файле в каталоге данных приложения — как настройки, без базы данных
//! (почему — ADR 0006). В историю попадают завершённые загрузки: готовые и с ошибкой.
//! Пропущенные («файл уже есть») и отменённые не записываются — с ними ничего не произошло.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::fsutil::{unix_now, write_atomic};
use crate::jobs::{DownloadRequest, Job, JobError, JobStatus, SkippedPart};
use crate::{Error, Result};

pub const HISTORY_FILE: &str = "history.json";
const CORRUPTED_FILE: &str = "history.corrupted.json";
const FORMAT_VERSION: u32 = 1;
/// Сколько записей хранить: старые удаляются. Плейлист — по записи на видео,
/// так что это несколько десятков плейлистов; файл при этом — около мегабайта.
pub const MAX_ENTRIES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryStatus {
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryEntry {
    #[ts(type = "number")]
    pub id: u64,
    /// Что скачивали — по нему же «Повторить» ставит загрузку в очередь заново.
    pub request: DownloadRequest,
    pub status: HistoryStatus,
    /// Итоговый файл (для готовых).
    pub output_path: Option<PathBuf>,
    /// Размер файла, байт.
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    pub error: Option<JobError>,
    /// Видео плейлиста, не вошедшие в склеенный файл (PL-7).
    #[serde(default)]
    pub skipped: Vec<SkippedPart>,
    /// Когда закончилась загрузка (последняя попытка), Unix-время в секундах.
    #[ts(type = "number")]
    pub finished_at: u64,
    /// Файла на диске уже нет (удалили или переместили). Проверяется при выдаче списка.
    #[serde(default)]
    pub file_missing: bool,
}

impl HistoryEntry {
    fn check_file(mut self) -> Self {
        self.file_missing = self.status == HistoryStatus::Done
            && self.output_path.as_deref().is_none_or(|p| !p.exists());
        self
    }
}

/// Файл истории целиком.
#[derive(Serialize)]
struct FileOut<'a> {
    version: u32,
    entries: &'a [HistoryEntry],
}

/// Записи читаются по одной: запись, которую не разобрать (файл правили руками),
/// пропускается, а не обнуляет всю историю.
#[derive(Deserialize)]
struct FileIn {
    #[serde(default)]
    entries: Vec<serde_json::Value>,
}

#[derive(Default)]
struct Inner {
    /// От старых к новым.
    entries: Vec<HistoryEntry>,
    next_id: u64,
    /// Задача очереди → запись истории: повтор задачи (в очереди или из истории)
    /// обновляет ту же запись, а не добавляет вторую.
    by_job: HashMap<u64, u64>,
}

impl Inner {
    fn position(&self, id: u64) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }
}

/// История загрузок: копия в памяти + JSON-файл. Потокобезопасна.
pub struct HistoryStore {
    path: PathBuf,
    /// Сколько записей хранить ([`MAX_ENTRIES`]; в тестах — меньше).
    limit: usize,
    inner: Mutex<Inner>,
}

impl HistoryStore {
    /// Открывает историю в каталоге `dir`. Ничего не роняет: нет файла — пустая история,
    /// повреждённый файл переименовывается в `history.corrupted.json`.
    pub fn open(dir: &Path) -> Self {
        Self::open_with_limit(dir, MAX_ENTRIES)
    }

    fn open_with_limit(dir: &Path, limit: usize) -> Self {
        if let Err(e) = fs::create_dir_all(dir) {
            tracing::warn!(error = %e, "cannot create history directory");
        }
        let path = dir.join(HISTORY_FILE);
        let entries = load(&path, limit);
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        tracing::info!(count = entries.len(), "history loaded");
        Self {
            path,
            limit,
            inner: Mutex::new(Inner {
                entries,
                next_id,
                by_job: HashMap::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, inner: &Inner) -> Result<()> {
        let file = FileOut {
            version: FORMAT_VERSION,
            entries: &inner.entries,
        };
        write_atomic(&self.path, &serde_json::to_vec(&file)?)
    }

    /// Сохраняет; ошибку только пишет в лог — загрузка уже прошла, история вторична.
    fn save_logged(&self, inner: &Inner) {
        if let Err(e) = self.save(inner) {
            tracing::warn!(error = %e, "cannot save history");
        }
    }

    /// Все записи, новые сверху.
    pub fn list(&self) -> Vec<HistoryEntry> {
        let entries: Vec<HistoryEntry> = self.lock().entries.iter().rev().cloned().collect();
        entries.into_iter().map(HistoryEntry::check_file).collect()
    }

    pub fn get(&self, id: u64) -> Option<HistoryEntry> {
        let inner = self.lock();
        let entry = inner.entries.iter().find(|e| e.id == id).cloned();
        drop(inner);
        entry.map(HistoryEntry::check_file)
    }

    /// Записывает закончившуюся задачу очереди. `None` — задача в историю не попадает
    /// (пропущена или отменена). Повтор той же задачи заменяет её прежнюю запись
    /// и поднимает её наверх.
    pub fn record(&self, job: &Job) -> Option<HistoryEntry> {
        let status = match job.status {
            JobStatus::Done => HistoryStatus::Done,
            JobStatus::Failed => HistoryStatus::Failed,
            _ => return None,
        };
        let mut inner = self.lock();
        let previous = inner
            .by_job
            .get(&job.id)
            .copied()
            .and_then(|id| inner.position(id));
        let id = match previous {
            Some(pos) => inner.entries.remove(pos).id,
            None => {
                let id = inner.next_id;
                inner.next_id += 1;
                id
            }
        };
        inner.by_job.insert(job.id, id);

        let size = match status {
            HistoryStatus::Done => job
                .output_path
                .as_deref()
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.len())
                .or(job.progress.total),
            HistoryStatus::Failed => None,
        };
        let entry = HistoryEntry {
            id,
            request: job.request.clone(),
            status,
            output_path: job.output_path.clone(),
            size,
            error: job.error.clone(),
            skipped: job.skipped.clone(),
            finished_at: unix_now(),
            file_missing: false,
        };
        inner.entries.push(entry.clone());
        let excess = inner.entries.len().saturating_sub(self.limit);
        if excess > 0 {
            inner.entries.drain(..excess);
        }
        self.save_logged(&inner);
        drop(inner);
        Some(entry.check_file())
    }

    /// Ставит записи снова в очередь (`add` — добавление в очередь, по порядку `ids`)
    /// и связывает новые задачи с записями: результат повтора обновит эти же записи.
    /// Блокировка истории держится до связывания, поэтому даже мгновенно упавшая
    /// задача не создаст лишнюю запись.
    pub fn retry(
        &self,
        ids: &[u64],
        add: impl FnOnce(Vec<DownloadRequest>) -> Result<Vec<Job>>,
    ) -> Result<Vec<Job>> {
        let mut inner = self.lock();
        let found: Vec<(u64, DownloadRequest)> = ids
            .iter()
            .filter_map(|&id| {
                let entry = inner.entries.iter().find(|e| e.id == id)?;
                Some((id, entry.request.clone()))
            })
            .collect();
        if found.is_empty() {
            return Err(Error::NotFound(format!("history entries {ids:?}")));
        }
        let (entry_ids, requests): (Vec<u64>, Vec<DownloadRequest>) = found.into_iter().unzip();
        let jobs = add(requests)?;
        for (job, entry_id) in jobs.iter().zip(entry_ids) {
            inner.by_job.insert(job.id, entry_id);
        }
        Ok(jobs)
    }

    /// Убирает записи из истории (файлы не трогает).
    pub fn remove(&self, ids: &[u64]) -> Result<()> {
        let mut inner = self.lock();
        let before = inner.entries.len();
        inner.entries.retain(|e| !ids.contains(&e.id));
        if inner.entries.len() != before {
            self.save(&inner)?;
        }
        Ok(())
    }

    /// Очищает историю (файлы не трогает).
    pub fn clear(&self) -> Result<()> {
        let mut inner = self.lock();
        inner.entries.clear();
        self.save(&inner)?;
        tracing::info!("history cleared");
        Ok(())
    }
}

fn load(path: &Path, limit: usize) -> Vec<HistoryEntry> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            tracing::warn!(error = %e, "cannot read history file, starting empty");
            return Vec::new();
        }
    };
    let file = match serde_json::from_str::<FileIn>(&raw) {
        Ok(file) => file,
        Err(e) => {
            let backup = path.with_file_name(CORRUPTED_FILE);
            tracing::warn!(error = %e, backup = %backup.display(), "history file is corrupted, starting empty");
            if let Err(e) = fs::rename(path, &backup) {
                tracing::warn!(error = %e, "cannot back up corrupted history file");
            }
            return Vec::new();
        }
    };
    let total = file.entries.len();
    let mut entries: Vec<HistoryEntry> = file
        .entries
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect();
    if entries.len() != total {
        tracing::warn!(
            skipped = total - entries.len(),
            "some history entries could not be read"
        );
    }
    let excess = entries.len().saturating_sub(limit);
    entries.drain(..excess);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::{JobGroup, JobProgress};
    use crate::settings::{AudioFormat, CodecPreference, Container, DownloadMode};
    use crate::ytdlp::errors::DownloadErrorKind;
    use crate::ytdlp::format::FormatOptions;

    fn request(url: &str) -> DownloadRequest {
        DownloadRequest {
            url: url.into(),
            title: Some("Title".into()),
            thumbnail: None,
            duration: Some(61.0),
            options: FormatOptions {
                mode: DownloadMode::VideoAudio,
                max_height: Some(720),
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

    fn job(id: u64, status: JobStatus, output: Option<PathBuf>) -> Job {
        Job {
            id,
            request: request(&format!("https://youtu.be/{id}")),
            status,
            progress: JobProgress::default(),
            output_path: output,
            error: (status == JobStatus::Failed).then(|| JobError {
                kind: DownloadErrorKind::Network,
                message: "timed out".into(),
                suggest_update: false,
            }),
            skipped: Vec::new(),
            created_at: 0,
        }
    }

    #[test]
    fn records_only_done_and_failed() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path());
        assert!(store.record(&job(1, JobStatus::Skipped, None)).is_none());
        assert!(store.record(&job(2, JobStatus::Canceled, None)).is_none());
        assert!(
            store
                .record(&job(3, JobStatus::Downloading, None))
                .is_none()
        );
        let failed = store.record(&job(4, JobStatus::Failed, None)).unwrap();
        assert_eq!(failed.status, HistoryStatus::Failed);
        assert_eq!(failed.error.unwrap().kind, DownloadErrorKind::Network);
        assert!(
            !failed.file_missing,
            "failed downloads have no file to miss"
        );
        assert_eq!(store.list().len(), 1);
    }

    #[test]
    fn done_entry_has_size_and_notices_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("video.mp4");
        fs::write(&file, b"12345").unwrap();
        let store = HistoryStore::open(dir.path());
        let entry = store
            .record(&job(1, JobStatus::Done, Some(file.clone())))
            .unwrap();
        assert_eq!(entry.size, Some(5));
        assert!(!entry.file_missing);
        fs::remove_file(&file).unwrap();
        assert!(store.list()[0].file_missing);
        assert!(store.get(entry.id).unwrap().file_missing);
    }

    #[test]
    fn retry_of_same_job_replaces_entry_and_moves_it_up() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path());
        let first = store.record(&job(1, JobStatus::Failed, None)).unwrap();
        store.record(&job(2, JobStatus::Failed, None)).unwrap();
        // Задачу 1 повторили в очереди — теперь она готова.
        let again = store.record(&job(1, JobStatus::Done, None)).unwrap();
        assert_eq!(again.id, first.id);
        let list = store.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, first.id);
        assert_eq!(list[0].status, HistoryStatus::Done);
    }

    #[test]
    fn retry_from_history_links_new_jobs_to_entries() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path());
        let a = store.record(&job(1, JobStatus::Failed, None)).unwrap();
        let b = store.record(&job(2, JobStatus::Failed, None)).unwrap();
        let mut added = Vec::new();
        let jobs = store
            .retry(&[b.id, a.id, 999], |requests| {
                added = requests.iter().map(|r| r.url.clone()).collect();
                Ok(vec![
                    job(50, JobStatus::Queued, None),
                    job(51, JobStatus::Queued, None),
                ])
            })
            .unwrap();
        assert_eq!(jobs.len(), 2);
        // Порядок — как просили; неизвестный id пропущен.
        assert_eq!(added, vec!["https://youtu.be/2", "https://youtu.be/1"]);
        // Новая задача 51 — повтор записи `a`: результат обновляет её.
        let done = store.record(&job(51, JobStatus::Done, None)).unwrap();
        assert_eq!(done.id, a.id);
        assert_eq!(store.list().len(), 2);

        assert!(store.retry(&[999], |_| Ok(Vec::new())).is_err());
    }

    #[test]
    fn persists_between_opens_and_continues_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path());
        let mut j = job(1, JobStatus::Failed, None);
        j.request.group = Some(JobGroup {
            id: "g1".into(),
            title: "Playlist".into(),
        });
        let first = store.record(&j).unwrap();
        drop(store);

        let reopened = HistoryStore::open(dir.path());
        let list = reopened.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].request.group.as_ref().unwrap().title, "Playlist");
        // Номера задач после перезапуска начинаются заново — это новая запись.
        let next = reopened.record(&job(1, JobStatus::Done, None)).unwrap();
        assert!(next.id > first.id);
        assert_eq!(reopened.list().len(), 2);
    }

    #[test]
    fn remove_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path());
        let a = store.record(&job(1, JobStatus::Failed, None)).unwrap();
        store.record(&job(2, JobStatus::Failed, None)).unwrap();
        store.remove(&[a.id]).unwrap();
        assert_eq!(store.list().len(), 1);
        store.clear().unwrap();
        assert!(store.list().is_empty());
        assert!(HistoryStore::open(dir.path()).list().is_empty());
    }

    #[test]
    fn keeps_only_newest_entries() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open_with_limit(dir.path(), 10);
        for id in 0..15 {
            store.record(&job(id, JobStatus::Failed, None));
        }
        let list = store.list();
        assert_eq!(list.len(), 10);
        assert_eq!(list[0].request.url, "https://youtu.be/14");
        assert_eq!(list.last().unwrap().request.url, "https://youtu.be/5");
        // Лимит действует и при чтении файла.
        drop(store);
        assert_eq!(HistoryStore::open_with_limit(dir.path(), 3).list().len(), 3);
    }

    #[test]
    fn unreadable_entries_are_skipped_and_unknown_errors_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path());
        store.record(&job(1, JobStatus::Failed, None)).unwrap();
        drop(store);
        // Запись от будущей версии (неизвестная причина ошибки) и мусорная запись.
        let path = dir.path().join(HISTORY_FILE);
        let mut file: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let entries = file["entries"].as_array_mut().unwrap();
        let mut future = entries[0].clone();
        future["id"] = 7.into();
        future["error"]["kind"] = "somethingNew".into();
        entries.push(future);
        entries.push(serde_json::json!({ "id": "nonsense" }));
        fs::write(&path, file.to_string()).unwrap();

        let list = HistoryStore::open(dir.path()).list();
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].error.as_ref().unwrap().kind,
            DownloadErrorKind::Unknown
        );
    }

    #[test]
    fn corrupted_file_is_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(HISTORY_FILE), "{ not json").unwrap();
        let store = HistoryStore::open(dir.path());
        assert!(store.list().is_empty());
        assert!(dir.path().join(CORRUPTED_FILE).exists());
    }
}
