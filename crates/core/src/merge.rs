//! Склейка плейлиста в один файл (PL-5, PL-6): сведения о частях (ffprobe), можно ли
//! склеить без перекодирования, главы (FFMETADATA), запуск ffmpeg с прогрессом и отменой.
//! Части скачивает очередь (`jobs.rs`) обычным yt-dlp — каждую в одном и том же формате.
//!
//! Проверено на ffmpeg из `yt-dlp/FFmpeg-Builds`: concat demuxer с `-c copy` и главами
//! работает для mp4, mkv, webm, m4a, mp3 и opus. FLAC так склеивается неправильно
//! (длительность — как у первой части), поэтому FLAC при склейке всегда перекодируется
//! (FLAC → FLAC, без потерь), а главы ему пишутся тегами `CHAPTERnnn`: муксер FLAC
//! главы из FFMETADATA не сохраняет.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

use crate::Result;
use crate::process;
use crate::settings::DownloadMode;
use crate::ytdlp::Failure;
use crate::ytdlp::errors::{DownloadErrorKind, classify};

/// Параметры видеопотока, от которых зависит, склеятся ли части без перекодирования.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoParams {
    pub codec: String,
    pub profile: Option<String>,
    pub width: u32,
    pub height: u32,
    /// Как у ffprobe: `30/1`, `30000/1001`.
    pub frame_rate: String,
    pub pix_fmt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioParams {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    /// Секунды.
    pub duration: f64,
    pub video: Option<VideoParams>,
    pub audio: Option<AudioParams>,
}

#[derive(Deserialize)]
struct RawProbe {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
}

#[derive(Deserialize)]
struct RawStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    profile: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    r_frame_rate: Option<String>,
    pix_fmt: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    disposition: Option<RawDisposition>,
}

#[derive(Deserialize)]
struct RawDisposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize)]
struct RawFormat {
    duration: Option<String>,
}

fn parse_probe(json: &str) -> Result<MediaInfo> {
    let raw: RawProbe = serde_json::from_str(json)?;
    let of_type = |kind: &str| {
        raw.streams.iter().find(|s| {
            s.codec_type.as_deref() == Some(kind)
                // Обложка внутри аудиофайла — тоже «видеопоток», но не видео.
                && s.disposition.as_ref().is_none_or(|d| d.attached_pic == 0)
        })
    };
    let video = of_type("video").map(|s| VideoParams {
        codec: s.codec_name.clone().unwrap_or_default(),
        profile: s.profile.clone(),
        width: s.width.unwrap_or(0),
        height: s.height.unwrap_or(0),
        frame_rate: s.r_frame_rate.clone().unwrap_or_default(),
        pix_fmt: s.pix_fmt.clone(),
    });
    let audio = of_type("audio").map(|s| AudioParams {
        codec: s.codec_name.clone().unwrap_or_default(),
        sample_rate: s
            .sample_rate
            .as_deref()
            .and_then(|r| r.parse().ok())
            .unwrap_or(0),
        channels: s.channels.unwrap_or(0),
    });
    let duration = raw
        .format
        .and_then(|f| f.duration)
        .and_then(|d| d.parse().ok())
        .unwrap_or(0.0);
    Ok(MediaInfo {
        duration,
        video,
        audio,
    })
}

/// ffprobe лежит рядом с ffmpeg (и во встроенной сборке, и в системе).
pub fn ffprobe_path(ffmpeg: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let sibling = ffmpeg.with_file_name(name);
    if sibling.is_file() {
        return sibling;
    }
    which::which("ffprobe").unwrap_or(sibling)
}

