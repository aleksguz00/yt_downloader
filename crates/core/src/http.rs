//! Общий HTTP-клиент.
//!
//! TLS — rustls с криптографией `ring`: собирается без CMake/NASM/OpenSSL
//! на Linux и Windows. Сертификаты — из хранилища ОС. Прокси — из переменных
//! окружения и настроек системы.

use std::sync::Once;
use std::time::Duration;

use crate::Result;

/// Без названия приложения и версии: сервисам незачем знать подробности.
const USER_AGENT: &str = "ytd-desktop";

static INSTALL_CRYPTO: Once = Once::new();

pub fn client() -> Result<reqwest::Client> {
    INSTALL_CRYPTO.call_once(|| {
        // `ring` помечен устаревшим из-за отсутствия постквантовых алгоритмов. Нам это
        // не критично (качаем публичные файлы и сверяем SHA256), зато ring собирается
        // на Windows без CMake/NASM — в отличие от aws-lc-rs. Пересмотреть, если появится ADR.
        // Ошибка install_default = провайдер уже установлен кем-то ещё — это нормально.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    Ok(reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        // Таймаут на паузу между порциями данных, а не на всю загрузку (файлы большие).
        .read_timeout(Duration::from_secs(60))
        .build()?)
}
