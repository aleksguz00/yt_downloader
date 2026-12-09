//! Понятные причины ошибок yt-dlp (по тексту сообщения).

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadErrorKind {
    /// Ссылка не на видео или сайт не поддерживается.
    InvalidUrl,
    /// Видео удалено, скрыто, приватное, только для спонсоров.
    Unavailable,
    /// Ограничение по возрасту — нужен вход в аккаунт (этап 7).
    AgeRestricted,
    /// YouTube просит подтвердить, что вы не бот, — нужен вход в аккаунт.
    LoginRequired,
    /// Это плейлист, а нужно одно видео (его открывают на странице «Ссылки»).
    Playlist,
    /// Плейлист закрыт или не существует: гостю YouTube отвечает на оба случая одинаково.
    /// Закрытые откроются после входа в аккаунт (этап 7).
    PlaylistUnavailable,
    /// Прямая трансляция или премьера, которая ещё не началась.
    Live,
    /// Нет нужного формата/качества.
    FormatUnavailable,
    /// Похоже, YouTube что-то поменял — поможет обновление yt-dlp.
    ExtractorBroken,
    Network,
    /// Нет места, нет прав на запись в папку.
    Disk,
    /// Не найден ffmpeg.
    FfmpegMissing,
    /// Компоненты не установлены.
    ToolsMissing,
    /// ffmpeg не смог склеить плейлист в один файл.
    MergeFailed,
    Unknown,
}

impl DownloadErrorKind {
    /// Стоит ли предлагать «Обновить yt-dlp и повторить» (UPD-5).
    pub fn suggests_update(self) -> bool {
        matches!(
            self,
            Self::ExtractorBroken | Self::FormatUnavailable | Self::Unknown
        )
    }

    /// Видео плейлиста с такой ошибкой пропускается, остальные качаются дальше (PL-7):
    /// дело в самом видео, а не в сети, диске или программах.
    pub fn skippable_in_playlist(self) -> bool {
        matches!(
            self,
            Self::Unavailable
                | Self::AgeRestricted
                | Self::LoginRequired
                | Self::Live
                | Self::Playlist
        )
    }
}

pub fn classify(message: &str) -> DownloadErrorKind {
    use DownloadErrorKind::*;
    let m = message.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| m.contains(n));

    if has(&["is not a valid url", "unsupported url"]) {
        InvalidUrl
    } else if has(&[
        "confirm your age",
        "age-restricted",
        "inappropriate for some users",
    ]) {
        AgeRestricted
    } else if has(&[
        "not a bot",
        "sign in to confirm",
        "use --cookies",
        "login required",
    ]) {
        LoginRequired
    } else if has(&[
        "the playlist does not exist",
        "this playlist is private",
        "playlist is private",
    ]) {
        PlaylistUnavailable
    } else if has(&[
        "video unavailable",
        "video is unavailable",
        "private video",
        "video is private",
        "has been removed",
        "members-only",
        "join this channel",
        "account associated with this video has been terminated",
        "not available in your country",
    ]) {
        Unavailable
    } else if has(&[
        "live event will begin",
        "premieres in",
        "is live",
        "this live event",
    ]) {
        Live
    } else if has(&[
        "ffmpeg not found",
        "ffprobe and ffmpeg not found",
        "ffmpeg is not installed",
    ]) {
        FfmpegMissing
    } else if has(&[
        "no space left",
        "permission denied",
        "read-only file system",
        "access is denied",
    ]) {
        Disk
    } else if has(&["requested format is not available"]) {
        FormatUnavailable
    } else if has(&[
        "unable to download webpage",
        "failed to resolve",
        "getaddrinfo",
        "name resolution",
        "timed out",
        "connection reset",
        "network is unreachable",
        "connection refused",
        "ssl:",
    ]) {
        Network
    } else if has(&[
        "unable to extract",
        "signature extraction failed",
        "nsig extraction failed",
        "http error 403",
        "precondition check failed",
        "please report this issue",
        "latest version",
        "challenge",
    ]) {
        ExtractorBroken
    } else {
        Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::DownloadErrorKind::*;
    use super::*;

    #[test]
    fn classifies_real_messages() {
        // Реальные сообщения yt-dlp.
        assert_eq!(
            classify("[youtube] aaaaaaaaaaa: This video is unavailable"),
            Unavailable
        );
        assert_eq!(
            classify("[generic] 'hello world' is not a valid URL"),
            InvalidUrl
        );
        assert_eq!(
            classify("[generic] x: Unable to download webpage: HTTP Error 404: Not Found"),
            Network
        );
        assert_eq!(
            classify("[youtube] x: Sign in to confirm your age. This video may be inappropriate"),
            AgeRestricted
        );
        assert_eq!(
            classify("[youtube] x: Sign in to confirm you’re not a bot. Use --cookies"),
            LoginRequired
        );
        assert_eq!(
            classify("[youtube] x: nsig extraction failed: Some formats may be missing"),
            ExtractorBroken
        );
        assert_eq!(
            classify("Requested format is not available. Use --list-formats"),
            FormatUnavailable
        );
        assert_eq!(
            classify("[youtube:tab] PLx: YouTube said: The playlist does not exist."),
            PlaylistUnavailable
        );
        assert!(!PlaylistUnavailable.suggests_update());
        assert_eq!(classify("something odd"), Unknown);
        assert!(ExtractorBroken.suggests_update());
        assert!(!Unavailable.suggests_update());
    }
}
