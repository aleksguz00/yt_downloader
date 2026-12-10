//! Выдача поиска, вкладки канала (этап 6, SRCH-1…SRCH-5) и разделы аккаунта (этап 7, ACC-2) —
//! постранично.
//!
//! Всё это для yt-dlp — «плейлист»: `-J --flat-playlist` отдаёт элементы без запроса
//! по каждому, а `-I начало:конец` ограничивает, сколько их достать. Следующая страница —
//! новый запуск с другим диапазоном: yt-dlp заново листает выдачу с начала (в «плоском»
//! режиме это один запрос к YouTube на каждые ~20 элементов).

use std::time::Duration;

use reqwest::Url;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::errors::DownloadErrorKind;
use super::{
    RawEntry, RawThumbnail, ToolPaths, YtCommand, absolute_url, command, download_error,
    entry_problem, pick_thumbnail, stderr_error,
};
use crate::{Error, Result};

/// Одна страница выдачи — секунды; дальние страницы — дольше (yt-dlp листает с начала).
const FEED_TIMEOUT: Duration = Duration::from_secs(120);
/// Больше за раз не просим: дальние страницы и так медленные.
const MAX_PAGE: u32 = 100;

/// Что искать (SRCH-3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SearchKind {
    #[default]
    Video,
    Playlist,
    Channel,
}

/// Порядок выдачи. Сортировку «по дате загрузки» YouTube больше не выполняет (параметр
/// принимается, но выдача та же, что по релевантности), поэтому вместо неё — фильтр
/// [`UploadPeriod`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SearchOrder {
    #[default]
    Relevance,
    /// По числу просмотров.
    Popularity,
}

/// Когда загружено (только для видео).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UploadPeriod {
    #[default]
    Any,
    Hour,
    Today,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchQuery {
    pub text: String,
    pub kind: SearchKind,
    pub order: SearchOrder,
    pub period: UploadPeriod,
}

/// Вкладка канала (SRCH-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ChannelTab {
    Videos,
    Playlists,
}

impl ChannelTab {
    fn path(self) -> &'static str {
        match self {
            Self::Videos => "videos",
            Self::Playlists => "playlists",
        }
    }
}

/// Раздел аккаунта (ACC-2). Нужен вход — без него yt-dlp ответит «нужен вход».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AccountFeed {
    Subscriptions,
    Recommended,
    WatchLater,
    Liked,
    /// Свои и сохранённые плейлисты.
    Playlists,
    History,
}

impl AccountFeed {
    /// Ключевые слова yt-dlp (`:ytsubs`…) или адреса страниц YouTube.
    pub fn url(self) -> &'static str {
        match self {
            Self::Subscriptions => ":ytsubs",
            Self::Recommended => ":ytrec",
            Self::WatchLater => "https://www.youtube.com/playlist?list=WL",
            Self::Liked => "https://www.youtube.com/playlist?list=LL",
            Self::Playlists => "https://www.youtube.com/feed/playlists",
            Self::History => ":ythistory",
        }
    }
}