/// Длительность и параметры потоков файла.
pub async fn probe(ffprobe: &Path, file: &Path) -> Result<MediaInfo> {
    let mut args: Vec<OsString> = [
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type,codec_name,profile,width,height,r_frame_rate,pix_fmt,sample_rate,\
         channels:stream_disposition=attached_pic:format=duration",
        "-of",
        "json",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.push(file.into());
    let json = process::run_capture(ffprobe, args, Duration::from_secs(60)).await?;
    parse_probe(&json)
}

/// Части можно склеить без перекодирования, только если потоки у всех одинаковые.
pub fn compatible(parts: &[MediaInfo]) -> bool {
    let Some(first) = parts.first() else {
        return true;
    };
    parts
        .iter()
        .all(|p| p.video == first.video && p.audio == first.audio)
}

/// К чему приводятся части перед склейкой, если они разные.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Ширина, высота (чётные — так требует yuv420p) и кадров в секунду.
    pub video: Option<(u32, u32, u32)>,
    pub audio: bool,
}

impl Target {
    /// Самый большой кадр среди частей (меньшие вписываются с полями), самая высокая
    /// частота кадров (не выше 60), стерео 48 кГц.
    pub fn for_parts(parts: &[MediaInfo], mode: DownloadMode) -> Self {
        let even = |v: u32| (v.max(2) + 1) & !1;
        let video = (mode != DownloadMode::AudioOnly)
            .then(|| {
                let biggest = parts
                    .iter()
                    .filter_map(|p| p.video.as_ref())
                    .max_by_key(|v| u64::from(v.width) * u64::from(v.height))?;
                let fps = parts
                    .iter()
                    .filter_map(|p| p.video.as_ref())
                    .filter_map(|v| frame_rate(&v.frame_rate))
                    .fold(0.0_f64, f64::max);
                let fps = if fps > 0.0 {
                    fps.round().clamp(1.0, 60.0)
                } else {
                    30.0
                };
                // В диапазоне 1…60 — приведение без потерь.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let fps = fps as u32;
                Some((even(biggest.width), even(biggest.height), fps))
            })
            .flatten();
        let audio = mode != DownloadMode::VideoOnly && parts.iter().any(|p| p.audio.is_some());
        Self { video, audio }
    }
}

/// `30000/1001` → 29.97.
fn frame_rate(s: &str) -> Option<f64> {
    let (num, den) = s.split_once('/').unwrap_or((s, "1"));
    let (num, den): (f64, f64) = (num.parse().ok()?, den.parse().ok()?);
    (den > 0.0 && num > 0.0).then(|| num / den)
}

/// Кодеки при перекодировании — под формат итогового файла.
fn encoder_args(ext: &str) -> &'static [&'static str] {
    match ext {
        "webm" => &[
            "-c:v",
            "libvpx-vp9",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
            "-row-mt",
            "1",
            "-crf",
            "32",
            "-b:v",
            "0",
            "-c:a",
            "libopus",
            "-b:a",
            "160k",
        ],
        "mp3" => &["-c:a", "libmp3lame", "-q:a", "0"],
        "m4a" => &["-c:a", "aac", "-b:a", "256k"],
        "opus" => &["-c:a", "libopus", "-b:a", "192k"],
        "flac" => &["-c:a", "flac"],
        // mp4, mkv
        _ => &[
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-c:a", "aac", "-b:a", "192k",
        ],
    }
}

