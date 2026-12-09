//! Имена файлов: безопасные для Linux и Windows, без конфликтов (DL-5, DL-7),
//! шаблоны имён для плейлистов (PL-4).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Лимит длины имени без расширения, в байтах UTF-8. Файловые системы ограничивают
/// имя 255 байтами; кириллица — 2 байта на символ, плюс запас на « (12)» и расширение.
const MAX_NAME_BYTES: usize = 200;
const FALLBACK_NAME: &str = "video";

/// Делает из названия видео допустимое имя файла для Windows и Linux.
/// Запрещённые в Windows символы заменяются на похожие допустимые,
/// управляющие символы удаляются, зарезервированные имена (CON, NUL…) обходятся.
pub fn sanitize_file_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        let replacement = match c {
            '/' | '\\' | '|' => Some('-'),
            ':' => Some('-'),
            '"' => Some('\''),
            '<' => Some('('),
            '>' => Some(')'),
            '?' | '*' => None,
            c if c.is_control() => Some(' '),
            c => Some(c),
        };
        if let Some(r) = replacement {
            out.push(r);
        }
    }
    // Схлопнуть пробелы; убрать точки и пробелы по краям (Windows не любит их в конце).
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name = collapsed
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_owned();
    truncate_bytes(&mut name, MAX_NAME_BYTES);
    let name = name.trim_end_matches(['.', ' ']).to_owned();

    if name.is_empty() {
        return FALLBACK_NAME.to_owned();
    }
    if is_reserved_windows_name(&name) {
        return format!("{name}_");
    }
    name
}

fn truncate_bytes(s: &mut String, max: usize) {
    if s.len() <= max {
        return;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
}

fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}

/// Свободный путь `dir/base.ext`; если занят (на диске или другой загрузкой из
/// `reserved`) — `base (1).ext`, `base (2).ext`…
pub fn unique_path(dir: &Path, base: &str, ext: &str, reserved: &HashSet<PathBuf>) -> PathBuf {
    let taken = |p: &Path| p.exists() || reserved.contains(p);
    let first = dir.join(format!("{base}.{ext}"));
    if !taken(&first) {
        return first;
    }
    (1..)
        .map(|n| dir.join(format!("{base} ({n}).{ext}")))
        .find(|p| !taken(p))
        .expect("infinite iterator")
}

/// Имя файла видео из плейлиста по шаблону (PL-4). Переменные: `{n}` — номер по порядку
/// **после** сортировки, `{title}`, `{channel}`, `{date}` (ГГГГ-ММ-ДД), `{id}`, `{playlist}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NameTemplate {
    pub template: String,
    pub number: u32,
    /// Цифр в номере (ведущие нули): 3 → `007`; 0 или 1 — без нулей.
    pub width: u8,
    pub playlist: String,
    pub channel: Option<String>,
    pub video_id: Option<String>,
    /// Точная дата публикации `ГГГГ-ММ-ДД`. В составе плейлиста её нет — очередь узнаёт
    /// её перед скачиванием, если шаблон её использует.
    pub upload_date: Option<String>,
}

impl NameTemplate {
    pub fn uses_date(&self) -> bool {
        self.template.contains("{date}")
    }