/// Откуда брать страницы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FeedSource {
    Search {
        query: SearchQuery,
    },
    /// `url` — ссылка на канал в любом виде (`/channel/UC…`, `/@имя`, `/@имя/featured`).
    Channel {
        url: String,
        tab: ChannelTab,
    },
    /// Раздел аккаунта.
    Account {
        feed: AccountFeed,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedVideo {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
    /// Открыть канал автора внутри приложения.
    pub channel_url: Option<String>,
    /// Секунды.
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    #[ts(type = "number | null")]
    pub view_count: Option<u64>,
    /// Примерное время публикации (unix, секунды): YouTube пишет только «3 года назад».
    #[ts(type = "number | null")]
    pub approx_timestamp: Option<i64>,
    /// Почему не скачать (трансляция, только для спонсоров…); `None` — можно.
    pub problem: Option<DownloadErrorKind>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedPlaylist {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
    pub channel_url: Option<String>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedChannel {
    pub id: String,
    pub url: String,
    pub title: String,
    /// `@имя`.
    pub handle: Option<String>,
    pub thumbnail: Option<String>,
    #[ts(type = "number | null")]
    pub subscribers: Option<u64>,
}

/// Элемент выдачи — карточка.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FeedItem {
    Video(FeedVideo),
    Playlist(FeedPlaylist),
    Channel(FeedChannel),
}

/// Шапка страницы канала.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelHeader {
    pub id: String,
    pub url: String,
    /// Все видео канала — открыть списком для выбора (как плейлист).
    pub videos_url: String,
    pub title: String,
    pub handle: Option<String>,
    pub avatar: Option<String>,
    #[ts(type = "number | null")]
    pub subscribers: Option<u64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedPage {
    pub items: Vec<FeedItem>,
    /// Есть ли что-то дальше этой страницы.
    pub has_more: bool,
    /// Только у вкладок канала.
    pub channel: Option<ChannelHeader>,
}

#[derive(Deserialize)]
struct RawFeed {
    #[serde(default)]
    entries: Vec<Option<RawEntry>>,
    // Шапка вкладки канала.
    id: Option<String>,
    channel: Option<String>,
    channel_url: Option<String>,
    uploader_id: Option<String>,
    channel_follower_count: Option<f64>,
    #[serde(default)]
    thumbnails: Vec<RawThumbnail>,
}

// ---------- Адреса ----------

/// Параметр `sp` страницы поиска YouTube: protobuf в base64.
/// `{1: порядок, 2: {1: когда загружено, 2: тип}}` — сверено с адресами, которые
/// формирует сам сайт при выборе фильтров (`EgIQAQ==` — видео, `EgIQAw==` — плейлисты…).
fn search_params(q: &SearchQuery) -> String {
    let mut filters = Vec::new();
    if q.kind == SearchKind::Video {
        let period = match q.period {
            UploadPeriod::Any => None,
            UploadPeriod::Hour => Some(1),
            UploadPeriod::Today => Some(2),
            UploadPeriod::Week => Some(3),
            UploadPeriod::Month => Some(4),
            UploadPeriod::Year => Some(5),
        };
        if let Some(p) = period {
            filters.extend([0x08, p]);
        }
    }
    let kind = match q.kind {
        SearchKind::Video => 1,
        SearchKind::Channel => 2,
        SearchKind::Playlist => 3,
    };
    filters.extend([0x10, kind]);

    let mut proto = Vec::new();
    if q.order == SearchOrder::Popularity {
        proto.extend([0x08, 0x03]);
    }
    proto.push(0x12);
    proto.push(u8::try_from(filters.len()).expect("a few bytes"));
    proto.extend(filters);
    base64(&proto)
}

/// Base64 со знаками `=` в конце — для пары байт `sp` не тянем отдельную библиотеку.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn invalid_url(url: &str) -> Error {
    Error::Download {
        kind: DownloadErrorKind::InvalidUrl,
        message: format!("not a YouTube channel link: {url}"),
    }
}

/// Адрес страницы поиска YouTube с фильтрами.
pub fn search_url(q: &SearchQuery) -> String {
    Url::parse_with_params(
        "https://www.youtube.com/results",
        [("search_query", q.text.trim()), ("sp", &search_params(q))],
    )
    .expect("static base URL")
    .into()
}

/// Ссылка на канал в любом виде → адрес его вкладки.
pub fn channel_tab_url(url: &str, tab: ChannelTab) -> Result<String> {
    let parsed = Url::parse(url.trim()).map_err(|_| invalid_url(url))?;
    let host = parsed.host_str().unwrap_or_default();
    if !matches!(host, "youtube.com" | "www.youtube.com" | "m.youtube.com") {
        return Err(invalid_url(url));
    }
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|s| s.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let base = match segments.as_slice() {
        [handle, ..] if handle.starts_with('@') => &segments[..1],
        ["channel" | "c" | "user", _, ..] => &segments[..2],
        _ => return Err(invalid_url(url)),
    };
    Ok(format!(
        "https://www.youtube.com/{}/{}",
        base.join("/"),
        tab.path()
    ))
}

impl FeedSource {
    fn url(&self) -> Result<String> {
        match self {
            Self::Search { query } => Ok(search_url(query)),
            Self::Channel { url, tab } => channel_tab_url(url, *tab),
            Self::Account { feed } => Ok(feed.url().to_owned()),
        }
    }
}

// ---------- Разбор ----------

fn count(n: Option<f64>) -> Option<u64> {
    n.filter(|n| n.is_finite() && *n >= 0.0).map(|n| n as u64)
}

fn parse_item(e: RawEntry, signed_in: bool) -> Option<FeedItem> {
    let id = e.id.clone().filter(|id| !id.is_empty())?;
    let url = e.url.clone().filter(|u| u.starts_with("http"));
    let channel_url = e.channel_url.clone();
    match e.ie_key.as_deref() {
        Some("Youtube") => Some(FeedItem::Video(FeedVideo {
            problem: entry_problem(&e, signed_in),
            url: url.unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}")),
            title: e.title.unwrap_or_else(|| id.clone()),
            channel: e.channel.or(e.uploader),
            channel_url,
            duration: e.duration,
            thumbnail: pick_thumbnail(&e.thumbnails),
            view_count: count(e.view_count),
            approx_timestamp: e.timestamp,
            id,
        })),
        Some("YoutubeTab") => {
            let url = url?;
            if url.contains("/playlist?") {
                Some(FeedItem::Playlist(FeedPlaylist {
                    title: e.title.unwrap_or_else(|| id.clone()),
                    channel: e.channel.or(e.uploader),
                    channel_url,
                    thumbnail: pick_thumbnail(&e.thumbnails),
                    id,
                    url,
                }))
            } else if url.contains("/channel/") || url.contains("/@") {
                Some(FeedItem::Channel(FeedChannel {
                    title: e.title.or(e.channel).unwrap_or_else(|| id.clone()),
                    handle: e.uploader_id.filter(|h| h.starts_with('@')),
                    thumbnail: pick_thumbnail(&e.thumbnails),
                    subscribers: count(e.channel_follower_count),
                    id,
                    url,
                }))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_header(raw: &RawFeed) -> Option<ChannelHeader> {
    let url = raw.channel_url.clone()?;
    let avatar = raw
        .thumbnails
        .iter()
        .find(|t| t.id.as_deref() == Some("avatar_uncropped"))
        .and_then(|t| t.url.as_deref())
        .map(absolute_url);
    Some(ChannelHeader {
        id: raw.id.clone().unwrap_or_default(),
        videos_url: channel_tab_url(&url, ChannelTab::Videos).unwrap_or_else(|_| url.clone()),
        title: raw.channel.clone().unwrap_or_else(|| url.clone()),
        handle: raw.uploader_id.clone().filter(|h| h.starts_with('@')),
        avatar,
        subscribers: count(raw.channel_follower_count),
        url,
    })
}

/// `want` — сколько элементов нужно; yt-dlp просили на один больше, чтобы узнать, есть ли ещё.
fn parse_feed(json: &str, source: &FeedSource, want: usize, signed_in: bool) -> Result<FeedPage> {
    let mut raw: RawFeed = serde_json::from_str(json)?;
    let has_more = raw.entries.len() > want;
    let channel = match source {
        FeedSource::Channel { .. } => parse_header(&raw),
        FeedSource::Search { .. } | FeedSource::Account { .. } => None,
    };
    let entries = std::mem::take(&mut raw.entries);
    let items = entries
        .into_iter()
        .take(want)
        .flatten()
        .filter_map(|e| parse_item(e, signed_in))
        .map(|item| match (item, &channel) {
            // На вкладке «Плейлисты» вместо автора приходит слово «Playlist»: автор — сам канал.
            (FeedItem::Playlist(mut p), Some(header)) => {
                p.channel = Some(header.title.clone());
                p.channel_url = Some(header.url.clone());
                FeedItem::Playlist(p)
            }
            (item, _) => item,
        })
        .collect();
    Ok(FeedPage {
        items,
        has_more,
        channel,
    })
}

/// Аргументы запуска yt-dlp для страницы выдачи: `offset` — сколько элементов уже показано.
fn feed_command(paths: &ToolPaths, url: &str, offset: u32, count: u32) -> Result<YtCommand> {
    let mut cmd = command(paths)?;
    let first = offset.saturating_add(1);
    // Один лишний — чтобы узнать, есть ли следующая страница.
    let last = offset.saturating_add(count).saturating_add(1);
    cmd.args(["-J", "--flat-playlist"])
        .args(["--extractor-args", "youtubetab:approximate_date"])
        .arg("-I")
        .arg(format!("{first}:{last}"))
        .args(["--", url]);
    Ok(cmd)
}

/// Страница выдачи поиска или вкладки канала.
pub async fn feed_page(
    paths: &ToolPaths,
    source: &FeedSource,
    offset: u32,
    count: u32,
) -> Result<FeedPage> {
    let count = count.clamp(1, MAX_PAGE);
    let url = source.url()?;
    let mut cmd = feed_command(paths, &url, offset, count)?;
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let output = tokio::time::timeout(FEED_TIMEOUT, cmd.output())
        .await
        .map_err(|_| download_error("timed out while loading results".into()))?
        .map_err(|e| Error::ToolFailed(format!("cannot start yt-dlp: {e}")))?;
    if !output.status.success() {
        return Err(stderr_error(&String::from_utf8_lossy(&output.stderr)));
    }
    parse_feed(
        &String::from_utf8_lossy(&output.stdout),
        source,
        count as usize,
        paths.signed_in(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(kind: SearchKind, order: SearchOrder, period: UploadPeriod) -> SearchQuery {
        SearchQuery {
            text: "q".into(),
            kind,
            order,
            period,
        }
    }

    #[test]
    fn search_params_match_youtube() {
        use SearchKind::*;
        use SearchOrder::*;
        use UploadPeriod::*;
        // Значения — из адресов, которые формирует youtube.com при выборе фильтров.
        assert_eq!(search_params(&query(Video, Relevance, Any)), "EgIQAQ==");
        assert_eq!(search_params(&query(Channel, Relevance, Any)), "EgIQAg==");
        assert_eq!(search_params(&query(Playlist, Relevance, Any)), "EgIQAw==");
        assert_eq!(search_params(&query(Video, Popularity, Any)), "CAMSAhAB");
        assert_eq!(search_params(&query(Video, Relevance, Today)), "EgQIAhAB");
        assert_eq!(search_params(&query(Video, Relevance, Week)), "EgQIAxAB");
        // Период — только у видео.
        assert_eq!(search_params(&query(Playlist, Relevance, Year)), "EgIQAw==");
    }

    #[test]
    fn base64_padding() {
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
    }

    #[test]
    fn search_url_is_encoded() {
        let url = search_url(&SearchQuery {
            text: "  рок & roll  ".into(),
            kind: SearchKind::Video,
            order: SearchOrder::Relevance,
            period: UploadPeriod::Any,
        });
        assert_eq!(
            url,
            "https://www.youtube.com/results?search_query=%D1%80%D0%BE%D0%BA+%26+roll&sp=EgIQAQ%3D%3D"
        );
    }

    #[test]
    fn channel_tab_urls() {
        let tab = |u| channel_tab_url(u, ChannelTab::Playlists);
        assert_eq!(
            tab("https://www.youtube.com/channel/UCabc").unwrap(),
            "https://www.youtube.com/channel/UCabc/playlists"
        );
        assert_eq!(
            tab("https://youtube.com/@name/featured?x=1").unwrap(),
            "https://www.youtube.com/@name/playlists"
        );
        assert_eq!(
            channel_tab_url("https://m.youtube.com/c/Old/", ChannelTab::Videos).unwrap(),
            "https://www.youtube.com/c/Old/videos"
        );
        for bad in [
            "https://www.youtube.com/watch?v=abc",
            "https://example.com/@name",
            "not a url",
        ] {
            assert!(tab(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parses_search_results() {
        // Сокращённый реальный вывод (видео, плейлист, канал — разные запросы, здесь вместе).
        let json = r#"{
            "_type": "playlist", "id": "q", "title": "q", "extractor": "youtube:search_url",
            "entries": [
                {"_type": "url", "ie_key": "Youtube", "id": "JDfo2Lc7iLU",
                 "url": "https://www.youtube.com/watch?v=JDfo2Lc7iLU", "title": "Kernel",
                 "duration": 364, "channel": "Denshi",
                 "channel_url": "https://www.youtube.com/channel/UCN",
                 "thumbnails": [{"url": "https://i.ytimg.com/a.jpg", "width": 360, "height": 202},
                                {"url": "https://i.ytimg.com/b.jpg", "width": 720, "height": 404}],
                 "timestamp": 1639094400, "view_count": 272887, "live_status": null},
                {"_type": "url", "ie_key": "Youtube", "id": "live1", "title": "Stream",
                 "live_status": "is_live"},
                null,
                {"_type": "url", "ie_key": "YoutubeTab", "id": "PLx", "title": "Course",
                 "url": "https://www.youtube.com/playlist?list=PLx", "channel": "Author",
                 "thumbnails": [{"url": "https://i.ytimg.com/p.jpg", "width": 360}]},
                {"_type": "url", "ie_key": "YoutubeTab", "id": "UCk", "title": "Kernel Recipes",
                 "url": "https://www.youtube.com/channel/UCk", "uploader_id": "@KernelRecipes",
                 "channel_follower_count": 8620,
                 "thumbnails": [{"url": "//yt3.ggpht.com/s88", "width": 88},
                                {"url": "//yt3.ggpht.com/s176", "width": 176}]},
                {"_type": "url", "ie_key": "Youtube", "id": "extra", "title": "Next page"}
            ]
        }"#;
        let source = FeedSource::Search {
            query: query(SearchKind::Video, SearchOrder::Relevance, UploadPeriod::Any),
        };
        let page = parse_feed(json, &source, 5, false).unwrap();
        assert!(page.has_more, "6 entries for 5 requested");
        assert!(page.channel.is_none());
        let [
            FeedItem::Video(v),
            FeedItem::Video(live),
            FeedItem::Playlist(p),
            FeedItem::Channel(c),
        ] = page.items.as_slice()
        else {
            panic!("unexpected items: {:?}", page.items);
        };
        assert_eq!(v.thumbnail.as_deref(), Some("https://i.ytimg.com/a.jpg"));
        assert_eq!(
            (v.view_count, v.approx_timestamp),
            (Some(272887), Some(1639094400))
        );
        assert_eq!(
            v.channel_url.as_deref(),
            Some("https://www.youtube.com/channel/UCN")
        );
        assert_eq!(live.problem, Some(DownloadErrorKind::Live));
        assert_eq!(live.url, "https://www.youtube.com/watch?v=live1");
        assert_eq!(p.channel.as_deref(), Some("Author"));
        assert_eq!(c.handle.as_deref(), Some("@KernelRecipes"));
        assert_eq!(c.subscribers, Some(8620));
        assert_eq!(c.thumbnail.as_deref(), Some("https://yt3.ggpht.com/s176"));

        let last = parse_feed(json, &source, 10, false).unwrap();
        assert!(!last.has_more);
    }

    #[test]
    fn parses_channel_tab() {
        let json = r#"{
            "_type": "playlist", "id": "UCk", "title": "Kernel Recipes - Playlists",
            "channel": "Kernel Recipes", "channel_url": "https://www.youtube.com/channel/UCk",
            "uploader_id": "@KernelRecipes", "channel_follower_count": 8620,
            "thumbnails": [
                {"id": "banner_uncropped", "url": "https://yt3.googleusercontent.com/banner"},
                {"id": "avatar_uncropped", "url": "https://yt3.googleusercontent.com/avatar"}
            ],
            "entries": [
                {"_type": "url", "ie_key": "YoutubeTab", "id": "PL1", "title": "2026",
                 "url": "https://www.youtube.com/playlist?list=PL1", "channel": "Playlist"}
            ]
        }"#;
        let source = FeedSource::Channel {
            url: "https://www.youtube.com/channel/UCk".into(),
            tab: ChannelTab::Playlists,
        };
        let page = parse_feed(json, &source, 20, false).unwrap();
        let header = page.channel.unwrap();
        assert_eq!(header.title, "Kernel Recipes");
        assert_eq!(
            header.videos_url,
            "https://www.youtube.com/channel/UCk/videos"
        );
        assert_eq!(
            header.avatar.as_deref(),
            Some("https://yt3.googleusercontent.com/avatar")
        );
        let [FeedItem::Playlist(p)] = page.items.as_slice() else {
            panic!("expected one playlist");
        };
        assert_eq!(p.channel.as_deref(), Some("Kernel Recipes"));
    }

    use crate::ytdlp::tests::managed_ytdlp;

    /// Настоящий поиск: видео, вторая страница, плейлисты, каналы, вкладки канала.
    /// Запуск: `cargo test -p ytd-core real_search -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs yt-dlp installed by the app and network"]
    async fn real_search_and_channel() {
        let paths = managed_ytdlp();
        let search = |kind, order, period| FeedSource::Search {
            query: SearchQuery {
                text: "linux kernel".into(),
                kind,
                order,
                period,
            },
        };
        let videos = search(SearchKind::Video, SearchOrder::Relevance, UploadPeriod::Any);
        let first = feed_page(&paths, &videos, 0, 10).await.unwrap();
        assert_eq!(first.items.len(), 10);
        assert!(first.has_more);
        let Some(FeedItem::Video(v)) = first.items.first() else {
            panic!("expected a video first: {:?}", first.items.first());
        };
        println!("video: {} · {:?} · {:?}", v.title, v.channel, v.view_count);
        assert!(v.thumbnail.is_some() && v.duration.is_some() && v.channel_url.is_some());

        let second = feed_page(&paths, &videos, 10, 10).await.unwrap();
        assert!(!second.items.is_empty());

        let popular = feed_page(
            &paths,
            &search(
                SearchKind::Video,
                SearchOrder::Popularity,
                UploadPeriod::Any,
            ),
            0,
            5,
        )
        .await
        .unwrap();
        let views: Vec<_> = popular
            .items
            .iter()
            .filter_map(|i| match i {
                FeedItem::Video(v) => v.view_count,
                _ => None,
            })
            .collect();
        println!("popular views: {views:?}");

        for kind in [SearchKind::Playlist, SearchKind::Channel] {
            let page = feed_page(
                &paths,
                &search(kind, SearchOrder::Relevance, UploadPeriod::Any),
                0,
                3,
            )
            .await
            .unwrap();
            println!("{kind:?}: {:?}", page.items.first());
            assert!(page.items.iter().all(|i| match kind {
                SearchKind::Playlist => matches!(i, FeedItem::Playlist(_)),
                _ => matches!(i, FeedItem::Channel(_)),
            }));
        }

        let channel = |tab| FeedSource::Channel {
            url: v.channel_url.clone().unwrap(),
            tab,
        };
        let tab = feed_page(&paths, &channel(ChannelTab::Videos), 0, 5)
            .await
            .unwrap();
        let header = tab.channel.expect("channel header");
        println!("channel: {header:?}");
        assert!(!tab.items.is_empty());
        let tab = feed_page(&paths, &channel(ChannelTab::Playlists), 0, 5)
            .await
            .unwrap();
        println!("playlists: {}", tab.items.len());
    }

    #[test]
    fn account_feeds_have_no_channel_header() {
        let json = r#"{"_type": "playlist", "id": "WL", "title": "Watch later",
            "channel": "Me", "channel_url": "https://www.youtube.com/channel/UCme",
            "entries": [
                {"_type": "url", "ie_key": "Youtube", "id": "m", "title": "Members",
                 "url": "https://www.youtube.com/watch?v=m", "availability": "subscriber_only"}
            ]}"#;
        let source = FeedSource::Account {
            feed: AccountFeed::WatchLater,
        };
        assert_eq!(
            source.url().unwrap(),
            "https://www.youtube.com/playlist?list=WL"
        );
        let page = parse_feed(json, &source, 20, true).unwrap();
        assert!(page.channel.is_none());
        let [FeedItem::Video(v)] = page.items.as_slice() else {
            panic!("expected one video");
        };
        assert_eq!(v.problem, None, "signed in: members-only may be available");
    }

    #[test]
    fn page_range_asks_one_extra() {
        let paths = crate::ytdlp::tests::paths(None);
        let cmd = feed_command(&paths, "https://u", 20, 20).unwrap();
        let args: Vec<String> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let i = args.iter().position(|a| a == "-I").unwrap();
        assert_eq!(args[i + 1], "21:41");
        assert_eq!(&args[args.len() - 2..], ["--", "https://u"]);
    }
}
