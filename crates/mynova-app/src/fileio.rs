//! 文件读写：编码检测、换行保留、原子保存、外部修改检测。

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

use anyhow::{bail, Context, Result};
use mynova_core::{LineEnding, TextEncoding};

pub const MAX_FILE_SIZE: u64 = 20 * 1024 * 1024;

pub struct LoadedFile {
    pub text: String,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub modified: Option<SystemTime>,
}

pub fn encoding_label(encoding: TextEncoding) -> &'static str {
    match encoding {
        TextEncoding::Utf8 => "UTF-8",
        TextEncoding::Utf8Bom => "UTF-8 BOM",
        TextEncoding::Utf16Le => "UTF-16 LE",
        TextEncoding::Utf16Be => "UTF-16 BE",
        TextEncoding::Gbk => "GBK",
    }
}

pub fn line_ending_label(line_ending: LineEnding) -> &'static str {
    match line_ending {
        LineEnding::Lf => "LF",
        LineEnding::Crlf => "CRLF",
    }
}

pub fn read_file(path: &Path) -> Result<LoadedFile> {
    let metadata = fs::metadata(path).context("读取文件信息失败")?;
    if metadata.len() > MAX_FILE_SIZE {
        bail!(
            "文件过大（{} MB），上限 {} MB",
            metadata.len() / 1024 / 1024,
            MAX_FILE_SIZE / 1024 / 1024
        );
    }
    let bytes = fs::read(path).context("读取文件失败")?;
    if is_binary(&bytes) {
        bail!("看起来是二进制文件，未打开");
    }
    let (text, encoding) = decode(&bytes);
    let line_ending = detect_line_ending(&text);
    let text = if line_ending == LineEnding::Crlf {
        text.replace("\r\n", "\n")
    } else {
        text
    };
    Ok(LoadedFile {
        text,
        encoding,
        line_ending,
        modified: metadata.modified().ok(),
    })
}

pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|byte| *byte == 0)
}

pub fn detect_line_ending(text: &str) -> LineEnding {
    if text.contains("\r\n") {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

pub fn decode(bytes: &[u8]) -> (String, TextEncoding) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (
            String::from_utf8_lossy(rest).to_string(),
            TextEncoding::Utf8Bom,
        );
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (text, _, _) = encoding_rs::UTF_16LE.decode(rest);
        return (text.to_string(), TextEncoding::Utf16Le);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (text, _, _) = encoding_rs::UTF_16BE.decode(rest);
        return (text.to_string(), TextEncoding::Utf16Be);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), TextEncoding::Utf8),
        Err(_) => {
            let (text, _, _) = encoding_rs::GBK.decode(bytes);
            (text.to_string(), TextEncoding::Gbk)
        }
    }
}

/// 按指定编码重新读取（用于手动切换编码）。
pub fn read_file_as(path: &Path, encoding: TextEncoding) -> Result<LoadedFile> {
    let metadata = fs::metadata(path).context("读取文件信息失败")?;
    if metadata.len() > MAX_FILE_SIZE {
        bail!(
            "文件过大（{} MB），上限 {} MB",
            metadata.len() / 1024 / 1024,
            MAX_FILE_SIZE / 1024 / 1024
        );
    }
    let bytes = fs::read(path).context("读取文件失败")?;
    if is_binary(&bytes) {
        bail!("看起来是二进制文件，未打开");
    }
    let text = match encoding {
        TextEncoding::Utf8 => String::from_utf8_lossy(&bytes).to_string(),
        TextEncoding::Utf8Bom => {
            let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            String::from_utf8_lossy(rest).to_string()
        }
        TextEncoding::Utf16Le => {
            let rest = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(&bytes);
            encoding_rs::UTF_16LE.decode(rest).0.to_string()
        }
        TextEncoding::Utf16Be => {
            let rest = bytes.strip_prefix(&[0xFE, 0xFF]).unwrap_or(&bytes);
            encoding_rs::UTF_16BE.decode(rest).0.to_string()
        }
        TextEncoding::Gbk => encoding_rs::GBK.decode(&bytes).0.to_string(),
    };
    let line_ending = detect_line_ending(&text);
    let text = if line_ending == LineEnding::Crlf {
        text.replace("\r\n", "\n")
    } else {
        text
    };
    Ok(LoadedFile {
        text,
        encoding,
        line_ending,
        modified: metadata.modified().ok(),
    })
}

pub fn encode(text: &str, encoding: TextEncoding, line_ending: LineEnding) -> Vec<u8> {
    let text = if line_ending == LineEnding::Crlf {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    };
    match encoding {
        TextEncoding::Utf8 => text.into_bytes(),
        TextEncoding::Utf8Bom => {
            let mut out = vec![0xEF, 0xBB, 0xBF];
            out.extend_from_slice(text.as_bytes());
            out
        }
        TextEncoding::Utf16Le => {
            let mut out = vec![0xFF, 0xFE];
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out
        }
        TextEncoding::Utf16Be => {
            let mut out = vec![0xFE, 0xFF];
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            out
        }
        TextEncoding::Gbk => {
            let (bytes, _, _) = encoding_rs::GBK.encode(&text);
            bytes.into_owned()
        }
    }
}

