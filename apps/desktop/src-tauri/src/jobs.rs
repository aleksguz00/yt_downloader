//! Предпросмотр ссылки (видео или плейлист) и очередь загрузок (DL-1…DL-8, PL-1…PL-8).

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use ytd_core::jobs::{DownloadRequest, Job, JobEnv};
use ytd_core::playlist::{self, PlanRequest, PlaylistPlan};
use ytd_core::settings::DownloadSettings;
use ytd_core::ytdlp::{self, LinkInfo, ToolPaths};
use ytd_core::{Error, ErrorCode, ErrorPayload, Result};

use crate::commands::CmdResult;
use crate::state::AppState;

/// Задача изменилась: `Job`.
pub const EVENT_UPDATE: &str = "jobs:update";
/// Изменился состав очереди: `Job[]`.
pub const EVENT_LIST: &str = "jobs:list";

/// Связь очереди из ядра с приложением: настройки, пути к программам, события в UI.
pub struct TauriJobEnv(pub AppHandle);

impl JobEnv for TauriJobEnv {
    fn download_settings(&self) -> DownloadSettings {
        self.0.state::<AppState>().settings.get().downloads
    }

    fn tool_paths(&self) -> Result<ToolPaths> {
        self.0.state::<AppState>().tool_paths()
    }

    fn job_changed(&self, job: &Job) {
        let _ = self.0.emit(EVENT_UPDATE, job);
    }

    fn list_changed(&self, jobs: &[Job]) {
        let _ = self.0.emit(EVENT_LIST, jobs);
    }

    fn job_finished(&self, job: &Job) {
        crate::history::record(&self.0, job);
    }
}

/// Что лежит по ссылке: видео с форматами или состав плейлиста.
#[tauri::command]
pub async fn probe_url(state: State<'_, AppState>, url: String) -> CmdResult<LinkInfo> {
    let paths = state.tool_paths()?;
    Ok(ytdlp::probe_link(&paths, url.trim()).await?)
}

/// Папка и итоговые имена файлов плейлиста — для предпросмотра (PL-4, PL-8).
#[tauri::command]
pub fn playlist_plan(state: State<'_, AppState>, request: PlanRequest) -> PlaylistPlan {
    playlist::plan(&request, &state.settings.get().downloads)
}

#[tauri::command]
pub fn jobs_list(state: State<'_, AppState>) -> Vec<Job> {
    state.queue.list()
}

#[tauri::command]
pub fn jobs_add(state: State<'_, AppState>, request: DownloadRequest) -> CmdResult<Job> {
    Ok(state.queue.add(request)?)
}

/// Несколько задач по порядку — одним сообщением об изменении очереди.
#[tauri::command]
pub fn jobs_add_many(
    state: State<'_, AppState>,
    requests: Vec<DownloadRequest>,
) -> CmdResult<Vec<Job>> {
    Ok(state.queue.add_many(requests)?)
}

#[tauri::command]
pub fn jobs_cancel(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    Ok(state.queue.cancel(id)?)
}

#[tauri::command]
pub fn jobs_retry(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    Ok(state.queue.retry(id)?)
}

#[tauri::command]
pub fn jobs_remove(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    Ok(state.queue.remove(id)?)
}

#[tauri::command]
pub fn jobs_clear_finished(state: State<'_, AppState>) {
    state.queue.clear_finished();
}

fn existing_output(state: &AppState, id: u64) -> CmdResult<PathBuf> {
    let path = state
        .queue
        .output_path(id)
        .filter(|p| p.exists())
        .ok_or_else(|| Error::NotFound(format!("output of job {id}")))?;
    Ok(path)
}

fn opener_error(e: impl std::fmt::Display) -> ErrorPayload {
    ErrorPayload::new(ErrorCode::Internal, e.to_string())
}

/// Открывает скачанный файл программой по умолчанию.
#[tauri::command]
pub fn jobs_open(app: AppHandle, state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    let path = existing_output(&state, id)?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(opener_error)
}

/// Показывает скачанный файл в файловом менеджере (выделенным).
#[tauri::command]
pub fn jobs_reveal(app: AppHandle, state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    let path = existing_output(&state, id)?;
    app.opener().reveal_item_in_dir(path).map_err(opener_error)
}