fn os_args(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

/// Общее начало: перезаписывать выход, только ошибки, не ждать ввода.
const BASE_ARGS: [&str; 5] = ["-y", "-v", "error", "-nostdin", "-hide_banner"];
/// Прогресс машиночитаемыми строками `key=value` в stdout.
const PROGRESS_ARGS: [&str; 3] = ["-progress", "pipe:1", "-nostats"];

/// Перекодирует одну часть к общим параметрам `target`. Части без звука получают тишину,
/// чтобы у всех был одинаковый набор потоков.
pub fn normalize_args(
    input: &Path,
    output: &Path,
    part: &MediaInfo,
    target: &Target,
    ext: &str,
) -> Vec<OsString> {
    let mut args = os_args(&BASE_ARGS);
    args.extend(os_args(&["-i"]));
    args.push(input.into());
    let silent = target.audio && part.audio.is_none();
    if silent {
        args.extend(os_args(&[
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo",
        ]));
    }
    if let Some((w, h, fps)) = target.video {
        args.extend(os_args(&["-map", "0:v:0", "-vf"]));
        args.push(
            format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,\
                 pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p"
            )
            .into(),
        );
    } else {
        args.push("-vn".into());
    }
    if target.audio {
        args.extend(os_args(&[
            "-map",
            if silent { "1:a:0" } else { "0:a:0" },
            "-af",
            "aresample=48000",
            "-ac",
            "2",
        ]));
    } else {
        args.push("-an".into());
    }
    args.extend(os_args(encoder_args(ext)));
    if silent {
        args.push("-shortest".into());
    }
    args.extend(os_args(&["-map_metadata", "-1", "-map_chapters", "-1"]));
    args.extend(os_args(&PROGRESS_ARGS));
    args.push(output.into());
    args
}

/// Глава итогового файла: видео плейлиста.
pub struct Chapter<'a> {
    pub title: &'a str,
    /// Секунды.
    pub duration: f64,
}

/// В FFMETADATA `=`, `;`, `#`, `\` и перевод строки экранируются обратной чертой.
fn escape_meta(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '=' | ';' | '#' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Миллисекунды начала каждой главы и конца последней.
fn chapter_bounds(chapters: &[Chapter]) -> Vec<(u64, u64)> {
    let mut start = 0.0_f64;
    chapters
        .iter()
        .map(|c| {
            let end = start + c.duration.max(0.0);
            // Миллисекунды неотрицательны и далеки от предела u64.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let bounds = (
                (start * 1000.0).round() as u64,
                (end * 1000.0).round() as u64,
            );
            start = end;
            bounds
        })
        .collect()
}

/// Файл метаданных ffmpeg: название и главы.
pub fn ffmetadata(title: &str, chapters: &[Chapter]) -> String {
    let mut out = format!(";FFMETADATA1\ntitle={}\n", escape_meta(title));
    for (c, (start, end)) in chapters.iter().zip(chapter_bounds(chapters)) {
        out.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={}\n",
            escape_meta(c.title)
        ));
    }
    out
}

/// Главы для FLAC: теги `CHAPTER001=00:01:02.500`, `CHAPTER001NAME=…`.
fn flac_chapter_args(chapters: &[Chapter]) -> Vec<OsString> {
    let mut args = Vec::new();
    for (i, (c, (start, _))) in chapters.iter().zip(chapter_bounds(chapters)).enumerate() {
        let n = i + 1;
        let (h, m, s, ms) = (
            start / 3_600_000,
            start / 60_000 % 60,
            start / 1000 % 60,
            start % 1000,
        );
        args.push("-metadata".into());
        args.push(format!("CHAPTER{n:03}={h:02}:{m:02}:{s:02}.{ms:03}").into());
        args.push("-metadata".into());
        args.push(format!("CHAPTER{n:03}NAME={}", c.title.replace(['\n', '\r'], " ")).into());
    }
    args
}

/// Список для concat demuxer: имена файлов в той же папке, что и список.
pub fn concat_list(files: &[String]) -> String {
    files
        .iter()
        .map(|f| format!("file '{}'\n", f.replace('\'', r"'\''")))
        .collect()
}

/// Склейка частей из `list` с главами из `meta` в `output`.
pub fn concat_args(
    list: &Path,
    meta: &Path,
    output: &Path,
    ext: &str,
    chapters: &[Chapter],
) -> Vec<OsString> {
    let mut args = os_args(&BASE_ARGS);
    args.extend(os_args(&["-f", "concat", "-safe", "0", "-i"]));
    args.push(list.into());
    args.push("-i".into());
    args.push(meta.into());
    args.extend(os_args(&[
        "-map",
        "0:v?",
        "-map",
        "0:a?",
        "-map_metadata",
        "1",
        "-map_chapters",
        "1",
    ]));
    if ext == "flac" {
        args.extend(os_args(&["-c:a", "flac"]));
        args.extend(flac_chapter_args(chapters));
    } else {
        args.extend(os_args(&["-c", "copy"]));
    }
    args.extend(os_args(&PROGRESS_ARGS));
    args.push(output.into());
    args
}

