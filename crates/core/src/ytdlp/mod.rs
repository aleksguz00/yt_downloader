//! Обёртка над yt-dlp. Только здесь формируются его аргументы (правило из AGENTS.md).

pub mod account;
pub mod errors;
pub mod feed;
pub mod format;
pub mod progress;

use std::ffi::OsString;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;
use ts_rs::TS;

use crate::account::{BrowserCookies, RUN_PREFIX, temp_name};
use crate::fsutil::write_private_atomic;
use crate::process;
use crate::{Error, Result};

use self::errors::{DownloadErrorKind, classify, mentions_expired_cookies};
use self::format::FormatOptions;
use self::progress::{Line, Tracker};

/// Пути к программам, которые нужны yt-dlp, и вход в аккаунт.
#[derive(Debug, Clone)]
pub struct ToolPaths {
    pub ytdlp: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    pub deno: Option<PathBuf>,
    /// Кэш yt-dlp (данные плеера YouTube) — ускоряет повторные запросы.
    pub cache_dir: Option<PathBuf>,
    /// Вход в аккаунт YouTube (этап 7); `None` — без входа.
    pub cookies: Option<Cookies>,
}

impl ToolPaths {
    pub fn signed_in(&self) -> bool {
        self.cookies.is_some()
    }
}

/// Откуда yt-dlp берёт cookies аккаунта.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cookies {
    /// `--cookies-from-browser`: читать при каждом запуске из браузера.
    Browser(BrowserCookies),
    /// `--cookies`: файл cookies.txt в каталоге аккаунта (его не меняем — см. [`command`]).
    File(PathBuf),
}

/// `браузер[+хранилище][:профиль]` для `--cookies-from-browser`.
fn browser_spec(b: &BrowserCookies) -> OsString {
    let mut spec = OsString::from(b.browser.ytdlp_name());
    if let Some(keyring) = b.keyring {
        spec.push("+");
        spec.push(keyring.id());
    }
    // Браузеру, которого yt-dlp не знает, профиль — это путь: имя профиля ищется в его папке.
    let profile = match (b.browser.profiles_root(), &b.profile) {
        (Some(root), Some(p)) if !is_path(p) => Some(root.join(p).into_os_string()),
        (Some(root), None) => Some(root.into_os_string()),
        (_, p) => p.as_ref().map(OsString::from),
    };
    if let Some(profile) = profile {
        spec.push(":");
        spec.push(profile);
    }
    spec
}

/// Как yt-dlp отличает путь к профилю от имени профиля.
fn is_path(profile: &str) -> bool {
    profile.contains(std::path::MAIN_SEPARATOR) || profile.contains('/')
}

/// Копия cookies.txt для одного запуска yt-dlp; удаляется вместе с командой.
#[derive(Debug)]
struct CookieCopy(PathBuf);

impl CookieCopy {
    fn new(master: &Path) -> Result<Self> {
        let dir = master
            .parent()
            .ok_or_else(|| Error::NotFound(format!("folder of {}", master.display())))?;
        let bytes = std::fs::read(master).map_err(|e| Error::io(master, e))?;
        let path = dir.join(temp_name(RUN_PREFIX));
        write_private_atomic(&path, &bytes)?;
        Ok(Self(path))
    }
}

impl Drop for CookieCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Команда yt-dlp. Держит копию cookies.txt, пока команда (и запущенный процесс) нужна.
pub(crate) struct YtCommand {
    cmd: tokio::process::Command,
    _cookies: Option<CookieCopy>,
}

impl Deref for YtCommand {
    type Target = tokio::process::Command;
    fn deref(&self) -> &Self::Target {
        &self.cmd
    }
}

impl DerefMut for YtCommand {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cmd
    }
}

/// Сведения о ссылке. С запасом: состав большого плейлиста (тысячи видео) yt-dlp получает
/// страницами по 100, это может занять пару минут.
const PROBE_TIMEOUT: Duration = Duration::from_secs(300);

