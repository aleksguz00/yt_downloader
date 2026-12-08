//! Какие файлы скачивать для текущей ОС и архитектуры.

use crate::{Error, Result};

use super::{Tool, UpdateChannel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
}

impl Platform {
    pub fn current() -> Result<Self> {
        let os = match std::env::consts::OS {
            "linux" => Os::Linux,
            "windows" => Os::Windows,
            other => return Err(Error::UnsupportedPlatform(format!("OS {other}"))),
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => Arch::X86_64,
            "aarch64" => Arch::Aarch64,
            other => return Err(Error::UnsupportedPlatform(format!("CPU {other}"))),
        };
        Ok(Self { os, arch })
    }

    pub fn exe(&self, name: &str) -> String {
        match self.os {
            Os::Windows => format!("{name}.exe"),
            Os::Linux => name.to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    TarXz,
}

/// Откуда и что скачивать для инструмента.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    /// GitHub-репозиторий `владелец/имя`.
    pub repo: &'static str,
    /// Имя файла в релизе.
    pub asset: String,
    pub archive: ArchiveKind,
    /// Главный исполняемый файл внутри каталога инструмента.
    pub exe: String,
    /// Файл с контрольными суммами в релизе — запасной вариант, если GitHub не отдал `digest`.
    pub checksums_asset: String,
}

pub fn spec(tool: Tool, channel: UpdateChannel, p: Platform) -> Result<ToolSpec> {
    use Arch::*;
    use Os::*;
    let spec = match tool {
        // Распакованные (onedir) сборки: запускаются заметно быстрее однофайловых,
        // которые при каждом запуске распаковывают себя во временную папку.
        Tool::YtDlp => {
            let (asset, exe) = match (p.os, p.arch) {
                (Linux, X86_64) => ("yt-dlp_linux.zip", "yt-dlp_linux"),
                (Linux, Aarch64) => ("yt-dlp_linux_aarch64.zip", "yt-dlp_linux_aarch64"),
                (Windows, X86_64) => ("yt-dlp_win.zip", "yt-dlp.exe"),
                (Windows, Aarch64) => ("yt-dlp_win_arm64.zip", "yt-dlp.exe"),
            };
            ToolSpec {
                repo: match channel {
                    UpdateChannel::Stable => "yt-dlp/yt-dlp",
                    UpdateChannel::Nightly => "yt-dlp/yt-dlp-nightly-builds",
                },
                asset: asset.into(),
                archive: ArchiveKind::Zip,
                exe: exe.into(),
                checksums_asset: "SHA2-256SUMS".into(),
            }
        }
        // Сборки от команды yt-dlp (с их патчами). На Windows — shared-вариант:
        // ~90 МБ вместо ~200 МБ (библиотеки в DLL, а не внутри каждого exe).
        Tool::Ffmpeg => {
            let asset = match (p.os, p.arch) {
                (Linux, X86_64) => "ffmpeg-master-latest-linux64-gpl.tar.xz",
                (Linux, Aarch64) => "ffmpeg-master-latest-linuxarm64-gpl.tar.xz",
                (Windows, X86_64) => "ffmpeg-master-latest-win64-gpl-shared.zip",
                (Windows, Aarch64) => "ffmpeg-master-latest-winarm64-gpl-shared.zip",
            };
            ToolSpec {
                repo: "yt-dlp/FFmpeg-Builds",
                asset: asset.into(),
                archive: if p.os == Windows {
                    ArchiveKind::Zip
                } else {
                    ArchiveKind::TarXz
                },
                exe: p.exe("ffmpeg"),
                checksums_asset: "checksums.sha256".into(),
            }
        }
        Tool::Deno => {
            let target = match (p.os, p.arch) {
                (Linux, X86_64) => "x86_64-unknown-linux-gnu",
                (Linux, Aarch64) => "aarch64-unknown-linux-gnu",
                (Windows, X86_64) => "x86_64-pc-windows-msvc",
                (Windows, Aarch64) => "aarch64-pc-windows-msvc",
            };
            let asset = format!("deno-{target}.zip");
            ToolSpec {
                repo: "denoland/deno",
                checksums_asset: format!("{asset}.sha256sum"),
                asset,
                archive: ArchiveKind::Zip,
                exe: p.exe("deno"),
            }
        }
    };
    Ok(spec)
}

/// Какие файлы из архива нужны и куда их положить (путь внутри каталога инструмента).
/// `None` — файл не нужен.
pub fn map_entry(tool: Tool, entry: &str) -> Option<String> {
    let entry = entry.trim_start_matches("./");
    match tool {
        // Архив yt-dlp — это и есть готовый каталог программы: берём всё как есть.
        Tool::YtDlp => Some(entry.to_owned()),
        Tool::Deno => {
            let name = entry.rsplit('/').next()?;
            matches!(name, "deno" | "deno.exe").then(|| name.to_owned())
        }
        // Из ffmpeg-…/bin/ берём ffmpeg, ffprobe и (на Windows) DLL; ffplay и документация не нужны.
        Tool::Ffmpeg => {
            let (dir, name) = entry.rsplit_once('/')?;
            let in_bin = dir == "bin" || dir.ends_with("/bin");
            let wanted = matches!(name, "ffmpeg" | "ffprobe" | "ffmpeg.exe" | "ffprobe.exe")
                || name.to_ascii_lowercase().ends_with(".dll");
            (in_bin && wanted).then(|| name.to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: Platform = Platform {
        os: Os::Linux,
        arch: Arch::X86_64,
    };
    const WINDOWS: Platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };

    #[test]
    fn ytdlp_assets_per_channel_and_platform() {
        let s = spec(Tool::YtDlp, UpdateChannel::Stable, LINUX).unwrap();
        assert_eq!(
            (s.repo, s.asset.as_str(), s.exe.as_str()),
            ("yt-dlp/yt-dlp", "yt-dlp_linux.zip", "yt-dlp_linux")
        );
        let s = spec(Tool::YtDlp, UpdateChannel::Nightly, WINDOWS).unwrap();
        assert_eq!(
            (s.repo, s.asset.as_str(), s.exe.as_str()),
            (
                "yt-dlp/yt-dlp-nightly-builds",
                "yt-dlp_win.zip",
                "yt-dlp.exe"
            )
        );
    }

    #[test]
    fn ffmpeg_archive_kind() {
        let s = spec(Tool::Ffmpeg, UpdateChannel::Stable, LINUX).unwrap();
        assert_eq!(s.archive, ArchiveKind::TarXz);
        let s = spec(Tool::Ffmpeg, UpdateChannel::Stable, WINDOWS).unwrap();
        assert_eq!(s.archive, ArchiveKind::Zip);
        assert_eq!(s.exe, "ffmpeg.exe");
    }

    #[test]
    fn ffmpeg_entry_mapping() {
        let top = "ffmpeg-master-latest-linux64-gpl";
        assert_eq!(
            map_entry(Tool::Ffmpeg, &format!("{top}/bin/ffmpeg")),
            Some("ffmpeg".into())
        );
        assert_eq!(
            map_entry(Tool::Ffmpeg, &format!("{top}/bin/ffprobe")),
            Some("ffprobe".into())
        );
        assert_eq!(map_entry(Tool::Ffmpeg, &format!("{top}/bin/ffplay")), None);
        assert_eq!(
            map_entry(Tool::Ffmpeg, &format!("{top}/doc/faq.html")),
            None
        );
        assert_eq!(
            map_entry(Tool::Ffmpeg, "x/bin/avcodec-62.dll"),
            Some("avcodec-62.dll".into())
        );
    }

    #[test]
    fn deno_entry_mapping() {
        assert_eq!(map_entry(Tool::Deno, "deno"), Some("deno".into()));
        assert_eq!(map_entry(Tool::Deno, "deno.exe"), Some("deno.exe".into()));
        assert_eq!(map_entry(Tool::Deno, "README.md"), None);
    }
}
