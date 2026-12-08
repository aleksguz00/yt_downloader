//! Версии инструментов: сравнение и разбор вывода `--version`.

use super::Tool;

/// Числовые части версии: "2026.12.07.232651" → [2026, 12, 7, 232651], "v2.9.8" → [2, 9, 8].
fn parts(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// `candidate` новее `current`? Ночные сборки yt-dlp («дата.время») корректно
/// сравниваются со стабильными («дата»).
pub fn is_newer(candidate: &str, current: &str) -> bool {
    parts(candidate) > parts(current)
}

/// Аргументы, которыми инструмент печатает свою версию.
pub fn version_args(tool: Tool) -> &'static [&'static str] {
    match tool {
        Tool::YtDlp | Tool::Deno => &["--version"],
        Tool::Ffmpeg => &["-version"],
    }
}

/// Достаёт версию из вывода `--version` / `-version`.
pub fn parse_probe(tool: Tool, stdout: &str) -> Option<String> {
    let first = stdout.lines().find(|l| !l.trim().is_empty())?.trim();
    let word = match tool {
        // "2026.12.06"
        Tool::YtDlp => Some(first),
        // "deno 2.9.8 (stable, release, x86_64-unknown-linux-gnu)"
        Tool::Deno => first.split_whitespace().nth(1),
        // "ffmpeg version 7.1.1 Copyright (c) …" / "ffmpeg version N-121983-g… Copyright …"
        Tool::Ffmpeg => first.split_whitespace().nth(2),
    }?;
    Some(word.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("2026.12.06", "2026.11.30"));
        assert!(is_newer("2026.12.07.232651", "2026.12.06"));
        assert!(!is_newer("2026.12.06", "2026.12.07.232651"));
        assert!(!is_newer("2026.12.06", "2026.12.06"));
        assert!(is_newer("v2.10.0", "2.9.8"));
    }

    #[test]
    fn parses_probe_output() {
        assert_eq!(
            parse_probe(Tool::YtDlp, "2026.12.06\n").as_deref(),
            Some("2026.12.06")
        );
        assert_eq!(
            parse_probe(
                Tool::Deno,
                "deno 2.9.8 (stable, release, x86_64-unknown-linux-gnu)\nv8 14.0\n"
            )
            .as_deref(),
            Some("2.9.8")
        );
        assert_eq!(
            parse_probe(
                Tool::Ffmpeg,
                "ffmpeg version 7.1.1 Copyright (c) 2000-2025\nbuilt with gcc"
            )
            .as_deref(),
            Some("7.1.1")
        );
        assert_eq!(parse_probe(Tool::Deno, ""), None);
    }
}
