//! Обновление самого приложения (UPD-6): tauri-plugin-updater + GitHub Releases.
//!
//! Приложение скачивает `latest.json` последнего опубликованного релиза (адрес и публичный
//! ключ — в `tauri.conf.json` → `plugins.updater`), сравнивает версию со своей и, если она
//! новее, по команде пользователя скачивает установщик, проверяет его подпись и ставит.
//! Подробности — docs/adr/0002-app-auto-update.md.

use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use ytd_core::info::{AppUpdate, AppUpdateProgress};
use ytd_core::{Error, ErrorCode, ErrorPayload};

use crate::commands::CmdResult;
use crate::state::AppState;

/// Найдена новая версия: `AppUpdate`.
pub const EVENT_AVAILABLE: &str = "app-update:available";
/// Прогресс скачивания обновления: `AppUpdateProgress`.
pub const EVENT_PROGRESS: &str = "app-update:progress";

/// Страница релиза — для установок, которые нельзя обновить изнутри (deb, rpm, pacman).
const RELEASES_URL: &str = "https://github.com/aleksguz00/yt_downloader/releases/latest";

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(5);
const RECHECK_EVERY: Duration = Duration::from_secs(12 * 3600);
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// Последняя найденная новая версия (чтобы интерфейс получил её и после перезагрузки страницы).
#[derive(Default)]
pub struct AppUpdateState(Mutex<Option<AppUpdate>>);

impl AppUpdateState {
    fn set(&self, update: Option<AppUpdate>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = update;
    }

    fn get(&self) -> Option<AppUpdate> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Windows-установщик и AppImage обновляются сами; системные пакеты — нет
/// (их файлы принадлежат root и менеджеру пакетов).
fn can_install() -> bool {
    cfg!(windows) || std::env::var_os("APPIMAGE").is_some()
}

fn describe(update: &Update) -> AppUpdate {
    AppUpdate {
        version: update.version.clone(),
        current_version: update.current_version.clone(),
        notes: update.body.clone().filter(|b| !b.trim().is_empty()),
        date: update.date.map(|d| d.date().to_string()),
        can_install: can_install(),
    }
}

fn update_error(e: tauri_plugin_updater::Error) -> ErrorPayload {
    use tauri_plugin_updater::Error as E;
    let code = match e {
        E::Reqwest(_) | E::Network(_) => ErrorCode::Network,
        E::Minisign(_) | E::Base64(_) | E::SignatureUtf8(_) => ErrorCode::Checksum,
        _ => ErrorCode::Internal,
    };
    tracing::warn!(error = %e, "app update failed");
    ErrorPayload::new(code, e.to_string())
}

async fn fetch(app: &AppHandle) -> CmdResult<Option<Update>> {
    let updater = app
        .updater_builder()
        .on_before_exit(|| tracing::info!("exiting to run the update installer"))
        .build()
        .map_err(update_error)?;
    match updater.check().await {
        Ok(update) => Ok(update),
        // Ни одного опубликованного релиза ещё нет — обновлений тоже нет.
        Err(tauri_plugin_updater::Error::ReleaseNotFound) => Ok(None),
        Err(e) => Err(update_error(e)),
    }
}

async fn check_and_store(app: &AppHandle) -> CmdResult<Option<AppUpdate>> {
    let found = fetch(app).await?.as_ref().map(describe);
    if let Some(update) = &found {
        tracing::info!(version = %update.version, "app update available");
        let _ = app.emit(EVENT_AVAILABLE, update);
    }
    app.state::<AppUpdateState>().set(found.clone());
    Ok(found)
}

/// Найденное ранее обновление (без запроса в сеть).
#[tauri::command]
pub fn app_update_status(state: State<'_, AppUpdateState>) -> Option<AppUpdate> {
    state.get()
}

/// Проверить обновления сейчас (кнопка в настройках).
#[tauri::command]
pub async fn app_update_check(app: AppHandle) -> CmdResult<Option<AppUpdate>> {
    check_and_store(&app).await
}

/// Скачать и установить обновление, затем перезапустить приложение.
/// Для системных пакетов — открыть страницу релиза.
#[tauri::command]
pub async fn app_update_install(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    if !can_install() {
        return app
            .opener()
            .open_url(RELEASES_URL, None::<&str>)
            .map_err(|e| ErrorPayload::new(ErrorCode::Internal, e.to_string()));
    }
    // Пока идут загрузки, не обновляемся: перезапуск оборвал бы их.
    let _hold = state
        .queue
        .hold()
        .ok_or_else(|| Error::Busy("downloads in progress".into()))?;
    let update = fetch(&app)
        .await?
        .ok_or_else(|| Error::NotFound("app update".into()))?;
    tracing::info!(version = %update.version, "installing app update");

    let mut downloaded: u64 = 0;
    let mut last_emit: Option<std::time::Instant> = None;
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                if last_emit.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
                    last_emit = Some(std::time::Instant::now());
                    let _ = app.emit(EVENT_PROGRESS, AppUpdateProgress { downloaded, total });
                }
            },
            || tracing::info!("app update downloaded, installing"),
        )
        .await
        .map_err(update_error)?;

    // Windows сюда не доходит: установщик сам закрывает и снова запускает приложение.
    tracing::info!("app update installed, restarting");
    app.restart()
}

/// Проверка вскоре после запуска и затем раз в 12 часов, если включена в настройках.
pub fn spawn_background_checks(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            if app.state::<AppState>().settings.get().check_app_updates {
                // Ошибка сети в фоне — не повод беспокоить пользователя, она уже в логе.
                let _ = check_and_store(&app).await;
            }
            tokio::time::sleep(RECHECK_EVERY).await;
        }
    });
}
