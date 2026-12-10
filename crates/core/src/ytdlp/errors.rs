//! Понятные причины ошибок yt-dlp (по тексту сообщения).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadErrorKind {
    /// Ссылка не на видео или сайт не поддерживается.
    InvalidUrl,
    /// Видео удалено, скрыто, приватное, только для спонсоров.
    Unavailable,
    /// Ограничение по возрасту — нужен вход в аккаунт.
    AgeRestricted,
    /// Нужен вход в аккаунт: YouTube просит подтвердить, что вы не бот, видео только для
    /// участников канала, раздел аккаунта (подписки, история…).
    LoginRequired,
    /// Вход был, но YouTube отозвал cookies (сменил их в браузере) — нужно войти заново.
    CookiesExpired,
    /// yt-dlp не смог прочитать cookies браузера: браузер не найден, база заблокирована
    /// запущенным браузером или зашифрована так, что её не расшифровать (Chrome на Windows).
    CookiesUnreadable,
    /// Это плейлист, а нужно одно видео (его открывают на странице «Ссылки»).
    Playlist,
    /// Плейлист закрыт или не существует: гостю YouTube отвечает на оба случая одинаково.
    /// Свои закрытые плейлисты открываются после входа в аккаунт.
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
    /// Всё остальное. Причина из истории, записанная более новой версией приложения,
    /// при чтении тоже становится `Unknown`.
    #[serde(other)]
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
                | Self::CookiesExpired
                | Self::Live
                | Self::Playlist
        )
    }

    /// Ошибка, причиной которой может быть отозванный вход: если yt-dlp предупредил, что
    /// cookies больше не действуют, правильная причина — [`Self::CookiesExpired`].
    pub fn with_expired_cookies(self, expired: bool) -> Self {
        let login_related = matches!(
            self,
            Self::LoginRequired
                | Self::AgeRestricted
                | Self::Unavailable
                | Self::PlaylistUnavailable
                | Self::Unknown
        );
        if expired && login_related {
            Self::CookiesExpired
        } else {
            self
        }
    }
}

/// Предупреждение yt-dlp: YouTube сменил cookies аккаунта, дальше yt-dlp работает без входа.
const COOKIES_EXPIRED: &str = "cookies are no longer valid";

/// Есть ли в выводе yt-dlp предупреждение об отозванных cookies.
pub fn mentions_expired_cookies(output: &str) -> bool {
    output.contains(COOKIES_EXPIRED)
}

pub fn classify(message: &str) -> DownloadErrorKind {
    use DownloadErrorKind::*;
    let m = message.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| m.contains(n));

    if has(&[
        // Сообщения модуля cookies yt-dlp (cookies.py).
        "cookies database",
        "cookie database",
        "failed to load cookies",
        "failed to decrypt with dpapi",
        "unsupported browser",
        "unsupported keyring",
        "does not support profiles",
        "could not find local state file",
        "secretstorage not available",
        "kwallet-query",
        "failed to read from keyring",
    ]) {
        CookiesUnreadable
    } else if has(&["is not a valid url", "unsupported url"]) {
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
        "login details are needed",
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

    #[test]
    fn classifies_cookie_problems() {
        assert_eq!(
            classify("could not find firefox cookies database in '/home/u/.mozilla/firefox/nope'"),
            CookiesUnreadable
        );
        assert_eq!(
            classify(
                "Could not copy Chrome cookie database. See  https://github.com/yt-dlp/yt-dlp/issues/7271  for more info"
            ),
            CookiesUnreadable
        );
        assert_eq!(
            classify(
                "Failed to decrypt with DPAPI. See  https://github.com/yt-dlp/yt-dlp/issues/10927"
            ),
            CookiesUnreadable
        );
        assert_eq!(
            classify(
                "[youtube:subscriptions] Login details are needed to download this content. \
                 Use --cookies-from-browser or --cookies for the authentication."
            ),
            LoginRequired
        );
        assert!(!CookiesUnreadable.skippable_in_playlist());
        assert!(!CookiesExpired.suggests_update());
    }

    #[test]
    fn expired_cookies_refine_login_errors_only() {
        let warning = "WARNING: [youtube] The provided YouTube account cookies are no longer valid. \
                       They have likely been rotated in the browser as a security measure.";
        assert!(mentions_expired_cookies(warning));
        assert_eq!(LoginRequired.with_expired_cookies(true), CookiesExpired);
        assert_eq!(AgeRestricted.with_expired_cookies(true), CookiesExpired);
        assert_eq!(Network.with_expired_cookies(true), Network);
        assert_eq!(LoginRequired.with_expired_cookies(false), LoginRequired);
    }
}
