//! Вход в аккаунт YouTube (этап 7, ACC-1, ACC-4). Решение — ADR 0005.
//!
//! Пароля приложение не знает: yt-dlp получает cookies — данные входа, которые хранит браузер.
//! Два способа:
//! - **из браузера** (`--cookies-from-browser`): приложение хранит только название браузера
//!   (и профиль), cookies yt-dlp читает при каждом запуске — вход живёт, пока он есть в браузере;
//! - **файл cookies.txt** (`--cookies`): приложение хранит копию — только cookies YouTube
//!   и Google — в каталоге аккаунта, закрытом для других пользователей системы.
//!
//! Выход удаляет сведения о входе и копию cookies.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::fsutil::{create_private_dir, remove_any, unix_now, write_private_atomic};
use crate::ytdlp::Cookies;
use crate::{Error, Result};

/// Браузеры, из которых yt-dlp умеет читать cookies (кроме Safari — только macOS).
/// Zen yt-dlp не знает, но это Firefox: ему передаётся `firefox:<папка профилей Zen>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Browser {
    Firefox,
    Zen,
    Chrome,
    Chromium,
    Edge,
    Brave,
    Opera,
    Vivaldi,
    Whale,
}

impl Browser {
    pub const ALL: [Self; 9] = [
        Self::Firefox,
        Self::Zen,
        Self::Chrome,
        Self::Chromium,
        Self::Edge,
        Self::Brave,
        Self::Opera,
        Self::Vivaldi,
        Self::Whale,
    ];

    /// Имя браузера в приложении (лог, переменная `YTD_TEST_BROWSER`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Firefox => "firefox",
            Self::Zen => "zen",
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Opera => "opera",
            Self::Vivaldi => "vivaldi",
            Self::Whale => "whale",
        }
    }

    /// Имя для `--cookies-from-browser`.
    pub(crate) fn ytdlp_name(self) -> &'static str {
        match self {
            Self::Zen => "firefox",
            other => other.id(),
        }
    }

    pub fn is_chromium(self) -> bool {
        !matches!(self, Self::Firefox | Self::Zen)
    }

    /// Папка профилей для браузеров, которых yt-dlp не знает: её он получает вместо профиля
    /// и сам находит в ней `cookies.sqlite` (в ней самой, `*/` или `Profiles/*/`).
    /// Если браузер не найден — первая из возможных папок: yt-dlp скажет, что cookies там нет.
    pub(crate) fn profiles_root(self) -> Option<PathBuf> {
        if self != Self::Zen {
            return None;
        }
        let dirs = self.data_dirs();
        dirs.iter().find(|d| d.is_dir()).or(dirs.first()).cloned()
    }

    /// Где браузер хранит профили — те же места, где их ищет yt-dlp (`yt_dlp/cookies.py`).
    fn data_dirs(self) -> Vec<PathBuf> {
        let home = dirs::home_dir();
        let config = dirs::config_dir();
        let local = dirs::data_local_dir();
        let join = |base: &Option<PathBuf>, rel: &str| base.as_ref().map(|b| b.join(rel));
        let dirs: Vec<Option<PathBuf>> = if cfg!(windows) {
            // dirs: config_dir — %APPDATA% (Roaming), data_local_dir — %LOCALAPPDATA%.
            match self {
                Self::Firefox => vec![
                    join(&config, r"Mozilla\Firefox\Profiles"),
                    join(
                        &local,
                        r"Packages\Mozilla.Firefox_n80bbvh6b1yt2\LocalCache\Roaming\Mozilla\Firefox\Profiles",
                    ),
                ],
                Self::Zen => vec![join(&config, "zen")],
                Self::Chrome => vec![join(&local, r"Google\Chrome\User Data")],
                Self::Chromium => vec![join(&local, r"Chromium\User Data")],
                Self::Edge => vec![join(&local, r"Microsoft\Edge\User Data")],
                Self::Brave => vec![join(&local, r"BraveSoftware\Brave-Browser\User Data")],
                Self::Opera => vec![join(&config, r"Opera Software\Opera Stable")],
                Self::Vivaldi => vec![join(&local, r"Vivaldi\User Data")],
                Self::Whale => vec![join(&local, r"Naver\Naver Whale\User Data")],
            }
        } else {
            match self {
                Self::Firefox => vec![
                    join(&config, "mozilla/firefox"),
                    join(&home, ".mozilla/firefox"),
                    join(&home, ".var/app/org.mozilla.firefox/config/mozilla/firefox"),
                    join(&home, ".var/app/org.mozilla.firefox/.mozilla/firefox"),
                    join(&home, "snap/firefox/common/.mozilla/firefox"),
                ],
                // Новые версии Zen — ~/.config/zen, старые — ~/.zen; Flatpak — app.zen_browser.zen.
                Self::Zen => vec![
                    join(&config, "zen"),
                    join(&home, ".zen"),
                    join(&home, ".var/app/app.zen_browser.zen/config/zen"),
                    join(&home, ".var/app/app.zen_browser.zen/.zen"),
                ],
                Self::Chrome => vec![join(&config, "google-chrome")],
                Self::Chromium => vec![join(&config, "chromium")],
                Self::Edge => vec![join(&config, "microsoft-edge")],
                Self::Brave => vec![join(&config, "BraveSoftware/Brave-Browser")],
                Self::Opera => vec![join(&config, "opera")],
                Self::Vivaldi => vec![join(&config, "vivaldi")],
                Self::Whale => vec![join(&config, "naver-whale")],
            }
        };
        dirs.into_iter().flatten().collect()
    }
}

