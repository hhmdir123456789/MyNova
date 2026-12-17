//! 最小 LLM provider：OpenAI 兼容 `/chat/completions`，通过系统 curl 发请求。
//! 只做“解释/问答”，不注册工具、不自动写文件。

use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct Config {
    pub url: String,
    pub key: String,
    pub model: String,
}

impl Config {
    /// `MYNOVA_LLM_URL` / `MYNOVA_LLM_KEY` / `MYNOVA_LLM_MODEL`。
    pub fn from_env() -> Option<Self> {
        let url = std::env::var("MYNOVA_LLM_URL").ok()?;
        let key = std::env::var("MYNOVA_LLM_KEY").ok()?;
        let model = std::env::var("MYNOVA_LLM_MODEL")
            .unwrap_or_else(|_| "gpt-4o-mini".to_string());
        if url.trim().is_empty() || key.trim().is_empty() {
            return None;
        }
        Some(Self {
            url: url.trim().to_string(),
            key: key.trim().to_string(),
            model: model.trim().to_string(),
        })
    }
}

pub fn request_body(model: &str, system: &str, user: &str) -> String {
    serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ]
    })
    .to_string()
}

pub fn parse_response(text: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("LLM 响应不是 JSON: {err}"))?;
    if let Some(error) = value["error"]["message"].as_str() {
        return Err(format!("LLM 错误: {error}"));
    }
    value["choices"][0]["message"]["content"]
        .as_str()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "LLM 响应没有 content".to_string())
}

/// 清理模型输出：去掉 markdown 代码围栏，只保留完整 HTML 文档。
pub fn clean_html(text: &str) -> String {
    let mut out = text.trim().to_string();
    if let Some(rest) = out.strip_prefix("```html") {
        out = rest.trim_start().to_string();
    } else if let Some(rest) = out.strip_prefix("```") {
        out = rest.trim_start().to_string();
    }
    if let Some(rest) = out.strip_suffix("```") {
        out = rest.trim_end().to_string();
    }
    let lower = out.to_lowercase();
    if let Some(start) = lower.find("<!doctype html").or_else(|| lower.find("<html")) {
        out = out[start..].to_string();
    }
    if let Some(end) = out.to_lowercase().rfind("</html>") {
        out = out[..end + "</html>".len()].to_string();
    }
    out.trim().to_string()
}

pub fn generation_system_prompt() -> &'static str {
    "你是 MyNova 的应用生成器。根据用户需求生成一个完整、可直接打开的单文件 HTML 应用。\
要求：只输出 HTML 源码，不要 markdown 围栏，不要解释；使用原生 HTML/CSS/JS，不引用外部 CDN；\
界面适配手机和桌面；数据用 localStorage 保存；表单要有校验；不要调用网络接口。"
}

/// 同步请求；调用方应放在 worker thread。
pub fn ask(config: &Config, system: &str, user: &str) -> Result<String, String> {
    if user.chars().count() > 12_000 {
        return Err("输入超过 12000 字符上限".to_string());
    }
    let body = request_body(&config.model, system, user);
    let mut child = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "60",
            "-H",
            "Content-Type: application/json",
            "-H",
            &format!("Authorization: Bearer {}", config.key),
            "--data-binary",
            "@-",
            &config.url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("无法启动 curl: {err}"))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(body.as_bytes())
            .map_err(|err| format!("写入请求失败: {err}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| format!("LLM 请求失败: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "LLM 请求失败（{}）：{}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    parse_response(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_markdown_fences_and_extracts_html() {
        let raw = "```html\n<!DOCTYPE html>\n<html><body>ok</body></html>\n```";
        assert_eq!(clean_html(raw), "<!DOCTYPE html>\n<html><body>ok</body></html>");
        let raw = "说明文字\n<html><body>x</body></html>\n尾注";
        assert_eq!(clean_html(raw), "<html><body>x</body></html>");
    }

    #[test]
    fn request_contains_model_and_messages() {
        let body = request_body("m", "system", "user");
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["model"], "m");
        assert_eq!(value["messages"][0]["content"], "system");
        assert_eq!(value["messages"][1]["content"], "user");
    }

    #[test]
    fn parses_content_and_errors() {
        let text = r#"{"choices":[{"message":{"content":" hello "}}]}"#;
        assert_eq!(parse_response(text).unwrap(), "hello");
        assert!(parse_response(r#"{"error":{"message":"bad key"}}"#).is_err());
        assert!(parse_response("not json").is_err());
    }
}
