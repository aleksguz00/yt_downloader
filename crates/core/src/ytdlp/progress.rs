//! Разбор машиночитаемого вывода yt-dlp во время скачивания.
//!
//! Аргументы `PROGRESS_ARGS` заставляют yt-dlp печатать строки с метками:
//! - stdout `[ytd:start] 160+140|["160","140"]|[4541422,10271496]|null` — из каких дорожек
//!   будет файл и их размеры (для общего прогресса, а не по каждой дорожке);
//! - stdout `[ytd:dl] {json}` — прогресс текущей дорожки;
//! - stderr `[ytd:pp] {json}` — этапы постобработки (склейка, конвертация);
//! - stdout `[ytd:file] "/путь/к/файлу"` — итоговый путь строкой JSON: yt-dlp кодирует
//!   не-ASCII символы как `\uXXXX`, и путь не портится, даже если Windows отдаёт вывод
//!   в кодировке системы (cp1251), а не в UTF-8.

use serde::Deserialize;

pub const PROGRESS_ARGS: &[&str] = &[
    "--newline",
    "--progress",
    "--progress-template",
    "download:[ytd:dl] %(progress)j",
    "--progress-template",
    "postprocess:[ytd:pp] %(progress)j",
    "--print",
    "before_dl:[ytd:start] %(format_id)s|%(requested_formats.:.format_id)j|%(requested_formats.:.filesize,filesize_approx)j|%(filesize,filesize_approx)j",
    "--print",
    "after_move:[ytd:file] %(filepath)j",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// Размеры дорожек (если известны), по порядку скачивания.
    Start {
        part_sizes: Vec<Option<u64>>,
    },
    Download(DownloadTick),
    /// Началась постобработка: Merger, VideoRemuxer, ExtractAudio…
    Postprocess {
        name: String,
    },
    File(String),
    Error(String),
    Other,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DownloadTick {
    pub status: String,
    pub filename: Option<String>,
    #[serde(default)]
    pub downloaded_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes_estimate: Option<f64>,
    #[serde(default)]
    pub speed: Option<f64>,
}

#[derive(Deserialize)]
struct PpTick {
    status: String,
    postprocessor: String,
}

pub fn parse_line(line: &str) -> Line {
    let line = line.trim_end();
    if let Some(rest) = line.strip_prefix("[ytd:dl] ") {
        return serde_json::from_str(rest).map_or(Line::Other, Line::Download);
    }
    if let Some(rest) = line.strip_prefix("[ytd:pp] ") {
        return match serde_json::from_str::<PpTick>(rest) {
            Ok(pp) if pp.status == "started" => Line::Postprocess {
                name: pp.postprocessor,
            },
            _ => Line::Other,
        };
    }
    if let Some(rest) = line.strip_prefix("[ytd:start] ") {
        return parse_start(rest);
    }
    if let Some(path) = line.strip_prefix("[ytd:file] ") {
        let path = path.trim_end();
        return Line::File(serde_json::from_str(path).unwrap_or_else(|_| path.to_owned()));
    }
    if let Some(msg) = line.strip_prefix("ERROR: ") {
        return Line::Error(msg.to_owned());
    }
    Line::Other
}

fn parse_start(rest: &str) -> Line {
    let fields: Vec<&str> = rest.split('|').collect();
    let sizes: Vec<Option<u64>> = fields
        .get(2)
        .and_then(|s| serde_json::from_str::<Vec<Option<f64>>>(s).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.map(|f| f as u64))
        .collect();
    if !sizes.is_empty() {
        return Line::Start { part_sizes: sizes };
    }
    // Один готовый формат (видео+аудио в одном файле).
    let single = fields
        .get(3)
        .and_then(|s| serde_json::from_str::<Option<f64>>(s).ok())
        .flatten()
        .map(|f| f as u64);
    Line::Start {
        part_sizes: vec![single],
    }
}

/// Сводит прогресс нескольких дорожек в один общий.
#[derive(Debug, Default)]
pub struct Tracker {
    part_sizes: Vec<Option<u64>>,
    /// Имена файлов дорожек в порядке появления.
    parts_seen: Vec<String>,
    /// Сколько байт в уже завершённых дорожках.
    finished_bytes: u64,
    current_done: u64,
    current_total: Option<u64>,
    pub speed: Option<f64>,
}

impl Tracker {
    pub fn on_start(&mut self, part_sizes: Vec<Option<u64>>) {
        self.part_sizes = part_sizes;
    }

    pub fn on_tick(&mut self, t: &DownloadTick) {
        let name = t.filename.clone().unwrap_or_default();
        if self.parts_seen.last() != Some(&name) {
            if !self.parts_seen.is_empty() {
                self.finished_bytes += self.current_total.unwrap_or(self.current_done);
            }
            self.parts_seen.push(name);
            self.current_done = 0;
        }
        self.current_done = t.downloaded_bytes.unwrap_or(self.current_done);
        self.current_total = t.total_bytes.or(t.total_bytes_estimate.map(|f| f as u64));
        self.speed = t.speed.filter(|s| *s > 0.0);
    }

    pub fn downloaded(&self) -> u64 {
        self.finished_bytes + self.current_done
    }

    /// Общий размер, если известны размеры всех дорожек.
    pub fn total(&self) -> Option<u64> {
        let index = self.parts_seen.len().saturating_sub(1);
        let mut sum = 0u64;
        let parts = self.part_sizes.len().max(self.parts_seen.len()).max(1);
        for i in 0..parts {
            let size = if i == index {
                self.current_total
                    .or(self.part_sizes.get(i).copied().flatten())
            } else {
                self.part_sizes.get(i).copied().flatten()
            };
            sum += size?;
        }
        Some(sum.max(self.downloaded()))
    }

    pub fn eta(&self) -> Option<u64> {
        let remaining = self.total()?.saturating_sub(self.downloaded());
        self.speed.map(|s| (remaining as f64 / s).round() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(file: &str, done: u64, total: u64) -> DownloadTick {
        DownloadTick {
            status: "downloading".into(),
            filename: Some(file.into()),
            downloaded_bytes: Some(done),
            total_bytes: Some(total),
            total_bytes_estimate: None,
            speed: Some(1000.0),
        }
    }

    #[test]
    fn parses_real_lines() {
        // Строки из реального запуска yt-dlp 2026.12.06.
        assert_eq!(
            parse_line(r#"[ytd:start] 160+140|["160", "140"]|[4541422, 10271496]|null"#),
            Line::Start {
                part_sizes: vec![Some(4541422), Some(10271496)]
            }
        );
        assert_eq!(
            parse_line("[ytd:start] 18|NA|[]|30076497.0"),
            Line::Start {
                part_sizes: vec![Some(30076497)]
            }
        );
        let dl = parse_line(
            r#"[ytd:dl] {"status": "downloading", "downloaded_bytes": 1024, "total_bytes": 4541422, "filename": "dl/BBB.f160.mp4", "eta": 6, "speed": 717142.6441809986, "_percent": 0.02}"#,
        );
        assert!(
            matches!(dl, Line::Download(t) if t.downloaded_bytes == Some(1024) && t.total_bytes == Some(4541422))
        );
        assert_eq!(
            parse_line(r#"[ytd:pp] {"status": "started", "postprocessor": "Merger"}"#),
            Line::Postprocess {
                name: "Merger".into()
            }
        );
        assert_eq!(
            parse_line(r#"[ytd:pp] {"status": "finished", "postprocessor": "Merger"}"#),
            Line::Other
        );
        assert_eq!(
            parse_line(r#"[ytd:file] "/tmp/dl/BBB.mp4""#),
            Line::File("/tmp/dl/BBB.mp4".into())
        );
        // Как печатает yt-dlp: кириллица экранирована, обратные слеши Windows — тоже.
        assert_eq!(
            // `\r` в конце — перевод строки Windows.
            parse_line(concat!(
                r#"[ytd:file] "C:\\\u0417\u0430\u0433\u0440\u0443\u0437\u043a\u0438\\\u0422\u0435\u0441\u0442.mp4""#,
                "\r"
            )),
            Line::File(r"C:\Загрузки\Тест.mp4".into())
        );
        assert_eq!(
            parse_line("ERROR: [youtube] x: This video is unavailable"),
            Line::Error("[youtube] x: This video is unavailable".into())
        );
    }

    #[test]
    fn tracker_combines_parts() {
        let mut t = Tracker::default();
        t.on_start(vec![Some(400), Some(100)]);
        t.on_tick(&tick("v.f1.mp4", 200, 400));
        assert_eq!((t.downloaded(), t.total()), (200, Some(500)));
        t.on_tick(&tick("v.f1.mp4", 400, 400));
        t.on_tick(&tick("v.f2.m4a", 50, 100));
        assert_eq!((t.downloaded(), t.total()), (450, Some(500)));
        assert_eq!(t.eta(), Some(0)); // 50 байт при 1000 Б/с
    }

    #[test]
    fn tracker_without_sizes_has_no_total() {
        let mut t = Tracker::default();
        t.on_start(vec![None, None]);
        t.on_tick(&tick("v.f1.mp4", 10, 0));
        t.current_total = None;
        assert_eq!(t.total(), None);
        assert_eq!(t.downloaded(), 10);
    }
}