/// Общие аргументы: не читать пользовательский конфиг yt-dlp (поведение должно быть
/// предсказуемым), без цветов, пути к ffmpeg и Deno, вход в аккаунт.
///
/// cookies.txt yt-dlp при выходе перезаписывает (не атомарно), поэтому каждый запуск
/// получает свою копию: параллельные загрузки не испортят друг другу файл.
fn command(paths: &ToolPaths) -> Result<YtCommand> {
    let mut cmd = process::command(&paths.ytdlp);
    // То же для самого Python (на случай вывода мимо механизмов yt-dlp).
    cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    cmd.args(["--ignore-config", "--no-playlist", "--color", "never"]);
    // Весь вывод — в UTF-8. Собранный yt-dlp на Windows иначе пишет в pipe в кодировке
    // системы (cp1251) и кириллица в сообщениях превращается в «�».
    cmd.args(["--encoding", "utf-8"]);
    if let Some(cache) = &paths.cache_dir {
        cmd.arg("--cache-dir").arg(cache);
    }
    if let Some(deno) = &paths.deno {
        let mut arg = OsString::from("deno:");
        arg.push(deno);
        cmd.arg("--js-runtimes").arg(arg);
    }
    if let Some(ffmpeg) = &paths.ffmpeg {
        cmd.arg("--ffmpeg-location").arg(ffmpeg);
    }
    let cookies = match &paths.cookies {
        None => None,
        Some(Cookies::Browser(b)) => {
            cmd.arg("--cookies-from-browser").arg(browser_spec(b));
            None
        }
        Some(Cookies::File(master)) => {
            let copy = CookieCopy::new(master)?;
            cmd.arg("--cookies").arg(&copy.0);
            Some(copy)
        }
    };
    Ok(YtCommand {
        cmd,
        _cookies: cookies,
    })
}

fn download_error(message: String) -> Error {
    Error::Download {
        kind: classify(&message),
        message,
    }
}

/// Ошибка по stderr неудачного запуска. Если YouTube по дороге отозвал cookies, причина —
/// устаревший вход, а не «видео недоступно».
fn stderr_error(stderr: &str) -> Error {
    let message = error_from_stderr(stderr);
    let expired = mentions_expired_cookies(stderr);
    Error::Download {
        kind: classify(&message).with_expired_cookies(expired),
        message: if expired {
            format!("{message} (YouTube account cookies are no longer valid)")
        } else {
            message
        },
    }
}

/// Последняя строка `ERROR: …` из stderr (или последняя непустая).
fn error_from_stderr(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("ERROR: "))
        .or(lines.last().copied())
        .unwrap_or("yt-dlp failed without a message")
        .to_owned()
}

// ---------- Предпросмотр (DL-8) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum VideoCodec {
    H264,
    Vp9,
    Av1,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AudioCodec {
    Aac,
    Opus,
    Other,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoFormat {
    pub height: u32,
    pub fps: Option<f64>,
    pub codec: VideoCodec,
    pub hdr: bool,
    /// Байты (точно или примерно); `None` — неизвестно (потоковые форматы).
    #[ts(type = "number | null")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioTrack {
    pub codec: AudioCodec,
    pub channels: Option<u32>,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
}

/// То, что показывается перед скачиванием.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoInfo {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
    pub thumbnail: Option<String>,
    /// Секунды.
    pub duration: Option<f64>,
    #[ts(type = "number | null")]
    pub view_count: Option<u64>,
    /// `YYYY-MM-DD`.
    pub upload_date: Option<String>,
    pub video_formats: Vec<VideoFormat>,
    pub audio_tracks: Vec<AudioTrack>,
}

/// Видео в составе плейлиста. Из `--flat-playlist`: без форматов и точной даты —
/// зато весь состав приходит за секунды, а не по ~4 с на видео.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistEntry {
    /// Номер в плейлисте, с 1.
    pub index: u32,
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
    /// Секунды.
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    /// Примерное время публикации (unix, секунды) — YouTube в списке пишет только
    /// «3 года назад». Годится для сортировки, но не для имени файла.
    #[ts(type = "number | null")]
    pub approx_timestamp: Option<i64>,
    /// Почему это видео не скачать (приватное, удалённое, трансляция…); `None` — можно.
    pub problem: Option<DownloadErrorKind>,
}

/// Плейлист (или лента канала) — PL-1, PL-2.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistInfo {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
    pub thumbnail: Option<String>,
    pub entries: Vec<PlaylistEntry>,
}

/// Что лежит по ссылке: одно видео или плейлист.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LinkInfo {
    Video(VideoInfo),
    Playlist(PlaylistInfo),
}

#[derive(Deserialize)]
struct RawThumbnail {
    /// У вкладок канала: `avatar_uncropped`, `banner_uncropped`; у остальных — номер.
    id: Option<String>,
    url: Option<String>,
    width: Option<u32>,
}

