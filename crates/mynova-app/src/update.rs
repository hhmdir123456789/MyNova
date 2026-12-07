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

/// 生产更新公钥（Ed25519，32 字节 hex）。私钥应只存在于发布 CI secret。
pub const UPDATE_PUBKEY_HEX: &str =
    "4b89020ba973a521d29c8942899ffcc6ebdbe50da98403818f52de9d4bcdc0d6";

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).ok())
        .collect()
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn verify_with(pubkey_hex: &str, payload: &[u8], sig_hex: &str) -> Result<(), String> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let key_bytes = decode_hex(pubkey_hex).ok_or("公钥 hex 无效")?;
    let key_bytes: [u8; 32] = key_bytes.try_into().map_err(|_| "公钥长度不是 32 字节")?;
    let key = VerifyingKey::from_bytes(&key_bytes).map_err(|err| format!("公钥无效: {err}"))?;
    let sig_bytes = decode_hex(sig_hex).ok_or("签名 hex 无效")?;
    let sig_bytes: [u8; 64] = sig_bytes.try_into().map_err(|_| "签名长度不是 64 字节")?;
    key.verify_strict(payload, &Signature::from_bytes(&sig_bytes))
        .map_err(|err| format!("签名无效: {err}"))
}

pub fn sign_manifest(payload: &[u8], private_hex: &str) -> Result<String, String> {
    use ed25519_dalek::{Signer, SigningKey};
    let seed = decode_hex(private_hex).ok_or("私钥 hex 无效")?;
    let seed: [u8; 32] = seed.try_into().map_err(|_| "私钥长度不是 32 字节")?;
    let key = SigningKey::from_bytes(&seed);
    Ok(encode_hex(&key.sign(payload).to_bytes()))
}

pub fn verify_manifest(payload: &[u8], sig_hex: &str) -> Result<(), String> {
    verify_with(UPDATE_PUBKEY_HEX, payload, sig_hex)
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
    fn ed25519_manifest_roundtrip() {
        use ed25519_dalek::{Signer, SigningKey};
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let payload = b"version=0.7.2\nsha256=abc\n";
        let sig = key.sign(payload).to_bytes();
        let pubkey = key.verifying_key().to_bytes();
        assert!(verify_with(&encode_hex(&pubkey), payload, &encode_hex(&sig)).is_ok());
        assert!(verify_with(&encode_hex(&pubkey), b"tampered", &encode_hex(&sig)).is_err());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.6.6", "0.6.5"));
        assert!(is_newer("0.7.0", "0.6.9"));
        assert!(!is_newer("0.6.5", "0.6.5"));
        assert!(!is_newer("0.6.4", "0.6.5"));
    }
}
