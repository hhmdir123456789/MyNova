//! 诊断信息脱敏：token/密钥、Bearer、用户目录、常见 API key。

use regex::Regex;

pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    let patterns = [
        (r"(?i)(api[_-]?key|token|secret|password)\s*[:=]\s*[^\s,;]+", "$1=***"),
        (r"(?i)bearer\s+[A-Za-z0-9._\-]+", "Bearer ***"),
        (r"sk-[A-Za-z0-9]{10,}", "sk-***"),
        (r"(?i)C:\\Users\\[^\\\s]+", r"C:\Users\<user>"),
        (r"(?i)/home/[^/\s]+", "/home/<user>"),
    ];
    for (pattern, replacement) in patterns {
        if let Ok(regex) = Regex::new(pattern) {
            out = regex.replace_all(&out, replacement).to_string();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_tokens_and_paths() {
        let text = "token=abc123\nAuthorization: Bearer xyz.abc\nkey sk-1234567890\nC:\\Users\\86545\\secret.txt";
        let out = redact(text);
        assert!(!out.contains("abc123"));
        assert!(!out.contains("xyz.abc"));
        assert!(!out.contains("sk-1234567890"));
        assert!(!out.contains("86545"));
        assert!(out.contains("<user>"));
    }
}