#[derive(Deserialize)]
struct RawEntry {
    #[serde(rename = "_type")]
    kind: Option<String>,
    ie_key: Option<String>,
    id: Option<String>,
    url: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    duration: Option<f64>,
    #[serde(default)]
    thumbnails: Vec<RawThumbnail>,
    timestamp: Option<i64>,
    availability: Option<String>,
    live_status: Option<String>,
    // Ниже — только для выдачи поиска и вкладок канала (feed.rs).
    view_count: Option<f64>,
    channel_url: Option<String>,
    /// `@handle` канала.
    uploader_id: Option<String>,
    channel_follower_count: Option<f64>,
}

#[derive(Deserialize)]
struct RawInfo {
    #[serde(rename = "_type")]
    kind: Option<String>,
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    thumbnail: Option<String>,
    duration: Option<f64>,
    view_count: Option<u64>,
    upload_date: Option<String>,
    webpage_url: Option<String>,
    live_status: Option<String>,
    #[serde(default)]
    formats: Vec<RawFormat>,
    #[serde(default)]
    thumbnails: Vec<RawThumbnail>,
    /// Только у плейлиста; `null` — элементы, которые yt-dlp не смог разобрать.
    #[serde(default)]
    entries: Vec<Option<RawEntry>>,
}

#[derive(Deserialize)]
struct RawFormat {
    vcodec: Option<String>,
    acodec: Option<String>,
    height: Option<u32>,
    fps: Option<f64>,
    filesize: Option<f64>,
    filesize_approx: Option<f64>,
    dynamic_range: Option<String>,
    audio_channels: Option<u32>,
    format_id: Option<String>,
}

fn video_codec(vcodec: &str) -> VideoCodec {
    match vcodec {
        c if c.starts_with("avc1") || c.starts_with("h264") => VideoCodec::H264,
        c if c.starts_with("vp09") || c.starts_with("vp9") => VideoCodec::Vp9,
        c if c.starts_with("av01") => VideoCodec::Av1,
        _ => VideoCodec::Other,
    }
}

fn audio_codec(acodec: &str) -> AudioCodec {
    match acodec {
        c if c.starts_with("mp4a") || c.starts_with("aac") => AudioCodec::Aac,
        c if c.starts_with("opus") => AudioCodec::Opus,
        _ => AudioCodec::Other,
    }
}

/// Превью для списка: самое маленькое не уже 240 px (в списке оно ~120–180 px),
/// иначе самое большое из имеющихся.
fn pick_thumbnail(thumbs: &[RawThumbnail]) -> Option<String> {
    let with_url = || thumbs.iter().filter(|t| t.url.is_some());
    with_url()
        .filter(|t| t.width.is_some_and(|w| w >= 240))
        .min_by_key(|t| t.width)
        .or_else(|| with_url().max_by_key(|t| t.width.unwrap_or(0)))
        .and_then(|t| t.url.as_deref())
        .map(absolute_url)
}

/// Аватарки каналов YouTube отдаёт без схемы: `//yt3.ggpht.com/…`.
fn absolute_url(url: &str) -> String {
    match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    }
}

/// Заглушки, которыми YouTube заменяет в плейлисте недоступные видео.
const UNAVAILABLE_TITLES: [&str; 3] = ["[Private video]", "[Deleted video]", "[Unavailable video]"];

/// `signed_in` — с входом видео «для участников канала» и подобные не помечаются
/// недоступными: может быть, у этого аккаунта доступ есть (ACC-5).
fn entry_problem(e: &RawEntry, signed_in: bool) -> Option<DownloadErrorKind> {
    use DownloadErrorKind::*;
    if e.title
        .as_deref()
        .is_some_and(|t| UNAVAILABLE_TITLES.contains(&t))
    {
        return Some(Unavailable);
    }
    if e.kind.as_deref() == Some("playlist")
        || e.ie_key
            .as_deref()
            .is_some_and(|k| k.ends_with("Tab") || k == "YoutubePlaylist")
    {
        return Some(Playlist);
    }
    match e.availability.as_deref() {
        Some("private") => return Some(Unavailable),
        Some("needs_auth" | "subscriber_only" | "premium_only") if !signed_in => {
            return Some(LoginRequired);
        }
        _ => {}
    }
    matches!(e.live_status.as_deref(), Some("is_live" | "is_upcoming")).then_some(Live)
}

