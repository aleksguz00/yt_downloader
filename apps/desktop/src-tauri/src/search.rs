//! Поиск и страницы каналов (этап 6, SRCH-1…SRCH-5).

use tauri::State;
use ytd_core::ytdlp::feed::{self, FeedPage, FeedSource};

use crate::commands::CmdResult;
use crate::state::AppState;

/// Страница выдачи поиска или вкладки канала: `offset` — сколько элементов уже показано.
#[tauri::command]
pub async fn feed_page(
    state: State<'_, AppState>,
    source: FeedSource,
    offset: u32,
    count: u32,
) -> CmdResult<FeedPage> {
    let paths = state.tool_paths()?;
    Ok(feed::feed_page(&paths, &source, offset, count).await?)
}
