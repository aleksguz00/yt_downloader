//! Команды «Компонентов» и фоновая проверка обновлений (UPD-1…UPD-4).

use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, State};
use ytd_core::deps::{DepsOverview, InstallProgress, Tool, ToolSource};
use ytd_core::settings::DependencySettings;

use crate::commands::CmdResult;
use crate::state::AppState;

/// Прогресс установки: `InstallProgress`.
pub const EVENT_PROGRESS: &str = "deps:progress";
/// Состояние компонентов изменилось в фоне (проверка/автообновление): `DepsOverview`.
pub const EVENT_CHANGED: &str = "deps:changed";

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(2);
const TICK: Duration = Duration::from_secs(60);

fn progress_emitter(app: &AppHandle) -> impl Fn(InstallProgress) + Send + Sync + '_ {
    move |p| {
        let _ = app.emit(EVENT_PROGRESS, p);
    }
}

fn dep_settings(state: &AppState) -> DependencySettings {
    state.settings.get().dependencies
}

#[tauri::command]
pub async fn deps_overview(state: State<'_, AppState>) -> CmdResult<DepsOverview> {
    Ok(state.deps.overview(&dep_settings(&state)).await)
}

#[tauri::command]
pub async fn deps_check_updates(state: State<'_, AppState>) -> CmdResult<DepsOverview> {
    let settings = dep_settings(&state);
    state.deps.check_updates(&settings).await;
    Ok(state.deps.overview(&settings).await)
}

#[tauri::command]
pub async fn deps_install(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: Tool,
) -> CmdResult<DepsOverview> {
    let settings = dep_settings(&state);
    state
        .deps
        .install(tool, &settings, &progress_emitter(&app))
        .await?;
    Ok(state.deps.overview(&settings).await)
}

/// Ставит все встроенные компоненты, которых ещё нет (первый запуск).
/// Ошибка одного не мешает установке остальных; возвращается первая ошибка.
#[tauri::command]
pub async fn deps_install_missing(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<DepsOverview> {
    let settings = dep_settings(&state);
    let emit = progress_emitter(&app);
    let mut first_error = None;
    for tool in Tool::ALL {
        let missing = settings.source(tool) == ToolSource::Managed
            && state.deps.resolve(tool, ToolSource::Managed).is_none();
        if missing && let Err(e) = state.deps.install(tool, &settings, &emit).await {
            first_error.get_or_insert(e);
        }
    }
    match first_error {
        Some(e) => Err(e.into()),
        None => Ok(state.deps.overview(&settings).await),
    }
}

#[tauri::command]
pub async fn deps_rollback(state: State<'_, AppState>, tool: Tool) -> CmdResult<DepsOverview> {
    state.deps.rollback(tool).await?;
    Ok(state.deps.overview(&dep_settings(&state)).await)
}

/// Проверка обновлений вскоре после запуска и затем раз в N часов (UPD-2).
/// Интервал читается из настроек на каждом шаге — изменение применяется без перезапуска.
pub fn spawn_background_checks(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        run_check(&app).await;
        let mut last_run = Instant::now();
        loop {
            tokio::time::sleep(TICK).await;
            let hours = dep_settings(&app.state::<AppState>()).check_interval_hours;
            let due =
                hours > 0 && last_run.elapsed() >= Duration::from_secs(u64::from(hours) * 3600);
            if due {
                run_check(&app).await;
                last_run = Instant::now();
            }
        }
    });
}

async fn run_check(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = dep_settings(&state);
    state.deps.check_updates(&settings).await;
    let mut overview = state.deps.overview(&settings).await;

    // Автообновление только уже установленного yt-dlp: первую установку
    // пользователь подтверждает сам (диалог первого запуска).
    // TODO(этап 3): не обновлять, пока идут загрузки.
    let ytdlp_needs_update = overview
        .tools
        .iter()
        .any(|t| t.tool == Tool::YtDlp && t.installed && t.update_available);
    if settings.auto_update_ytdlp
        && settings.ytdlp_source == ToolSource::Managed
        && ytdlp_needs_update
    {
        match state
            .deps
            .install(Tool::YtDlp, &settings, &progress_emitter(app))
            .await
        {
            Ok(version) => tracing::info!(%version, "yt-dlp auto-updated"),
            Err(e) => tracing::warn!(error = %e, "yt-dlp auto-update failed"),
        }
        overview = state.deps.overview(&settings).await;
    }
    let _ = app.emit(EVENT_CHANGED, overview);
}