fn parse_playlist(raw: RawInfo, url: &str, signed_in: bool) -> PlaylistInfo {
    let entries = raw
        .entries
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e.id.clone().unwrap_or_default();
            // Ссылка на видео: из элемента, иначе (YouTube) — по id.
            let url = e
                .url
                .clone()
                .filter(|u| u.starts_with("http"))
                .or_else(|| {
                    (e.ie_key.as_deref() == Some("Youtube") && !id.is_empty())
                        .then(|| format!("https://www.youtube.com/watch?v={id}"))
                })?;
            Some((e, id, url))
        })
        .enumerate()
        .map(|(i, (e, id, url))| PlaylistEntry {
            index: u32::try_from(i + 1).unwrap_or(u32::MAX),
            problem: entry_problem(&e, signed_in),
            title: e.title.unwrap_or_else(|| url.clone()),
            channel: e.channel.or(e.uploader),
            duration: e.duration,
            thumbnail: pick_thumbnail(&e.thumbnails),
            approx_timestamp: e.timestamp,
            id,
            url,
        })
        .collect();
    PlaylistInfo {
        id: raw.id.unwrap_or_default(),
        url: raw.webpage_url.unwrap_or_else(|| url.to_owned()),
        title: raw.title.unwrap_or_else(|| url.to_owned()),
        channel: raw.channel.or(raw.uploader),
        thumbnail: pick_thumbnail(&raw.thumbnails),
        entries,
    }
}

fn parse_link(json: &str, url: &str, signed_in: bool) -> Result<LinkInfo> {
    let raw: RawInfo = serde_json::from_str(json)?;
    if raw.kind.as_deref() == Some("playlist") {
        return Ok(LinkInfo::Playlist(parse_playlist(raw, url, signed_in)));
    }
    parse_video(raw, url).map(LinkInfo::Video)
}

fn parse_video(raw: RawInfo, url: &str) -> Result<VideoInfo> {
    if matches!(raw.live_status.as_deref(), Some("is_live" | "is_upcoming")) {
        return Err(Error::Download {
            kind: DownloadErrorKind::Live,
            message: format!("live status: {}", raw.live_status.unwrap_or_default()),
        });
    }
    let real = |c: &Option<String>| c.as_deref().is_some_and(|c| c != "none");
    let size = |f: &RawFormat| f.filesize.or(f.filesize_approx).map(|s| s as u64);

    let mut video_formats: Vec<VideoFormat> = raw
        .formats
        .iter()
        .filter(|f| real(&f.vcodec) && f.height.unwrap_or(0) > 0)
        .map(|f| VideoFormat {
            height: f.height.unwrap_or(0),
            fps: f.fps,
            codec: video_codec(f.vcodec.as_deref().unwrap_or_default()),
            hdr: f.dynamic_range.as_deref().is_some_and(|d| d != "SDR"),
            size: size(f),
        })
        .collect();
    video_formats.sort_by_key(|f| std::cmp::Reverse(f.height));

    let audio_tracks = raw
        .formats
        .iter()
        .filter(|f| {
            real(&f.acodec)
                && !real(&f.vcodec)
                // Варианты со сжатием динамического диапазона (DRC) yt-dlp сам не выбирает.
                && !f.format_id.as_deref().unwrap_or_default().ends_with("-drc")
        })
        .map(|f| AudioTrack {
            codec: audio_codec(f.acodec.as_deref().unwrap_or_default()),
            channels: f.audio_channels,
            size: size(f),
        })
        .collect();

    Ok(VideoInfo {
        id: raw.id.unwrap_or_default(),
        url: raw.webpage_url.unwrap_or_else(|| url.to_owned()),
        title: raw.title.unwrap_or_else(|| url.to_owned()),
        channel: raw.channel.or(raw.uploader),
        thumbnail: raw.thumbnail,
        duration: raw.duration,
        view_count: raw.view_count,
        upload_date: raw
            .upload_date
            .filter(|d| d.len() == 8)
            .map(|d| format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])),
        video_formats,
        audio_tracks,
    })
}

