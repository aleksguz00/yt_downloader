//! Ядро YT Downloader.
//!
//! Не зависит от Tauri: тот же код будет использовать Native Messaging хост
//! для браузерного расширения (см. docs/ARCHITECTURE.md).

pub mod error;
pub mod info;
pub mod logging;
pub mod paths;
pub mod redact;
pub mod settings;

pub use error::{Error, ErrorCode, ErrorPayload, Result};
