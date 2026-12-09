//! Аргументы выбора формата yt-dlp (DL-2, DL-3, DL-3a, DL-3b, DL-3c).
//!
//! Проверено на реальном видео (4K, 60 fps, H.264 до 1080p):
//! - `-S res:1080` — лучшее не выше 1080p, а если такого нет — ближайшее большее (DL-3a);
//! - порядок ключей в `-S` = приоритет: `vcodec:h264,res:…` держится за H.264 даже ценой
//!   разрешения («Совместимость»), `res:…,vcodec:h264` берёт H.264 только при равном
//!   разрешении («Авто»);
//! - `[height>0]` отсекает странные форматы без кодеков, которые иначе выбираются как «b»;
//! - лучшая аудиодорожка YouTube бывает 5.1 — для «только аудио» берём стерео (`channels:2`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings::{AudioFormat, CodecPreference, Container, DownloadMode};

/// Что и в каком виде скачивать.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FormatOptions {
    pub mode: DownloadMode,
    /// Не выше этой высоты кадра; `None` — лучшее доступное.
    pub max_height: Option<u32>,
    pub container: Container,
    pub audio_format: AudioFormat,
    pub codec: CodecPreference,
}

impl FormatOptions {
    /// Расширение итогового файла — известно заранее, до скачивания,
    /// поэтому можно заранее выбрать свободное имя.
    pub fn final_ext(&self) -> &'static str {
        match self.mode {
            DownloadMode::AudioOnly => self.audio_format.ext(),
            DownloadMode::VideoAudio | DownloadMode::VideoOnly => self.container.ext(),
        }
    }

    /// WebM не умеет H.264/AAC — для него «Совместимость» не имеет смысла.
    fn effective_codec(&self) -> CodecPreference {
        if self.container == Container::Webm && self.codec == CodecPreference::Compatibility {
            CodecPreference::Auto
        } else {
            self.codec
        }
    }

    fn sort_keys(&self, with_audio: bool) -> Vec<String> {
        let res = match self.max_height {
            Some(h) => format!("res:{h}"),
            None => "res".to_owned(),
        };
        let (vcodec, acodec) = match self.container {
            Container::Webm => ("vcodec:vp9", "acodec:opus"),
            Container::Mp4 | Container::Mkv => ("vcodec:h264", "acodec:aac"),
        };
        let mut keys: Vec<String> = match self.effective_codec() {
            CodecPreference::Auto => vec![res, vcodec.into()],
            CodecPreference::Compatibility => vec![vcodec.into(), res],
            CodecPreference::Quality => vec![res],
        };
        if with_audio {
            if self.container == Container::Webm || self.codec != CodecPreference::Quality {
                keys.push(acodec.into());
            }
            if self.effective_codec() == CodecPreference::Compatibility {
                keys.push("channels:2".into());
            }
        }
        keys
    }

    /// Аргументы yt-dlp, задающие формат.
    pub fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let mut push = |items: &[&str]| args.extend(items.iter().map(|s| (*s).to_owned()));
        match self.mode {
            DownloadMode::VideoAudio => {
                let container = self.container.ext();
                push(&["-f", "bv*[height>0]+ba/b[height>0]/bv*+ba/b"]);
                push(&["-S", &self.sort_keys(true).join(",")]);
                push(&[
                    "--merge-output-format",
                    container,
                    "--remux-video",
                    container,
                ]);
            }
            DownloadMode::VideoOnly => {
                let container = self.container.ext();
                push(&["-f", "bv[height>0]/bv"]);
                push(&["-S", &self.sort_keys(false).join(",")]);
                push(&["--remux-video", container]);
            }
            DownloadMode::AudioOnly => {
                let source_codec = match self.audio_format {
                    AudioFormat::Opus | AudioFormat::Flac => "acodec:opus",
                    AudioFormat::Mp3 | AudioFormat::M4a => "acodec:aac",
                };
                push(&["-f", "ba/b", "-S", &format!("channels:2,{source_codec}")]);
                push(&["-x", "--audio-format", self.audio_format.ext()]);
                push(&["--audio-quality", "0"]);
                if self.audio_format == AudioFormat::Mp3 {
                    // MP3 — только моно/стерео: если источник всё же 5.1, сводим в стерео.
                    push(&["--postprocessor-args", "ExtractAudio:-ac 2"]);
                }
            }
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(mode: DownloadMode) -> FormatOptions {
        FormatOptions {
            mode,
            max_height: Some(1080),
            container: Container::Mp4,
            audio_format: AudioFormat::Mp3,
            codec: CodecPreference::Auto,
        }
    }

    fn sort_of(args: &[String]) -> &str {
        let i = args.iter().position(|a| a == "-S").unwrap();
        &args[i + 1]
    }

    #[test]
    fn video_audio_sorts_match_verified_behaviour() {
        let mut o = opts(DownloadMode::VideoAudio);
        assert_eq!(sort_of(&o.args()), "res:1080,vcodec:h264,acodec:aac");
        o.codec = CodecPreference::Compatibility;
        assert_eq!(
            sort_of(&o.args()),
            "vcodec:h264,res:1080,acodec:aac,channels:2"
        );
        o.codec = CodecPreference::Quality;
        o.max_height = None;
        assert_eq!(sort_of(&o.args()), "res");
    }

    #[test]
    fn webm_prefers_vp9_opus_and_ignores_compatibility() {
        let mut o = opts(DownloadMode::VideoAudio);
        o.container = Container::Webm;
        o.codec = CodecPreference::Compatibility;
        let args = o.args();
        assert_eq!(sort_of(&args), "res:1080,vcodec:vp9,acodec:opus");
        assert!(
            args.windows(2)
                .any(|w| w == ["--merge-output-format", "webm"])
        );
    }

    #[test]
    fn audio_only_extracts_stereo() {
        let o = opts(DownloadMode::AudioOnly);
        let args = o.args();
        assert_eq!(sort_of(&args), "channels:2,acodec:aac");
        assert!(args.windows(2).any(|w| w == ["--audio-format", "mp3"]));
        assert!(args.contains(&"ExtractAudio:-ac 2".to_owned()));
        assert_eq!(o.final_ext(), "mp3");
    }

    #[test]
    fn video_only_has_no_audio_and_remuxes() {
        let o = opts(DownloadMode::VideoOnly);
        let args = o.args();
        assert_eq!(args[1], "bv[height>0]/bv");
        assert_eq!(sort_of(&args), "res:1080,vcodec:h264");
        assert_eq!(o.final_ext(), "mp4");
    }
}
