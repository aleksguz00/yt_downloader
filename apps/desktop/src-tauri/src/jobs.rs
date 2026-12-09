//! Предпросмотр ссылки и очередь загрузок (DL-1…DL-8).

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use ytd_core::jobs::{DownloadRequest, Job, JobEnv};
use ytd_core::settings::DownloadSettings;
use ytd_core::ytdlp::{self, ToolPaths, VideoInfo};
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
}

#[tauri::command]
pub async fn probe_url(state: State<'_, AppState>, url: String) -> CmdResult<VideoInfo> {
    let paths = state.tool_paths()?;
    Ok(ytdlp::probe(&paths, url.trim()).await?)
}

#[tauri::command]
pub fn jobs_list(state: State<'_, AppState>) -> Vec<Job> {
    state.queue.list()
}

#[tauri::command]
pub fn jobs_add(state: State<'_, AppState>, request: DownloadRequest) -> CmdResult<Job> {
    Ok(state.queue.add(request)?)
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