/// Где Chromium на Linux хранит ключ шифрования cookies. По умолчанию yt-dlp угадывает
/// по рабочему столу — в тайловых оконных менеджерах (Hyprland, Sway) может не угадать.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Keyring {
    GnomeKeyring,
    Kwallet5,
    Kwallet6,
    BasicText,
}

impl Keyring {
    pub fn id(self) -> &'static str {
        match self {
            Self::GnomeKeyring => "gnomekeyring",
            Self::Kwallet5 => "kwallet5",
            Self::Kwallet6 => "kwallet6",
            Self::BasicText => "basictext",
        }
    }
}

/// Cookies из браузера.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserCookies {
    pub browser: Browser,
    /// Имя или путь профиля; `None` — тот, которым пользовались последним.
    pub profile: Option<String>,
    /// Только Chromium на Linux; `None` — определить автоматически.
    pub keyring: Option<Keyring>,
}

/// Откуда yt-dlp берёт cookies (то, что сохранено после входа).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum CookieSource {
    Browser(BrowserCookies),
    /// Копия cookies.txt в каталоге аккаунта.
    File,
}

/// Вход, который выбрал пользователь.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LoginRequest {
    Browser(BrowserCookies),
    /// Файл cookies.txt (формат Netscape), выбранный пользователем.
    File {
        path: PathBuf,
    },
}

/// Выполненный вход.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Account {
    pub source: CookieSource,
    /// Имя аккаунта (владелец «Смотреть позже»); `None` — узнать не удалось.
    pub name: Option<String>,
    /// Когда вход последний раз проверяли (unix, секунды).
    #[ts(type = "number")]
    pub checked_at: u64,
}

/// Браузер и найден ли он на этом компьютере (подсказка в форме входа).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserInfo {
    pub browser: Browser,
    pub found: bool,
}

/// Все поддерживаемые браузеры: найден ли каталог профилей.
pub fn browsers() -> Vec<BrowserInfo> {
    Browser::ALL
        .into_iter()
        .map(|browser| BrowserInfo {
            browser,
            found: browser.data_dirs().iter().any(|d| d.is_dir()),
        })
        .collect()
}

// ---------- cookies.txt ----------

/// Больше этого cookies.txt не бывает даже со всеми сайтами браузера.
const MAX_COOKIE_FILE: u64 = 16 * 1024 * 1024;
const HEADER: &str = "# Netscape HTTP Cookie File\n";
/// Так в формате Netscape помечены HttpOnly-cookies — это строка cookie, а не комментарий.
const HTTPONLY_PREFIX: &str = "#HttpOnly_";
/// Домены, которые нужны yt-dlp для YouTube. Cookies остальных сайтов не сохраняем.
const KEEP_DOMAINS: [&str; 2] = ["youtube.com", "google.com"];
/// Без этих cookies yt-dlp не считает вход выполненным (`is_authenticated` в yt-dlp).
const LOGIN_COOKIE: &str = "LOGIN_INFO";
const SAPISID_COOKIES: [&str; 3] = ["SAPISID", "__Secure-1PAPISID", "__Secure-3PAPISID"];

