//! Маскировка секретов (cookies, токены, пароли) перед записью в лог.

use std::sync::LazyLock;

use regex::Regex;

const MASK: &str = "***";

/// HTTP-заголовки с секретами: маскируется всё значение до конца строки.
static HEADER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)\b(cookie|set-cookie|authorization|proxy-authorization)(\s*:\s*)[^\r\n]+")
        .expect("valid regex")
});

/// Пары `ключ=значение` / `ключ: значение`, где ключ похож на секрет:
/// *token, *secret, password, *SID (cookies Google: SID, HSID, SAPISID, __Secure-3PSID…),
/// LOGIN_INFO, VISITOR_INFO1_LIVE, а также pot (PO token YouTube).
static KV_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b((?:[a-z0-9_-]*(?:token|secret|passw(?:or)?d|sid|login_info|visitor_info1_live))|pot)("?\s*[=:]\s*)("?)[^\s;&,"']+"#,
    )
    .expect("valid regex")
});

/// Возвращает строку, в которой значения секретов заменены на `***`.
pub fn redact(input: &str) -> String {
    let step1 = HEADER_RE.replace_all(input, format!("${{1}}${{2}}{MASK}"));
    KV_RE
        .replace_all(&step1, format!("${{1}}${{2}}${{3}}{MASK}"))
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn masks_cookie_header() {
        assert_eq!(
            redact("Cookie: SID=abc; HSID=def\nnext line"),
            "Cookie: ***\nnext line"
        );
    }

    #[test]
    fn masks_google_cookies_and_tokens() {
        let out = redact("__Secure-3PSID=AAA111 SAPISID=xyz access_token=secret123 pot=MlWq");
        assert!(!out.contains("AAA111"));
        assert!(!out.contains("xyz"));
        assert!(!out.contains("secret123"));
        assert!(!out.contains("MlWq"));
        assert!(out.contains("__Secure-3PSID=***"));
    }

    #[test]
    fn masks_json_like_values() {
        assert_eq!(
            redact(r#"{"password": "hunter2"}"#),
            r#"{"password": "***"}"#
        );
    }

    #[test]
    fn leaves_regular_text_untouched() {
        let s =
            "downloading https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123 to /home/u/Видео";
        assert_eq!(redact(s), s);
    }
}