/// Запускает ffmpeg; `on_ratio` получает долю готовности (по `out_time_us` из `-progress`
/// относительно `duration`). `cancel` = true — процесс завершается.
pub async fn run_ffmpeg(
    ffmpeg: &Path,
    args: &[OsString],
    duration: f64,
    mut cancel: watch::Receiver<bool>,
    on_spawn: impl FnOnce(u32),
    mut on_ratio: impl FnMut(f64),
) -> std::result::Result<(), Failure> {
    let mut child = process::command(ffmpeg)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Failure::Error {
            kind: DownloadErrorKind::FfmpegMissing,
            message: format!("cannot start ffmpeg: {e}"),
        })?;
    if let Some(pid) = child.id() {
        on_spawn(pid);
    }
    let mut out = BufReader::new(child.stdout.take().expect("piped")).lines();
    let mut err = BufReader::new(child.stderr.take().expect("piped")).lines();
    let (mut out_open, mut err_open, mut cancel_open) = (true, true, true);
    let mut stderr_tail: Vec<String> = Vec::new();

    // Отмену могли нажать до запуска.
    let mut canceled = *cancel.borrow();
    while !canceled && (out_open || err_open) {
        tokio::select! {
            line = out.next_line(), if out_open => match line {
                Ok(Some(line)) => {
                    let us = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok());
                    if let Some(us) = us.filter(|_| duration > 0.0) {
                        on_ratio((us / 1e6 / duration).clamp(0.0, 1.0));
                    }
                }
                _ => out_open = false,
            },
            line = err.next_line(), if err_open => match line {
                Ok(Some(line)) if !line.trim().is_empty() => {
                    tracing::debug!(target: "ffmpeg", "{}", line.trim());
                    stderr_tail.push(line.trim().to_owned());
                    if stderr_tail.len() > 10 {
                        stderr_tail.remove(0);
                    }
                }
                Ok(Some(_)) => {}
                _ => err_open = false,
            },
            changed = cancel.changed(), if cancel_open => {
                if changed.is_err() {
                    cancel_open = false;
                } else {
                    canceled = *cancel.borrow();
                }
            }
        }
    }
    if canceled {
        if let Some(pid) = child.id() {
            process::kill_tree(pid);
        }
        let _ = child.wait().await;
        return Err(Failure::Canceled);
    }

    let status = child.wait().await.map_err(|e| Failure::Error {
        kind: DownloadErrorKind::MergeFailed,
        message: e.to_string(),
    })?;
    if status.success() {
        return Ok(());
    }
    let message = if stderr_tail.is_empty() {
        format!("ffmpeg exited with {status}")
    } else {
        stderr_tail.join("\n")
    };
    let kind = match classify(&message) {
        DownloadErrorKind::Disk => DownloadErrorKind::Disk,
        _ => DownloadErrorKind::MergeFailed,
    };
    Err(Failure::Error { kind, message })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media(w: u32, h: u32, fps: &str, rate: u32) -> MediaInfo {
        MediaInfo {
            duration: 10.0,
            video: Some(VideoParams {
                codec: "h264".into(),
                profile: Some("High".into()),
                width: w,
                height: h,
                frame_rate: fps.into(),
                pix_fmt: Some("yuv420p".into()),
            }),
            audio: Some(AudioParams {
                codec: "aac".into(),
                sample_rate: rate,
                channels: 2,
            }),
        }
    }

    #[test]
    fn parses_ffprobe_json_and_skips_cover_art() {
        // Реальный вывод ffprobe (+ обложка, как во встроенной в mp3 картинке).
        let json = r#"{
            "streams": [
                {"codec_name": "mjpeg", "codec_type": "video", "width": 600, "height": 600,
                 "disposition": {"attached_pic": 1}},
                {"codec_name": "h264", "profile": "High", "codec_type": "video", "width": 1920,
                 "height": 1080, "pix_fmt": "yuv420p", "r_frame_rate": "30000/1001",
                 "disposition": {"attached_pic": 0}},
                {"codec_name": "aac", "profile": "LC", "codec_type": "audio", "sample_rate": "44100",
                 "channels": 2, "r_frame_rate": "0/0", "disposition": {"attached_pic": 0}}
            ],
            "format": {"duration": "212.345000"}
        }"#;
        let info = parse_probe(json).unwrap();
        assert!((info.duration - 212.345).abs() < 1e-9);
        let v = info.video.unwrap();
        assert_eq!((v.codec.as_str(), v.width, v.height), ("h264", 1920, 1080));
        assert_eq!(info.audio.unwrap().sample_rate, 44100);
    }

    #[test]
    fn compatibility_and_target() {
        let a = media(1920, 1080, "30/1", 48000);
        assert!(compatible(&[a.clone(), a.clone()]));
        assert!(!compatible(&[a.clone(), media(1280, 720, "30/1", 48000)]));
        assert!(!compatible(&[a.clone(), media(1920, 1080, "30/1", 44100)]));

        let parts = [
            media(1280, 720, "60/1", 44100),
            media(1919, 1080, "30000/1001", 48000),
        ];
        let t = Target::for_parts(&parts, DownloadMode::VideoAudio);
        assert_eq!(
            t,
            Target {
                video: Some((1920, 1080, 60)),
                audio: true
            }
        );
        let t = Target::for_parts(&parts, DownloadMode::AudioOnly);
        assert_eq!(
            t,
            Target {
                video: None,
                audio: true
            }
        );
        let t = Target::for_parts(&parts, DownloadMode::VideoOnly);
        assert!(!t.audio);
    }

    #[test]
    fn metadata_has_escaped_chapters() {
        let chapters = [
            Chapter {
                title: "Первая: «глава»",
                duration: 2.0,
            },
            Chapter {
                title: "a=b;c#d\\e\nf",
                duration: 1.5,
            },
        ];
        let meta = ffmetadata("Плейлист", &chapters);
        assert_eq!(
            meta,
            ";FFMETADATA1\ntitle=Плейлист\n\
             [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Первая: «глава»\n\
             [CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=3500\ntitle=a\\=b\\;c\\#d\\\\e f\n"
        );
        let flac: Vec<String> = flac_chapter_args(&chapters)
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(flac[1], "CHAPTER001=00:00:00.000");
        assert_eq!(flac[5], "CHAPTER002=00:00:02.000");
        assert_eq!(flac[7], "CHAPTER002NAME=a=b;c#d\\e f");
    }

    #[test]
    fn concat_list_quotes_names() {
        assert_eq!(
            concat_list(&["0001.mp4".into(), "it's.mp4".into()]),
            "file '0001.mp4'\nfile 'it'\\''s.mp4'\n"
        );
    }

    #[test]
    fn normalize_adds_silence_to_parts_without_audio() {
        let target = Target {
            video: Some((1920, 1080, 30)),
            audio: true,
        };
        let mut part = media(1280, 720, "30/1", 48000);
        part.audio = None;
        let args: Vec<String> = normalize_args(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            &part,
            &target,
            "mp4",
        )
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
        let joined = args.join(" ");
        assert!(joined.contains("anullsrc"), "{joined}");
        assert!(joined.contains("-map 1:a:0"), "{joined}");
        assert!(joined.contains("-shortest"), "{joined}");
        assert!(joined.contains("scale=1920:1080"), "{joined}");
        assert_eq!(args.last().unwrap(), "out.mp4");
    }
}
