//! Ядро YT Downloader.
//!
//! Не зависит от Tauri: тот же код будет использовать Native Messaging хост
//! для браузерного расширения (см. docs/ARCHITECTURE.md).

pub mod account;
pub mod deps;
pub mod error;
pub mod fsutil;
pub mod history;
pub mod http;
pub mod info;
pub mod jobs;
pub mod logging;
pub mod merge;
pub mod naming;
pub mod paths;
pub mod playlist;
pub mod process;
pub mod redact;
pub mod settings;
pub mod ytdlp;

pub use error::{Error, ErrorCode, ErrorPayload, Result};