fn domain_matches(domain: &str, base: &str) -> bool {
    let d = domain.trim_start_matches('.').to_ascii_lowercase();
    d == base || d.ends_with(&format!(".{base}"))
}

/// Оставляет из cookies.txt (формат Netscape) только cookies YouTube и Google и проверяет,
/// что в них есть вход в YouTube. Ошибка — [`Error::CookieFile`].
pub fn youtube_cookies(raw: &str) -> Result<String> {
    let raw = raw.trim_start_matches('\u{feff}');
    if raw.trim_start().starts_with(['[', '{']) {
        return Err(Error::CookieFile(
            "JSON is not supported, export cookies in Netscape format (cookies.txt)".into(),
        ));
    }
    let mut out = String::from(HEADER);
    let (mut kept, mut has_login, mut has_sapisid) = (0, false, false);
    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        let cookie = line.strip_prefix(HTTPONLY_PREFIX).unwrap_or(line);
        if cookie.starts_with('#') || cookie.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = cookie.split('\t').collect();
        let [domain, _, _, _, _, name, _] = fields.as_slice() else {
            continue;
        };
        if !KEEP_DOMAINS.iter().any(|base| domain_matches(domain, base)) {
            continue;
        }
        if domain_matches(domain, "youtube.com") {
            has_login |= *name == LOGIN_COOKIE;
            has_sapisid |= SAPISID_COOKIES.contains(name);
        }
        out.push_str(line);
        out.push('\n');
        kept += 1;
    }
    if kept == 0 {
        return Err(Error::CookieFile(
            "no youtube.com cookies in Netscape format found".into(),
        ));
    }
    if !(has_login && has_sapisid) {
        return Err(Error::CookieFile(format!(
            "no YouTube login in the file ({LOGIN_COOKIE} and SAPISID cookies of youtube.com are missing)"
        )));
    }
    Ok(out)
}

fn read_cookie_file(path: &Path) -> Result<String> {
    let size = fs::metadata(path).map_err(|e| Error::io(path, e))?.len();
    if size > MAX_COOKIE_FILE {
        return Err(Error::CookieFile(format!(
            "file is too large ({size} bytes)"
        )));
    }
    let bytes = fs::read(path).map_err(|e| Error::io(path, e))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| Error::CookieFile("not a text file (expected cookies.txt)".into()))?;
    youtube_cookies(&text)
}

/// Профиль уходит в `--cookies-from-browser браузер:профиль`; `::` там отделяет контейнер.
fn normalize(mut b: BrowserCookies) -> Result<BrowserCookies> {
    b.profile = b
        .profile
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty());
    if let Some(p) = &b.profile
        && (p.contains("::") || p.chars().any(char::is_control) || p.len() > 1024)
    {
        return Err(Error::InvalidSettings(format!(
            "invalid browser profile: {p:?}"
        )));
    }
    // Хранилище ключей есть только у Chromium на Linux.
    if !b.browser.is_chromium() || cfg!(windows) {
        b.keyring = None;
    }
    Ok(b)
}

// ---------- Хранилище ----------

const ACCOUNT_FILE: &str = "account.json";
const COOKIES_FILE: &str = "cookies.txt";
/// Новый cookies.txt, пока вход не проверен.
const PENDING_PREFIX: &str = "pending-";
/// Копии cookies.txt для отдельных запусков yt-dlp (см. `ytdlp::command`).
pub(crate) const RUN_PREFIX: &str = "run-";

/// Уникальное имя временного файла в каталоге аккаунта.
pub(crate) fn temp_name(prefix: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{prefix}{}-{}.txt",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Вход, который ещё проверяется: если проверка не прошла, новый cookies.txt удаляется.
#[derive(Debug)]
pub struct PendingLogin {
    source: CookieSource,
    cookies: Cookies,
    file: Option<PathBuf>,
}

impl PendingLogin {
    /// Cookies для проверочного запуска yt-dlp.
    pub fn cookies(&self) -> Cookies {
        self.cookies.clone()
    }
}

impl Drop for PendingLogin {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            let _ = fs::remove_file(file);
        }
    }
}