    /// Имя без расширения, ещё не санитизированное. Неизвестная переменная остаётся как есть;
    /// `{date}` без даты — тоже (так её видно в предпросмотре).
    pub fn render(&self, title: &str) -> String {
        let template = if self.template.trim().is_empty() {
            "{title}"
        } else {
            &self.template
        };
        let width = usize::from(self.width);
        let mut out = String::with_capacity(template.len() + title.len());
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let tail = &rest[start..];
            let Some(end) = tail.find('}') else {
                out.push_str(tail);
                rest = "";
                break;
            };
            let var = &tail[1..end];
            let value = match var {
                "n" => Some(format!("{:0width$}", self.number)),
                "title" => Some(title.to_owned()),
                "channel" => Some(self.channel.clone().unwrap_or_default()),
                "date" => self.upload_date.clone(),
                "id" => Some(self.video_id.clone().unwrap_or_default()),
                "playlist" => Some(self.playlist.clone()),
                _ => None,
            };
            out.push_str(value.as_deref().unwrap_or(&tail[..=end]));
            rest = &tail[end + 1..];
        }
        out.push_str(rest);
        out
    }

    /// Готовое безопасное имя файла без расширения.
    pub fn file_name(&self, title: &str) -> String {
        sanitize_file_name(&self.render(title))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_forbidden_characters() {
        assert_eq!(
            sanitize_file_name("AC/DC: Live? <2024> \"Best\" *edition*"),
            "AC-DC- Live (2024) 'Best' edition"
        );
        assert_eq!(sanitize_file_name("a\\b|c"), "a-b-c");
    }

    #[test]
    fn trims_dots_spaces_and_control_chars() {
        assert_eq!(sanitize_file_name("  ...title...  "), "title");
        assert_eq!(sanitize_file_name("line1\nline2\ttab"), "line1 line2 tab");
    }

    #[test]
    fn keeps_unicode() {
        assert_eq!(sanitize_file_name("Привет, мир! 🎵"), "Привет, мир! 🎵");
    }

    #[test]
    fn empty_and_reserved_names() {
        assert_eq!(sanitize_file_name(""), "video");
        assert_eq!(sanitize_file_name("???"), "video");
        assert_eq!(sanitize_file_name("con"), "con_");
        assert_eq!(sanitize_file_name("COM1"), "COM1_");
        assert_eq!(sanitize_file_name("Console"), "Console");
    }

    #[test]
    fn truncates_long_names_on_char_boundary() {
        let long = "я".repeat(300);
        let s = sanitize_file_name(&long);
        assert!(s.len() <= MAX_NAME_BYTES);
        assert!(s.chars().all(|c| c == 'я'));
    }

    #[test]
    fn unique_path_skips_existing_and_reserved() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut reserved = HashSet::new();
        assert_eq!(unique_path(d, "v", "mp4", &reserved), d.join("v.mp4"));

        std::fs::write(d.join("v.mp4"), b"").unwrap();
        assert_eq!(unique_path(d, "v", "mp4", &reserved), d.join("v (1).mp4"));

        reserved.insert(d.join("v (1).mp4"));
        assert_eq!(unique_path(d, "v", "mp4", &reserved), d.join("v (2).mp4"));
    }

    fn template(t: &str) -> NameTemplate {
        NameTemplate {
            template: t.into(),
            number: 7,
            width: 2,
            playlist: "Курс: Rust".into(),
            channel: Some("Канал".into()),
            video_id: Some("abc".into()),
            upload_date: None,
        }
    }

    #[test]
    fn renders_template_variables() {
        assert_eq!(template("{n} - {title}").render("Урок"), "07 - Урок");
        assert_eq!(
            template("{playlist} [{id}] {channel}").render("x"),
            "Курс: Rust [abc] Канал"
        );
        let mut t = template("{n}");
        t.width = 0;
        assert_eq!(t.render("x"), "7");
        t.width = 3;
        assert_eq!(t.render("x"), "007");
        // Пустой шаблон — название; неизвестные и незакрытые скобки — как есть.
        assert_eq!(template("  ").render("Урок"), "Урок");
        assert_eq!(template("{x} {title} {").render("Урок"), "{x} Урок {");
    }

    #[test]
    fn date_is_kept_until_known_and_names_are_sanitized() {
        let mut t = template("{date} {title}");
        assert!(t.uses_date());
        assert_eq!(t.render("a"), "{date} a");
        t.upload_date = Some("2012-12-28".into());
        assert_eq!(t.render("a"), "2012-12-28 a");
        // Двоеточие из названия плейлиста недопустимо в Windows.
        assert_eq!(template("{playlist}/{n}").file_name("x"), "Курс- Rust-07");
    }
}
