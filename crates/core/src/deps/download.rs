//! Скачивание файла с прогрессом и проверкой SHA256 «на лету».

use std::path::Path;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::{Error, Result};

const PROGRESS_EVERY: Duration = Duration::from_millis(150);

/// Скачивает `url` в `dest`, по ходу считая SHA256. Если хеш не совпал с ожидаемым —
/// файл удаляется и возвращается ошибка: повреждённый или подменённый файл не используется.
pub async fn download_verified(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha256: &str,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| Error::io(dest, e))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_report = Instant::now();
    on_progress(0, total);

    while let Some(chunk) = resp.chunk().await? {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| Error::io(dest, e))?;
        downloaded += chunk.len() as u64;
        if last_report.elapsed() >= PROGRESS_EVERY {
            on_progress(downloaded, total);
            last_report = Instant::now();
        }
    }
    file.flush().await.map_err(|e| Error::io(dest, e))?;
    drop(file);
    on_progress(downloaded, total);

    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        let _ = tokio::fs::remove_file(dest).await;
        return Err(Error::ChecksumMismatch {
            file: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            expected: expected_sha256.to_owned(),
            actual,
        });
    }
    Ok(())
}