/// Вход в аккаунт: `account.json` и (для входа файлом) `cookies.txt` в своём каталоге.
#[derive(Debug)]
pub struct AccountStore {
    dir: PathBuf,
    current: RwLock<Option<Account>>,
}

impl AccountStore {
    /// Не падает: нечитаемый вход — значит, не вошли (с записью в лог).
    pub fn open(dir: &Path) -> Self {
        let store = Self {
            dir: dir.to_path_buf(),
            current: RwLock::new(None),
        };
        store.remove_temp_files();
        let account = store.load();
        *store.current.write().unwrap_or_else(|e| e.into_inner()) = account;
        store
    }

    fn load(&self) -> Option<Account> {
        let path = self.dir.join(ACCOUNT_FILE);
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                tracing::warn!(error = %e, "cannot read account file");
                return None;
            }
        };
        let account: Account = serde_json::from_str(&raw)
            .inspect_err(|e| tracing::warn!(error = %e, "account file is corrupted"))
            .ok()?;
        if account.source == CookieSource::File && !self.cookies_file().is_file() {
            tracing::warn!("cookies file of the account is missing, signed out");
            return None;
        }
        tracing::info!(source = source_name(&account.source), "signed in");
        Some(account)
    }

    /// Копии cookies от прошлых запусков, если приложение было закрыто аварийно.
    fn remove_temp_files(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(RUN_PREFIX) || name.starts_with(PENDING_PREFIX) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn cookies_file(&self) -> PathBuf {
        self.dir.join(COOKIES_FILE)
    }

    pub fn get(&self) -> Option<Account> {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Cookies для запусков yt-dlp; `None` — не вошли.
    pub fn cookies(&self) -> Option<Cookies> {
        let account = self.get()?;
        Some(match account.source {
            CookieSource::Browser(b) => Cookies::Browser(b),
            CookieSource::File => Cookies::File(self.cookies_file()),
        })
    }

    /// Готовит вход к проверке. Для файла — оставляет только cookies YouTube и Google
    /// и кладёт их в каталог аккаунта; в постоянный `cookies.txt` они попадут после проверки.
    pub fn prepare(&self, request: LoginRequest) -> Result<PendingLogin> {
        match request {
            LoginRequest::Browser(b) => {
                let b = normalize(b)?;
                Ok(PendingLogin {
                    cookies: Cookies::Browser(b.clone()),
                    source: CookieSource::Browser(b),
                    file: None,
                })
            }
            LoginRequest::File { path } => {
                let text = read_cookie_file(&path)?;
                create_private_dir(&self.dir)?;
                let file = self.dir.join(temp_name(PENDING_PREFIX));
                write_private_atomic(&file, text.as_bytes())?;
                Ok(PendingLogin {
                    source: CookieSource::File,
                    cookies: Cookies::File(file.clone()),
                    file: Some(file),
                })
            }
        }
    }

    /// Проверка прошла: сохраняет вход (заменяя прежний).
    pub fn commit(&self, mut pending: PendingLogin, name: Option<String>) -> Result<Account> {
        let mut current = self.current.write().unwrap_or_else(|e| e.into_inner());
        create_private_dir(&self.dir)?;
        let account = Account {
            source: pending.source.clone(),
            name,
            checked_at: unix_now(),
        };
        match pending.file.take() {
            Some(file) => fs::rename(&file, self.cookies_file()).map_err(|e| {
                let _ = fs::remove_file(&file);
                Error::io(self.cookies_file(), e)
            })?,
            // Вошли через браузер — копия прежнего входа файлом больше не нужна.
            None => remove_any(&self.cookies_file())?,
        }
        self.write(&account)?;
        tracing::info!(source = source_name(&account.source), "signed in");
        *current = Some(account.clone());
        Ok(account)
    }

    /// Вход проверен заново: обновляет имя и время проверки.
    pub fn touch(&self, name: Option<String>) -> Result<Account> {
        let mut current = self.current.write().unwrap_or_else(|e| e.into_inner());
        let Some(mut account) = current.clone() else {
            return Err(Error::NotFound("not signed in".into()));
        };
        account.name = name.or(account.name);
        account.checked_at = unix_now();
        self.write(&account)?;
        *current = Some(account.clone());
        Ok(account)
    }

    fn write(&self, account: &Account) -> Result<()> {
        write_private_atomic(
            &self.dir.join(ACCOUNT_FILE),
            &serde_json::to_vec_pretty(account)?,
        )
    }

    /// Выход (ACC-4): удаляет сведения о входе и копию cookies. Копии у загрузок, которые ещё
    /// идут, удалят сами загрузки: yt-dlp при выходе пишет в свою копию, и без неё загрузка
    /// закончилась бы ошибкой. Опустевший каталог убирается.
    pub fn logout(&self) -> Result<()> {
        let mut current = self.current.write().unwrap_or_else(|e| e.into_inner());
        for name in [ACCOUNT_FILE, COOKIES_FILE] {
            remove_any(&self.dir.join(name))?;
        }
        let _ = fs::remove_dir(&self.dir);
        *current = None;
        tracing::info!("signed out");
        Ok(())
    }
}

/// Для лога: откуда вход, без подробностей.
fn source_name(source: &CookieSource) -> &'static str {
    match source {
        CookieSource::Browser(b) => b.browser.id(),
        CookieSource::File => "cookies.txt",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNED_IN: &str = "# Netscape HTTP Cookie File\n\
        # comment\n\
        .youtube.com\tTRUE\t/\tTRUE\t1900000000\tLOGIN_INFO\tAFmmF2s\n\
        #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1900000000\t__Secure-3PAPISID\tabc/def\n\
        .google.com\tTRUE\t/\tTRUE\t1900000000\tSID\tg-sid\r\n\
        accounts.google.com\tFALSE\t/\tTRUE\t1900000000\tLSID\tls\n\
        .example.com\tTRUE\t/\tFALSE\t1900000000\tsession\tother-site\n\
        .notyoutube.com\tTRUE\t/\tFALSE\t1900000000\tLOGIN_INFO\tfake\n\
        broken line\n";

    #[test]
    fn keeps_only_youtube_and_google_cookies() {
        let out = youtube_cookies(SIGNED_IN).unwrap();
        assert!(out.starts_with(HEADER));
        assert!(
            out.contains("#HttpOnly_.youtube.com\t"),
            "HttpOnly lines are cookies"
        );
        assert!(out.contains("\tSID\tg-sid\n"), "CRLF trimmed");
        assert!(out.contains("accounts.google.com"));
        assert!(!out.contains("other-site"));
        assert!(!out.contains("notyoutube"));
        assert!(!out.contains("broken"));
        assert!(!out.contains("# comment"));
        assert_eq!(out.lines().count(), 5);
    }

    #[test]
    fn rejects_files_without_youtube_login() {
        let guest = ".youtube.com\tTRUE\t/\tTRUE\t1900000000\tPREF\tf6=4\n";
        assert!(matches!(youtube_cookies(guest), Err(Error::CookieFile(_))));
        let other = ".example.com\tTRUE\t/\tFALSE\t0\ta\tb\n";
        assert!(matches!(youtube_cookies(other), Err(Error::CookieFile(_))));
        let json = r#"[{"domain": ".youtube.com", "name": "SID"}]"#;
        let Err(Error::CookieFile(msg)) = youtube_cookies(json) else {
            panic!("JSON must be rejected");
        };
        assert!(msg.contains("JSON"));
        // BOM в начале файла не мешает.
        assert!(youtube_cookies(&format!("\u{feff}{SIGNED_IN}")).is_ok());
    }

    #[test]
    fn browser_profile_is_validated() {
        let b = |profile: &str| BrowserCookies {
            browser: Browser::Firefox,
            profile: Some(profile.into()),
            keyring: Some(Keyring::GnomeKeyring),
        };
        let ok = normalize(b("  default-release  ")).unwrap();
        assert_eq!(ok.profile.as_deref(), Some("default-release"));
        assert_eq!(ok.keyring, None, "no keyring for Firefox");
        assert_eq!(normalize(b("   ")).unwrap().profile, None);
        assert!(normalize(b("a::container")).is_err());
        assert!(normalize(b("a\nb")).is_err());
    }

    #[test]
    fn file_login_lifecycle() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("account");
        let src = tmp.path().join("cookies.txt");
        fs::write(&src, SIGNED_IN).unwrap();

        let store = AccountStore::open(&dir);
        assert_eq!(store.get(), None);
        assert!(store.cookies().is_none());

        // Проверка не прошла — временная копия удаляется.
        let pending = store
            .prepare(LoginRequest::File { path: src.clone() })
            .unwrap();
        let Cookies::File(pending_path) = pending.cookies() else {
            panic!("file cookies expected");
        };
        assert!(pending_path.is_file());
        drop(pending);
        assert!(!pending_path.exists());
        assert_eq!(store.get(), None);

        let pending = store.prepare(LoginRequest::File { path: src }).unwrap();
        let account = store.commit(pending, Some("Me".into())).unwrap();
        assert_eq!(account.source, CookieSource::File);
        let Some(Cookies::File(saved)) = store.cookies() else {
            panic!("file cookies expected");
        };
        assert_eq!(saved, dir.join(COOKIES_FILE));
        assert!(!fs::read_to_string(&saved).unwrap().contains("other-site"));
        let left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left.len(), 2, "only account.json and cookies.txt: {left:?}");

        // Вход сохраняется между запусками; брошенные копии убираются.
        fs::write(dir.join(temp_name(RUN_PREFIX)), "x").unwrap();
        let reopened = AccountStore::open(&dir);
        assert_eq!(reopened.get(), Some(account));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(reopened.touch(None).unwrap().name.as_deref(), Some("Me"));

        reopened.logout().unwrap();
        assert!(!dir.exists());
        assert_eq!(reopened.get(), None);
        assert_eq!(AccountStore::open(&dir).get(), None);
    }

    #[test]
    fn logout_keeps_copies_of_running_downloads() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("account");
        let src = tmp.path().join("cookies.txt");
        fs::write(&src, SIGNED_IN).unwrap();
        let store = AccountStore::open(&dir);
        let pending = store.prepare(LoginRequest::File { path: src }).unwrap();
        store.commit(pending, None).unwrap();
        let running = dir.join(temp_name(RUN_PREFIX));
        fs::write(&running, "copy").unwrap();

        store.logout().unwrap();
        assert!(running.exists(), "yt-dlp writes to its copy on exit");
        assert!(!dir.join(COOKIES_FILE).exists());
        assert!(!dir.join(ACCOUNT_FILE).exists());
        assert_eq!(store.cookies(), None);
    }

    #[test]
    fn browser_login_replaces_file_login() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("account");
        let src = tmp.path().join("cookies.txt");
        fs::write(&src, SIGNED_IN).unwrap();
        let store = AccountStore::open(&dir);
        let pending = store.prepare(LoginRequest::File { path: src }).unwrap();
        store.commit(pending, None).unwrap();

        let browser = BrowserCookies {
            browser: Browser::Chrome,
            profile: None,
            keyring: None,
        };
        let pending = store
            .prepare(LoginRequest::Browser(browser.clone()))
            .unwrap();
        store.commit(pending, None).unwrap();
        assert!(!dir.join(COOKIES_FILE).exists());
        assert_eq!(store.cookies(), Some(Cookies::Browser(browser)));
    }

    #[test]
    fn missing_cookie_file_means_signed_out() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("account");
        fs::create_dir_all(&dir).unwrap();
        let account = Account {
            source: CookieSource::File,
            name: None,
            checked_at: 0,
        };
        fs::write(
            dir.join(ACCOUNT_FILE),
            serde_json::to_vec(&account).unwrap(),
        )
        .unwrap();
        assert_eq!(AccountStore::open(&dir).get(), None);
    }

    #[test]
    fn browsers_are_listed() {
        let list = browsers();
        assert_eq!(list.len(), Browser::ALL.len());
        assert_eq!(list[0].browser, Browser::Firefox);
    }
}