/// 原子保存：同目录临时文件 → fsync → rename；保存前检查外部修改。
pub fn write_file(
    path: &Path,
    text: &str,
    encoding: TextEncoding,
    line_ending: LineEnding,
    expected_modified: Option<SystemTime>,
) -> Result<SystemTime> {
    if let (Some(expected), Ok(metadata)) = (expected_modified, fs::metadata(path)) {
        if let Ok(current) = metadata.modified() {
            if current != expected {
                bail!("文件已被外部修改，未保存（请重新打开或另存为）");
            }
        }
    }
    let bytes = encode(text, encoding, line_ending);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "mynova".to_string());
    let temp = parent.join(format!(".{name}.mynova-{}.tmp", std::process::id()));
    {
        let mut file = fs::File::create(&temp).context("创建临时文件失败")?;
        file.write_all(&bytes).context("写入临时文件失败")?;
        file.sync_all().context("同步临时文件失败")?;
    }
    if let Ok(metadata) = fs::metadata(path) {
        let _ = fs::set_permissions(&temp, metadata.permissions());
    }
    if let Err(err) = fs::rename(&temp, path) {
        // 某些文件系统 rename 不能覆盖：退化为复制后再删临时文件
        fs::copy(&temp, path).with_context(|| format!("替换文件失败: {err}"))?;
        let _ = fs::remove_file(&temp);
    }
    Ok(fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or_else(|_| SystemTime::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_file_as_forces_gbk_and_utf16() {
        let dir = std::env::temp_dir().join(format!("mynova-fileio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let gbk_path = dir.join("gbk.txt");
        let (bytes, _, _) = encoding_rs::GBK.encode("中文");
        std::fs::write(&gbk_path, bytes.as_ref()).unwrap();
        let loaded = read_file_as(&gbk_path, TextEncoding::Gbk).unwrap();
        assert_eq!(loaded.text, "中文");
        assert_eq!(loaded.encoding, TextEncoding::Gbk);

        let utf16_path = dir.join("u16.txt");
        std::fs::write(&utf16_path, encode("你好", TextEncoding::Utf16Le, LineEnding::Lf)).unwrap();
        let loaded = read_file_as(&utf16_path, TextEncoding::Utf16Le).unwrap();
        assert_eq!(loaded.text, "你好");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decodes_bom_and_utf16() {
        let (text, encoding) = decode(&[0xEF, 0xBB, 0xBF, b'h', b'i']);
        assert_eq!(text, "hi");
        assert_eq!(encoding, TextEncoding::Utf8Bom);

        let bytes = encode("中文", TextEncoding::Utf16Le, LineEnding::Lf);
        let (text, encoding) = decode(&bytes);
        assert_eq!(text, "中文");
        assert_eq!(encoding, TextEncoding::Utf16Le);
    }

    #[test]
    fn decodes_gbk() {
        let (bytes, _, _) = encoding_rs::GBK.encode("中文");
        let (text, encoding) = decode(&bytes);
        assert_eq!(text, "中文");
        assert_eq!(encoding, TextEncoding::Gbk);
    }

    #[test]
    fn roundtrip_encodings_and_line_endings() {
        for encoding in [
            TextEncoding::Utf8,
            TextEncoding::Utf8Bom,
            TextEncoding::Utf16Le,
            TextEncoding::Utf16Be,
            TextEncoding::Gbk,
        ] {
            for ending in [LineEnding::Lf, LineEnding::Crlf] {
                let bytes = encode("a\n中文", encoding, ending);
                let (decoded, detected) = decode(&bytes);
                assert_eq!(detected, encoding);
                let expected = if ending == LineEnding::Crlf {
                    "a\r\n中文"
                } else {
                    "a\n中文"
                };
                assert_eq!(decoded, expected, "encoding {encoding:?} ending {ending:?}");
                assert_eq!(detect_line_ending(&decoded), ending);
            }
        }
    }

    #[test]
    fn detects_binary() {
        assert!(is_binary(b"abc\0def"));
        assert!(!is_binary("中文文本".as_bytes()));
    }

    #[test]
    fn atomic_write_roundtrip_and_mtime_check() {
        let dir = std::env::temp_dir().join(format!("mynova-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        let mtime = write_file(&path, "hello\n", TextEncoding::Utf8, LineEnding::Crlf, None).unwrap();
        let loaded = read_file(&path).unwrap();
        assert_eq!(loaded.text, "hello\n");
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        let err = write_file(
            &path,
            "changed",
            TextEncoding::Utf8,
            LineEnding::Lf,
            Some(mtime - std::time::Duration::from_secs(5)),
        );
        assert!(err.is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