/// Сведения по ссылке: видео (название, превью, форматы) или состав плейлиста.
pub async fn probe_link(paths: &ToolPaths, url: &str) -> Result<LinkInfo> {
    let mut cmd = command(paths)?;
    // --flat-playlist: у плейлиста — только список видео, без запроса по каждому (медленно).
    // approximate_date: примерная дата у видео плейлиста («3 года назад») — для сортировки.
    cmd.args(["-J", "--flat-playlist"])
        .args(["--extractor-args", "youtubetab:approximate_date"])
        .args(["--", url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(PROBE_TIMEOUT, cmd.output())
        .await
        .map_err(|_| download_error("timed out while fetching video info".into()))?
        .map_err(|e| Error::ToolFailed(format!("cannot start yt-dlp: {e}")))?;
    if !output.status.success() {
        return Err(stderr_error(&String::from_utf8_lossy(&output.stderr)));
    }
    parse_link(
        &String::from_utf8_lossy(&output.stdout),
        url,
        paths.signed_in(),
    )
}

/// Сведения об одном видео; плейлист — ошибка [`DownloadErrorKind::Playlist`].
pub async fn probe(paths: &ToolPaths, url: &str) -> Result<VideoInfo> {
    probe_link(paths, url).await?.into_video()
}

impl LinkInfo {
    /// Видео; плейлист — ошибка [`DownloadErrorKind::Playlist`].
    pub fn into_video(self) -> Result<VideoInfo> {
        match self {
            Self::Video(info) => Ok(info),
            Self::Playlist(_) => Err(Error::Download {
                kind: DownloadErrorKind::Playlist,
                message: "this link is a playlist".into(),
            }),
        }
    }
}

// ---------- Скачивание ----------

pub struct DownloadSpec<'a> {
    pub url: &'a str,
    pub options: FormatOptions,
    pub dir: &'a Path,
    /// Имя файла без расширения (уже безопасное и свободное).
    pub base_name: &'a str,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Progress {
        downloaded: u64,
        total: Option<u64>,
        speed: Option<f64>,
        eta: Option<u64>,
    },
    Postprocess(String),
}

#[derive(Debug)]
pub enum Failure {
    Canceled,
    Error {
        kind: DownloadErrorKind,
        message: String,
    },
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        match e {
            Error::Download { kind, message } => Self::Error { kind, message },
            other => Self::Error {
                kind: DownloadErrorKind::Unknown,
                message: other.to_string(),
            },
        }
    }
}

/// `%` в имени файла yt-dlp понял бы как начало шаблона — экранируем.
fn escape_template(s: &str) -> String {
    s.replace('%', "%%")
}

/// Скачивает видео. Возвращает путь к итоговому файлу.
/// `cancel` = true — процесс (вместе с дочерним ffmpeg) завершается.
pub async fn download(
    paths: &ToolPaths,
    spec: DownloadSpec<'_>,
    mut cancel: watch::Receiver<bool>,
    on_spawn: impl FnOnce(u32),
    mut on_event: impl FnMut(Event),
) -> std::result::Result<PathBuf, Failure> {
    let mut cmd = command(paths)?;
    cmd.args(spec.options.args())
        .args(progress::PROGRESS_ARGS)
        .arg("--no-mtime") // дата файла = дата скачивания, а не публикации
        .arg(if spec.overwrite {
            "--force-overwrites"
        } else {
            "--no-overwrites"
        })
        .arg("-P")
        .arg(spec.dir)
        .arg("-o")
        .arg(format!("{}.%(ext)s", escape_template(spec.base_name)))
        .arg("--")
        .arg(spec.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| Failure::Error {
        kind: DownloadErrorKind::ToolsMissing,
        message: format!("cannot start yt-dlp: {e}"),
    })?;
    if let Some(pid) = child.id() {
        on_spawn(pid);
    }
    // Отмену могли нажать ещё до запуска: копия приёмника (склейка плейлиста передаёт
    // её каждой части) о прошлых изменениях через changed() не узнает.
    if *cancel.borrow() {
        if let Some(pid) = child.id() {
            process::kill_tree(pid);
        }
        let _ = child.wait().await;
        return Err(Failure::Canceled);
    }
    let mut out = BufReader::new(child.stdout.take().expect("piped")).split(b'\n');
    let mut err = BufReader::new(child.stderr.take().expect("piped")).split(b'\n');
    let (mut out_open, mut err_open, mut cancel_open) = (true, true, true);

    let mut tracker = Tracker::default();
    let mut final_path: Option<PathBuf> = None;
    let mut last_error: Option<String> = None;
    let mut stderr_tail: Vec<String> = Vec::new();
    let mut cookies_expired = false;

    let mut handle = |raw: Vec<u8>, from_stderr: bool| {
        let line = String::from_utf8_lossy(&raw).into_owned();
        cookies_expired |= from_stderr && mentions_expired_cookies(&line);
        match progress::parse_line(&line) {
            Line::Start { part_sizes } => tracker.on_start(part_sizes),
            Line::Download(tick) => {
                tracker.on_tick(&tick);
                on_event(Event::Progress {
                    downloaded: tracker.downloaded(),
                    total: tracker.total(),
                    speed: tracker.speed,
                    eta: tracker.eta(),
                });
            }
            Line::Postprocess { name } => on_event(Event::Postprocess(name)),
            Line::File(path) => final_path = Some(PathBuf::from(path)),
            Line::Error(msg) => last_error = Some(msg),
            Line::Other => {
                if from_stderr && !line.trim().is_empty() {
                    tracing::debug!(target: "yt-dlp", "{}", line.trim());
                    stderr_tail.push(line);
                    if stderr_tail.len() > 20 {
                        stderr_tail.remove(0);
                    }
                }
            }
        }
    };

    while out_open || err_open {
        tokio::select! {
            seg = out.next_segment(), if out_open => match seg {
                Ok(Some(raw)) => handle(raw, false),
                _ => out_open = false,
            },
            seg = err.next_segment(), if err_open => match seg {
                Ok(Some(raw)) => handle(raw, true),
                _ => err_open = false,
            },
            changed = cancel.changed(), if cancel_open => {
                if changed.is_err() {
                    cancel_open = false;
                } else if *cancel.borrow() {
                    if let Some(pid) = child.id() {
                        process::kill_tree(pid);
                    }
                    let _ = child.wait().await;
                    return Err(Failure::Canceled);
                }
            }
        }
    }

    let status = child.wait().await.map_err(|e| Failure::Error {
        kind: DownloadErrorKind::Unknown,
        message: e.to_string(),
    })?;
    if status.success() {
        // Путь заранее известен (имя и расширение выбирает приложение); путь из вывода
        // yt-dlp точнее, но берём его, только если такой файл действительно есть.
        let expected = spec
            .dir
            .join(format!("{}.{}", spec.base_name, spec.options.final_ext()));
        return Ok(final_path.filter(|p| p.is_file()).unwrap_or(expected));
    }
    let message = last_error
        .or_else(|| stderr_tail.last().map(|l| l.trim().to_owned()))
        .unwrap_or_else(|| format!("yt-dlp exited with {status}"));
    Err(Failure::Error {
        kind: classify(&message).with_expired_cookies(cookies_expired),
        message,
    })
}

