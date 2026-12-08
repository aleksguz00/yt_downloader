//! Чтение релизов с GitHub (REST API, без токена: 60 запросов в час — с запасом).

use serde::Deserialize;

use crate::{Error, Result};

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    /// `sha256:<hex>` — GitHub считает сам при загрузке файла в релиз.
    #[serde(default)]
    pub digest: Option<String>,
    /// Время загрузки файла, ISO 8601.
    pub updated_at: String,
}

impl Asset {
    pub fn sha256(&self) -> Option<String> {
        self.digest
            .as_deref()?
            .strip_prefix("sha256:")
            .filter(|h| is_sha256_hex(h))
            .map(str::to_ascii_lowercase)
    }
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

pub async fn latest_release(client: &reqwest::Client, repo: &str) -> Result<Release> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await?;
    let status = resp.status();
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err(Error::Network(
            "GitHub API rate limit exceeded, try again in an hour".into(),
        ));
    }
    if !status.is_success() {
        return Err(Error::Network(format!("GitHub API {repo}: HTTP {status}")));
    }
    Ok(resp.json::<Release>().await?)
}

/// Скачивает небольшой текстовый файл (например, файл с контрольными суммами).
pub async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String> {
    let resp = client.get(url).send().await?.error_for_status()?;
    Ok(resp.text().await?)
}

/// Ищет SHA256 для `file_name` в файле контрольных сумм. Понимает форматы:
/// `<hex>  <имя>` (sha256sum, несколько строк) и вывод PowerShell `Get-FileHash`
/// (так выглядят .sha256sum-файлы Deno для Windows), где хеш — единственный.
pub fn find_checksum(checksums: &str, file_name: &str) -> Option<String> {
    let hex_words = |line: &str| -> Vec<String> {
        line.split(|c: char| c.is_whitespace() || c == '*' || c == ':')
            .filter(|w| is_sha256_hex(w))
            .map(str::to_ascii_lowercase)
            .collect()
    };
    // Строка, где упомянут нужный файл.
    for line in checksums.lines() {
        let names_file = line
            .split(|c: char| c.is_whitespace() || c == '*' || c == '\\' || c == '/')
            .any(|w| w == file_name);
        if names_file && let Some(hash) = hex_words(line).into_iter().next() {
            return Some(hash);
        }
    }
    // Файл с единственным хешем.
    let all: Vec<String> = checksums.lines().flat_map(hex_words).collect();
    match all.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    }
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const H1: &str = "e890975bc2549807bbcc0b584ffafda72cc7c93349dd99c80483dd784f6c4609";
    const H2: &str = "a173f52e46a9a512adbf553f5e5c4c3ad92aa7191e196d464da3d9fbddf629ef";

    #[test]
    fn sha256sum_format() {
        let text = format!("{H2}  other.zip\n{H1}  yt-dlp_linux.zip\n");
        assert_eq!(
            find_checksum(&text, "yt-dlp_linux.zip").as_deref(),
            Some(H1)
        );
        assert_eq!(find_checksum(&text, "missing.zip"), None);
    }

    #[test]
    fn powershell_format() {
        let text = format!(
            "\nAlgorithm : SHA256\nHash      : {}\nPath      : C:\\a\\deno\\target\\release\\deno-x86_64-pc-windows-msvc.zip\n",
            H1.to_uppercase()
        );
        assert_eq!(
            find_checksum(&text, "deno-x86_64-pc-windows-msvc.zip").as_deref(),
            Some(H1)
        );
    }

    #[test]
    fn digest_field() {
        let asset = Asset {
            name: "x".into(),
            size: 1,
            browser_download_url: String::new(),
            digest: Some(format!("sha256:{}", H1.to_uppercase())),
            updated_at: String::new(),
        };
        assert_eq!(asset.sha256().as_deref(), Some(H1));
        let no_digest = Asset {
            digest: None,
            ..asset
        };
        assert_eq!(no_digest.sha256(), None);
    }
}
