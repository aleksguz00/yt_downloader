//! Вход в аккаунт YouTube (этап 7, ACC-1, ACC-4). Логика — в `ytd_core::account`.

use tauri::State;
use ytd_core::account::{self, Account, BrowserInfo, LoginRequest};
use ytd_core::ytdlp::account::check;

use crate::commands::CmdResult;
use crate::state::AppState;

/// Текущий вход (без запросов в сеть); `null` — не вошли.
#[tauri::command]
pub fn account_status(state: State<'_, AppState>) -> Option<Account> {
    state.account.get()
}

/// Поддерживаемые браузеры и найден ли каждый на этом компьютере.
#[tauri::command]
pub fn account_browsers() -> Vec<BrowserInfo> {
    account::browsers()
}

/// Вход: cookies проверяются запуском yt-dlp и сохраняются, только если YouTube пустил.
#[tauri::command]
pub async fn account_login(
    state: State<'_, AppState>,
    request: LoginRequest,
) -> CmdResult<Account> {
    let mut paths = state.tool_paths()?;
    let pending = state.account.prepare(request)?;
    paths.cookies = Some(pending.cookies());
    let checked = check(&paths).await?;
    Ok(state.account.commit(pending, checked.name)?)
}

/// Проверить сохранённый вход заново (не отозвал ли YouTube cookies).
#[tauri::command]
pub async fn account_check(state: State<'_, AppState>) -> CmdResult<Account> {
    let paths = state.tool_paths()?;
    let checked = check(&paths).await?;
    Ok(state.account.touch(checked.name)?)
}

/// Выход: удаляет сведения о входе и копию cookies (ACC-4).
#[tauri::command]
pub fn account_logout(state: State<'_, AppState>) -> CmdResult<()> {
    Ok(state.account.logout()?)
}