/// Удаляет недокачанные и промежуточные файлы загрузки `base` (после отмены или ошибки):
/// `base.*.part`, `base.*.ytdl`, `base.f137.mp4`, `base.temp.mp4`…
pub fn cleanup_partials(dir: &Path, base: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{base}.");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        // `base.f137.mp4`, `base.f251-drc.webm`: id формата YouTube начинается с цифры.
        let is_format_part = rest
            .strip_prefix('f')
            .and_then(|r| r.split('.').next())
            .is_some_and(|id| {
                id.starts_with(|c: char| c.is_ascii_digit())
                    && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        let partial = rest.ends_with(".part")
            || rest.ends_with(".ytdl")
            || rest.contains(".part-Frag")
            || rest.starts_with("temp.")
            || is_format_part;
        if partial {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn parse_info(json: &str, url: &str) -> Result<VideoInfo> {
        parse_link(json, url, false)?.into_video()
    }

    #[test]
    fn parses_info_and_filters_formats() {
        let json = r#"{
            "_type": "video", "id": "abc", "title": "T", "channel": "C",
            "duration": 10.5, "view_count": 5, "upload_date": "20141110",
            "webpage_url": "https://www.youtube.com/watch?v=abc", "live_status": "not_live",
            "formats": [
                {"format_id": "sb0", "vcodec": "none", "acodec": "none", "height": 180},
                {"format_id": "140", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 2, "filesize": 100},
                {"format_id": "140-drc", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 2, "filesize": 100},
                {"format_id": "773", "vcodec": null, "acodec": null},
                {"format_id": "299", "vcodec": "avc1.64002A", "acodec": "none", "height": 1080, "fps": 60, "filesize": 1000, "dynamic_range": "SDR"},
                {"format_id": "401", "vcodec": "av01.0.13M.08", "acodec": "none", "height": 2160, "fps": 60, "filesize_approx": 5000, "dynamic_range": "HDR10"}
            ]
        }"#;
        let info = parse_info(json, "u").unwrap();
        assert_eq!(info.upload_date.as_deref(), Some("2014-11-10"));
        assert_eq!(info.video_formats.len(), 2);
        assert_eq!(info.video_formats[0].height, 2160);
        assert!(info.video_formats[0].hdr);
        assert_eq!(info.video_formats[1].codec, VideoCodec::H264);
        assert_eq!(
            info.audio_tracks.len(),
            1,
            "drc and unknown formats skipped"
        );
    }

    #[test]
    fn playlist_and_live_are_errors() {
        let e = parse_info(r#"{"_type": "playlist", "entries": []}"#, "u").unwrap_err();
        assert!(matches!(
            e,
            Error::Download {
                kind: DownloadErrorKind::Playlist,
                ..
            }
        ));
        let e = parse_info(r#"{"_type": "video", "live_status": "is_live"}"#, "u").unwrap_err();
        assert!(matches!(
            e,
            Error::Download {
                kind: DownloadErrorKind::Live,
                ..
            }
        ));
    }

    #[test]
    fn parses_flat_playlist() {
        // Сокращённый реальный вывод `yt-dlp -J --flat-playlist` (+ approximate_date).
        let json = r#"{
            "_type": "playlist", "id": "PL1", "title": "Course", "channel": "Ch",
            "webpage_url": "https://www.youtube.com/playlist?list=PL1",
            "thumbnails": [{"url": "https://i/pl.jpg", "width": 336}],
            "entries": [
                {"_type": "url", "ie_key": "Youtube", "id": "aaaaaaaaaaa",
                 "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa", "title": "One",
                 "duration": 3359, "timestamp": 1386633600, "channel": "Ch",
                 "thumbnails": [
                    {"url": "https://i/s.jpg", "width": 168},
                    {"url": "https://i/m.jpg", "width": 246},
                    {"url": "https://i/l.jpg", "width": 336}
                 ]},
                null,
                {"_type": "url", "ie_key": "Youtube", "id": "bbbbbbbbbbb",
                 "url": "https://www.youtube.com/watch?v=bbbbbbbbbbb", "title": "[Private video]",
                 "duration": null, "thumbnails": []},
                {"_type": "url", "ie_key": "Youtube", "id": "ccccccccccc", "title": "Soon",
                 "live_status": "is_upcoming"},
                {"_type": "url", "ie_key": "YoutubeTab", "id": "PL2",
                 "url": "https://www.youtube.com/playlist?list=PL2", "title": "Nested"}
            ]
        }"#;
        let LinkInfo::Playlist(pl) = parse_link(json, "u", false).unwrap() else {
            panic!("expected a playlist");
        };
        assert_eq!(
            (pl.title.as_str(), pl.channel.as_deref()),
            ("Course", Some("Ch"))
        );
        assert_eq!(pl.thumbnail.as_deref(), Some("https://i/pl.jpg"));
        let e = &pl.entries;
        assert_eq!(e.len(), 4, "null entry skipped");
        assert_eq!((e[0].index, e[0].duration), (1, Some(3359.0)));
        assert_eq!(e[0].thumbnail.as_deref(), Some("https://i/m.jpg"));
        assert_eq!(e[0].approx_timestamp, Some(1386633600));
        assert_eq!(e[0].problem, None);
        assert_eq!(e[1].problem, Some(DownloadErrorKind::Unavailable));
        // Ссылки нет — собирается по id.
        assert_eq!(e[2].url, "https://www.youtube.com/watch?v=ccccccccccc");
        assert_eq!(e[2].problem, Some(DownloadErrorKind::Live));
        assert_eq!(e[3].problem, Some(DownloadErrorKind::Playlist));
    }

    fn args(cmd: &YtCommand) -> Vec<String> {
        cmd.as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    /// yt-dlp и Deno, установленные приложением, — для тестов с настоящим YouTube.
    pub(crate) fn managed_ytdlp() -> ToolPaths {
        let bin = dirs::data_local_dir()
            .expect("data dir")
            .join("io.github.ytdownloader.desktop")
            .join("bin");
        let manager = crate::deps::DependencyManager::new(bin).unwrap();
        let tool = |t| manager.resolve(t, crate::deps::ToolSource::Managed);
        ToolPaths {
            ytdlp: tool(crate::deps::Tool::YtDlp).expect("install components in the app first"),
            ffmpeg: None,
            deno: tool(crate::deps::Tool::Deno),
            cache_dir: None,
            cookies: None,
        }
    }

    pub(crate) fn paths(cookies: Option<Cookies>) -> ToolPaths {
        ToolPaths {
            ytdlp: "yt-dlp".into(),
            ffmpeg: None,
            deno: None,
            cache_dir: None,
            cookies,
        }
    }

    #[test]
    fn browser_cookies_args() {
        use crate::account::{Browser, Keyring};
        let cookies = |profile: Option<&str>, keyring| {
            Cookies::Browser(BrowserCookies {
                browser: Browser::Chrome,
                profile: profile.map(Into::into),
                keyring,
            })
        };
        let cmd = command(&paths(Some(cookies(None, None)))).unwrap();
        let a = args(&cmd);
        let i = a
            .iter()
            .position(|x| x == "--cookies-from-browser")
            .unwrap();
        assert_eq!(a[i + 1], "chrome");
        let spec = |c| {
            let Cookies::Browser(b) = c else {
                unreachable!()
            };
            browser_spec(&b)
        };
        assert_eq!(
            spec(cookies(Some("Profile 1"), Some(Keyring::GnomeKeyring))),
            "chrome+gnomekeyring:Profile 1"
        );

        // Zen — это Firefox с другой папкой профилей: yt-dlp получает путь к ней.
        let zen = |profile: Option<&str>| {
            browser_spec(&BrowserCookies {
                browser: Browser::Zen,
                profile: profile.map(Into::into),
                keyring: None,
            })
        };
        let root = Browser::Zen.profiles_root().unwrap();
        let firefox = |p: &Path| {
            let mut s = OsString::from("firefox:");
            s.push(p);
            s
        };
        assert_eq!(zen(None), firefox(&root));
        assert_eq!(zen(Some("abc.Default")), firefox(&root.join("abc.Default")));
        let own = std::env::temp_dir().join("zen-profile");
        assert_eq!(zen(own.to_str()), firefox(&own));
        assert!(
            !args(&command(&paths(None)).unwrap())
                .iter()
                .any(|a| a.starts_with("--cookies"))
        );
    }

    #[test]
    fn file_cookies_get_a_private_copy_per_run() {
        let dir = tempfile::tempdir().unwrap();
        let master = dir.path().join("cookies.txt");
        std::fs::write(&master, "data").unwrap();
        let p = paths(Some(Cookies::File(master.clone())));
        let (one, two) = (command(&p).unwrap(), command(&p).unwrap());
        let copy_of = |cmd: &YtCommand| {
            let a = args(cmd);
            let i = a.iter().position(|x| x == "--cookies").unwrap();
            PathBuf::from(&a[i + 1])
        };
        let (c1, c2) = (copy_of(&one), copy_of(&two));
        assert_ne!(c1, master);
        assert_ne!(c1, c2, "parallel runs must not share a file");
        assert_eq!(std::fs::read_to_string(&c1).unwrap(), "data");
        drop(one);
        assert!(!c1.exists());
        assert!(c2.exists());
        drop(two);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // Файла нет (вышли из аккаунта в другом окне) — ошибка, а не запуск без входа.
        std::fs::remove_file(&master).unwrap();
        assert!(command(&p).is_err());
    }

    #[test]
    fn members_only_entries_are_open_after_sign_in() {
        let json = r#"{"_type": "playlist", "id": "PL", "entries": [
            {"_type": "url", "ie_key": "Youtube", "id": "m", "title": "Members",
             "availability": "subscriber_only"}
        ]}"#;
        let problem = |signed_in| {
            let LinkInfo::Playlist(pl) = parse_link(json, "u", signed_in).unwrap() else {
                panic!("expected a playlist");
            };
            pl.entries[0].problem
        };
        assert_eq!(problem(false), Some(DownloadErrorKind::LoginRequired));
        assert_eq!(problem(true), None);
    }

    #[test]
    fn expired_cookies_change_the_reason() {
        let stderr = "WARNING: [youtube] The provided YouTube account cookies are no longer valid.\n\
                      ERROR: [youtube] x: Sign in to confirm your age.\n";
        let Error::Download { kind, message } = stderr_error(stderr) else {
            panic!("download error expected");
        };
        assert_eq!(kind, DownloadErrorKind::CookiesExpired);
        assert!(message.starts_with("[youtube] x: Sign in to confirm your age."));
    }

    #[test]
    fn error_line_extraction() {
        let stderr = "WARNING: x\nERROR: [youtube] a: Video unavailable\n";
        assert_eq!(error_from_stderr(stderr), "[youtube] a: Video unavailable");
        assert_eq!(error_from_stderr("boom\n"), "boom");
    }

    #[test]
    fn template_escaping() {
        assert_eq!(escape_template("100% real"), "100%% real");
    }

    #[test]
    fn cleanup_removes_only_partials_of_this_download() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for f in [
            "Video.f137.mp4.part",
            "Video.f140.m4a",
            "Video.f251-drc.webm",
            "Video.mp4.ytdl",
            "Video.temp.mp4",
            "Video.mp4",
            "Video (1).f137.mp4.part",
            "Other.f137.mp4.part",
            "Video.final.mp4",
        ] {
            std::fs::write(d.join(f), b"").unwrap();
        }
        cleanup_partials(d, "Video");
        let mut left: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "Other.f137.mp4.part",
                "Video (1).f137.mp4.part",
                "Video.final.mp4",
                "Video.mp4"
            ]
        );
    }
}
