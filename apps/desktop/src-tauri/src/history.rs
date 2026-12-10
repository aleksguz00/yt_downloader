//! История загрузок (GEN-3) и системные уведомления о завершении загрузок (GEN-5).

use std::path::Path;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use ytd_core::history::HistoryEntry;
use ytd_core::jobs::Job;
use ytd_core::{Error, ErrorCode, ErrorPayload};

use crate::commands::CmdResult;
use crate::state::AppState;

/// Запись истории добавлена или обновлена (после повтора): `HistoryEntry`.
pub const EVENT_ENTRY: &str = "history:entry";
/// Пользователь нажал на уведомление — интерфейс открывает очередь.
pub const EVENT_NOTIFICATION_CLICKED: &str = "notification:clicked";

/// Записывает закончившуюся задачу очереди (вызывается из `TauriJobEnv`).
pub fn record(app: &AppHandle, job: &Job) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if let Some(entry) = state.history.record(job) {
        let _ = app.emit(EVENT_ENTRY, entry);
    }
}

#[tauri::command]
pub fn history_list(state: State<'_, AppState>) -> Vec<HistoryEntry> {
    state.history.list()
}

#[tauri::command]
pub fn history_remove(state: State<'_, AppState>, ids: Vec<u64>) -> CmdResult<()> {
    Ok(state.history.remove(&ids)?)
}

#[tauri::command]
pub fn history_clear(state: State<'_, AppState>) -> CmdResult<()> {
    Ok(state.history.clear()?)
}

/// Ставит записи снова в очередь; результат обновит эти же записи.
#[tauri::command]
pub fn history_retry(state: State<'_, AppState>, ids: Vec<u64>) -> CmdResult<Vec<Job>> {
    let queue = &state.queue;
    Ok(state
        .history
        .retry(&ids, |requests| queue.add_many(requests))?)
}

fn entry(state: &AppState, id: u64) -> CmdResult<HistoryEntry> {
    Ok(state
        .history
        .get(id)
        .ok_or_else(|| Error::NotFound(format!("history entry {id}")))?)
}

fn opener_error(e: impl std::fmt::Display) -> ErrorPayload {
    ErrorPayload::new(ErrorCode::Internal, e.to_string())
}

fn file_not_found(path: Option<&Path>) -> ErrorPayload {
    let what = path.map_or_else(|| "file".to_owned(), |p| p.display().to_string());
    Error::NotFound(what).into()
}

/// Открывает скачанный файл программой по умолчанию.
#[tauri::command]
pub fn history_open(app: AppHandle, state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    let entry = entry(&state, id)?;
    let path = entry.output_path.as_deref();
    let Some(path) = path.filter(|p| p.exists()) else {
        return Err(file_not_found(path));
    };
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(opener_error)
}

/// Показывает файл в файловом менеджере. Файла уже нет — открывает его папку, если она есть.
#[tauri::command]
pub fn history_reveal(app: AppHandle, state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    let entry = entry(&state, id)?;
    let path = entry.output_path.as_deref();
    match path {
        Some(p) if p.exists() => app.opener().reveal_item_in_dir(p).map_err(opener_error),
        Some(p) => match p.parent().filter(|dir| dir.is_dir()) {
            Some(dir) => app
                .opener()
                .open_path(dir.to_string_lossy(), None::<&str>)
                .map_err(opener_error),
            None => Err(file_not_found(path)),
        },
        None => Err(file_not_found(None)),
    }
}

/// Системное уведомление (GEN-5). Текст присылает интерфейс — он знает язык и переводы.
/// Пока окно приложения активно, уведомление не нужно: всё видно и так. `true` — показано.
#[tauri::command]
pub fn notify(app: AppHandle, title: String, body: String) -> CmdResult<bool> {
    let focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if focused {
        return Ok(false);
    }
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(opener_error)?;
    Ok(true)
}

/// Нажатие на уведомление — показать окно приложения поверх остальных и открыть очередь.
pub fn handle_clicks(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.notification().on_action(move |action| {
        if action.action_id() != "tap" {
            return;
        }
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        let _ = handle.emit(EVENT_NOTIFICATION_CLICKED, ());
    });
}
