//! 启动时静默检查 GitHub 最新 Release；只做提示，不自动替换 exe。

use std::process::Command;

pub const RELEASE_API: &str =
    "https://api.github.com/repos/hhmdir123456789/MyNova/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/hhmdir123456789/MyNova/releases/latest";

/// 简单数字版本比较：0.6.5 > 0.6.4；预发布后缀忽略。
pub fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |value: &str| -> Vec<u64> {
        value
            .trim_start_matches('v')
            .split(&['-', '+'][..])
            .next()
            .unwrap_or("")
            .split('.')
            .filter_map(|part| part.parse::<u64>().ok())
            .collect()
    };
    let latest = parse(latest);
    let current = parse(current);
    for index in 0..latest.len().max(current.len()) {
        let left = latest.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

/// 用系统 `curl` 请求一次；没有 curl/网络失败时返回 None（不打扰用户）。
pub fn fetch_latest() -> Option<String> {
    let output = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "8",
            "-H",
            "User-Agent: MyNova-UpdateCheck",
            RELEASE_API,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let tag = value["tag_name"].as_str()?.trim().to_string();
    if tag.is_empty() {
        None
    } else {
        Some(tag)
    }
}

pub fn sha256_file(path: &std::path::Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let data = std::fs::read(path)?;
    Ok(format!("{:x}", Sha256::digest(&data)))
}

/// 校验下载包/安装包的 SHA-256；大小写不敏感，失败返回说明。
pub fn verify_sha256(path: &std::path::Path, expected: &str) -> Result<(), String> {
    let actual = sha256_file(path).map_err(|err| format!("读取失败: {err}"))?;
    if actual.eq_ignore_ascii_case(expected.trim()) {
        Ok(())
    } else {
        Err(format!("SHA-256 不匹配：期望 {expected}，实际 {actual}"))
    }
}

pub fn open_url(url: &str) {
    if cfg!(windows) {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    } else if cfg!(target_os = "macos") {
        let _ = Command::new("open").arg(url).spawn();
    } else {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

pub fn open_releases() {
    open_url(RELEASES_PAGE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_sha256_of_file() {
        let path = std::env::temp_dir().join(format!("mynova-sha-{}.txt", std::process::id()));
        std::fs::write(&path, b"hello").unwrap();
        let hash = sha256_file(&path).unwrap();
        assert!(verify_sha256(&path, &hash).is_ok());
        assert!(verify_sha256(&path, "00").is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.6.6", "0.6.5"));
        assert!(is_newer("0.7.0", "0.6.9"));
        assert!(!is_newer("0.6.5", "0.6.5"));
        assert!(!is_newer("0.6.4", "0.6.5"));
    }
}
