use std::path::PathBuf;

use serde::Serialize;
use ts_rs::TS;

use crate::ytdlp::errors::DownloadErrorKind;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error ({path}): {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid settings: {0}")]
    InvalidSettings(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("logging init failed: {0}")]
    Logging(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },

    #[error("{0} is not available for this platform")]
    UnsupportedPlatform(String),

    #[error("archive error: {0}")]
    Archive(String),

    #[error("tool check failed: {0}")]
    ToolFailed(String),

    #[error("operation already in progress: {0}")]
    Busy(String),

    #[error("{0}")]
    NotFound(String),

    /// Файл cookies не подходит для входа: не формат Netscape или в нём нет входа в YouTube.
    #[error("unsuitable cookies file: {0}")]
    CookieFile(String),

    #[error("{message}")]
    Download {
        kind: DownloadErrorKind,
        message: String,
    },
}

impl Error {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Io { .. } => ErrorCode::Io,
            Self::InvalidSettings(_) => ErrorCode::InvalidSettings,
            Self::Network(_) => ErrorCode::Network,
            Self::ChecksumMismatch { .. } => ErrorCode::Checksum,
            Self::UnsupportedPlatform(_) => ErrorCode::UnsupportedPlatform,
            Self::ToolFailed(_) => ErrorCode::ToolFailed,
            Self::Busy(_) => ErrorCode::Busy,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::CookieFile(_) => ErrorCode::CookieFile,
            Self::Download { .. } => ErrorCode::Download,
            Self::Json(_) | Self::Logging(_) | Self::Archive(_) => ErrorCode::Internal,
        }
    }
}

/// Машиночитаемый код ошибки: по нему UI выбирает перевод сообщения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ErrorCode {
    Io,
    InvalidSettings,
    Network,
    Checksum,
    UnsupportedPlatform,
    ToolFailed,
    Busy,
    NotFound,
    /// Файл cookies не подходит (этап 7).
    CookieFile,
    /// Ошибка yt-dlp; подробная причина — в `ErrorPayload.downloadKind`.
    Download,
    Internal,
}

/// Ошибка в том виде, в котором она уходит в UI (и позже — в расширение).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ErrorPayload {
    pub code: ErrorCode,
    /// Текст для лога и блока «Подробнее» (на английском).
    pub message: String,
    /// Причина ошибки yt-dlp (для `code == download`).
    pub download_kind: Option<DownloadErrorKind>,
}

impl ErrorPayload {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            download_kind: None,
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(err: reqwest::Error) -> Self {
        // Без URL: в нём могут оказаться параметры, которые не нужно светить в логах.
        Self::Network(err.without_url().to_string())
    }
}

impl From<Error> for ErrorPayload {
    fn from(err: Error) -> Self {
        let download_kind = match &err {
            Error::Download { kind, .. } => Some(*kind),
            _ => None,
        };
        Self {
            download_kind,
            ..Self::new(err.code(), err.to_string())
        }
    }
}
