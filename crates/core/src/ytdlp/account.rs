//! Проверка входа в аккаунт (этап 7, ACC-1).
//!
//! Отдельной команды «кто я» у yt-dlp нет. Два запуска параллельно:
//! - лента подписок — для неё yt-dlp сам проверяет, что cookies похожи на вход
//!   (иначе сразу «Login details are needed»), и предупреждает, если YouTube их отозвал;
//! - «Смотреть позже» — владелец этого плейлиста и есть аккаунт: отсюда имя. Не вышло —
//!   вход всё равно выполнен, просто без имени.

use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;

use super::errors::{DownloadErrorKind, mentions_expired_cookies};
use super::feed::AccountFeed;
use super::{ToolPaths, command, download_error, stderr_error};
use crate::{Error, Result};

/// Чтение cookies из браузера (Chromium — с расшифровкой) и один запрос к YouTube.
const CHECK_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone)]
pub struct AccountCheck {
    /// Имя аккаунта; `None` — узнать не удалось.
    pub name: Option<String>,
}

#[derive(Deserialize)]
struct Owner {
    channel: Option<String>,
    uploader: Option<String>,
}

struct Run {
    ok: bool,
    stdout: String,
    stderr: String,
}

/// Первый элемент ленты: сам ответ не нужен — важно, пустил ли YouTube.
async fn first_item(paths: &ToolPaths, url: &str) -> Result<Run> {
    let mut cmd = command(paths)?;
    cmd.args(["-J", "--flat-playlist", "-I", "1:1", "--", url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(CHECK_TIMEOUT, cmd.output())
        .await
        .map_err(|_| download_error("timed out while checking the account".into()))?
        .map_err(|e| Error::ToolFailed(format!("cannot start yt-dlp: {e}")))?;
    Ok(Run {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn owner_name(json: &str) -> Option<String> {
    let owner: Owner = serde_json::from_str(json).ok()?;
    owner
        .channel
        .or(owner.uploader)
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
}

/// Ответ ленты подписок → вход выполнен или почему нет.
fn verdict(subs: &Run) -> Result<()> {
    if mentions_expired_cookies(&subs.stderr) {
        return Err(Error::Download {
            kind: DownloadErrorKind::CookiesExpired,
            message: "YouTube account cookies are no longer valid".into(),
        });
    }
    if subs.ok {
        return Ok(());
    }
    match stderr_error(&subs.stderr) {
        // Гостю YouTube вместо ленты отвечает чем угодно — это и значит «не вошли».
        Error::Download {
            kind:
                DownloadErrorKind::PlaylistUnavailable
                | DownloadErrorKind::Unavailable
                | DownloadErrorKind::Unknown,
            message,
        } => Err(Error::Download {
            kind: DownloadErrorKind::LoginRequired,
            message,
        }),
        other => Err(other),
    }
}

/// Пускает ли YouTube с этими cookies (`paths.cookies`) и как зовут аккаунт.
pub async fn check(paths: &ToolPaths) -> Result<AccountCheck> {
    if !paths.signed_in() {
        return Err(Error::Download {
            kind: DownloadErrorKind::LoginRequired,
            message: "no account cookies".into(),
        });
    }
    let (subs, owner) = tokio::join!(
        first_item(paths, AccountFeed::Subscriptions.url()),
        first_item(paths, AccountFeed::WatchLater.url()),
    );
    verdict(&subs?)?;
    let name = match owner {
        Ok(run) if run.ok => owner_name(&run.stdout),
        Ok(run) => {
            tracing::warn!(error = %super::error_from_stderr(&run.stderr), "cannot get account name");
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, "cannot get account name");
            None
        }
    };
    Ok(AccountCheck { name })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ok: bool, stderr: &str) -> Run {
        Run {
            ok,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }

    fn kind(r: Result<()>) -> Option<DownloadErrorKind> {
        match r {
            Ok(()) => None,
            Err(Error::Download { kind, .. }) => Some(kind),
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    #[test]
    fn verdicts() {
        use DownloadErrorKind::*;
        assert_eq!(kind(verdict(&run(true, ""))), None);
        assert_eq!(
            kind(verdict(&run(
                false,
                "ERROR: [youtube:subscriptions] Login details are needed to download this content. \
                 Use --cookies-from-browser or --cookies for the authentication."
            ))),
            Some(LoginRequired)
        );
        assert_eq!(
            kind(verdict(&run(
                false,
                "ERROR: [youtube:tab] Unable to recognize tab page"
            ))),
            Some(LoginRequired),
            "guest page instead of the feed"
        );
        assert_eq!(
            kind(verdict(&run(
                true,
                "WARNING: [youtube:tab] The provided YouTube account cookies are no longer valid."
            ))),
            Some(CookiesExpired),
            "yt-dlp went on as a guest"
        );
        assert_eq!(
            kind(verdict(&run(
                false,
                "ERROR: could not find firefox cookies database in '/nope'"
            ))),
            Some(CookiesUnreadable)
        );
        assert_eq!(
            kind(verdict(&run(
                false,
                "ERROR: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>"
            ))),
            Some(Network)
        );
    }

    #[test]
    fn owner_name_from_watch_later() {
        assert_eq!(
            owner_name(r#"{"id": "WL", "channel": " Alex ", "uploader": "x"}"#).as_deref(),
            Some("Alex")
        );
        assert_eq!(
            owner_name(r#"{"id": "WL", "channel": null, "uploader": "Up"}"#).as_deref(),
            Some("Up")
        );
        assert_eq!(owner_name(r#"{"id": "WL"}"#), None);
        assert_eq!(owner_name("not json"), None);
    }

    /// Настоящая проверка входа и разделы аккаунта. Нужен вход: файл cookies.txt
    /// (`YTD_TEST_COOKIES=/путь/cookies.txt`) или браузер (`YTD_TEST_BROWSER=firefox`).
    /// Запуск: `YTD_TEST_BROWSER=firefox cargo test -p ytd-core real_account -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs yt-dlp installed by the app, network and a signed-in YouTube account"]
    async fn real_account() {
        use crate::account::{AccountStore, Browser, BrowserCookies, LoginRequest};
        use crate::ytdlp::feed::{FeedSource, feed_page};

        let request = if let Some(path) = std::env::var_os("YTD_TEST_COOKIES") {
            LoginRequest::File { path: path.into() }
        } else {
            let name = std::env::var("YTD_TEST_BROWSER")
                .expect("set YTD_TEST_COOKIES or YTD_TEST_BROWSER");
            let browser = Browser::ALL
                .into_iter()
                .find(|b| b.id() == name)
                .expect("unknown browser");
            LoginRequest::Browser(BrowserCookies {
                browser,
                profile: std::env::var("YTD_TEST_PROFILE").ok(),
                keyring: None,
            })
        };
        let dir = tempfile::tempdir().unwrap();
        let store = AccountStore::open(&dir.path().join("account"));
        let pending = store.prepare(request).unwrap();
        let mut paths = crate::ytdlp::tests::managed_ytdlp();
        paths.cookies = Some(pending.cookies());
        let checked = check(&paths).await.unwrap();
        println!("signed in as {:?}", checked.name);
        store.commit(pending, checked.name).unwrap();
        paths.cookies = store.cookies();

        for feed in [
            AccountFeed::Subscriptions,
            AccountFeed::Recommended,
            AccountFeed::WatchLater,
            AccountFeed::Liked,
            AccountFeed::Playlists,
            AccountFeed::History,
        ] {
            match feed_page(&paths, &FeedSource::Account { feed }, 0, 5).await {
                Ok(page) => println!(
                    "{feed:?}: {} items, more: {}, first: {:?}",
                    page.items.len(),
                    page.has_more,
                    page.items.first()
                ),
                Err(e) => println!("{feed:?}: ERROR {e}"),
            }
        }
        store.logout().unwrap();
    }
}
