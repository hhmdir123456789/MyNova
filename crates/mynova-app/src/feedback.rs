//! 反馈打包：把 audit/timeline/环境信息写成一个最小 ZIP（stored，无压缩），
//! 然后由 GUI 打开 GitHub Issues 页面让用户上传。

use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

struct Entry {
    name: String,
    data: Vec<u8>,
}

fn push_entry(entries: &mut Vec<Entry>, name: &str, data: Vec<u8>) {
    if !data.is_empty() {
        entries.push(Entry {
            name: name.replace('\\', "/"),
            data,
        });
    }
}

fn write_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_zip(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for entry in entries {
        let offset = out.len() as u32;
        let crc = crc32(&entry.data);
        let size = entry.data.len() as u32;
        write_u32(&mut out, 0x0403_4B50);
        write_u16(&mut out, 20);
        write_u16(&mut out, 0);
        write_u16(&mut out, 0);
        write_u16(&mut out, 0);
        write_u16(&mut out, 0);
        write_u32(&mut out, crc);
        write_u32(&mut out, size);
        write_u32(&mut out, size);
        write_u16(&mut out, entry.name.len() as u16);
        write_u16(&mut out, 0);
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&entry.data);

        write_u32(&mut central, 0x0201_4B50);
        write_u16(&mut central, 20);
        write_u16(&mut central, 20);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u32(&mut central, crc);
        write_u32(&mut central, size);
        write_u32(&mut central, size);
        write_u16(&mut central, entry.name.len() as u16);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u32(&mut central, 0);
        write_u32(&mut central, offset);
        central.extend_from_slice(entry.name.as_bytes());
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    write_u32(&mut out, 0x0605_4B50);
    write_u16(&mut out, 0);
    write_u16(&mut out, 0);
    write_u16(&mut out, entries.len() as u16);
    write_u16(&mut out, entries.len() as u16);
    write_u32(&mut out, central.len() as u32);
    write_u32(&mut out, central_offset);
    write_u16(&mut out, 0);
    out
}

pub const ISSUE_URL: &str = "https://github.com/hhmdir123456789/MyNova/issues/new";

/// 把当前项目根下的诊断信息打包到 `.mynova/feedback/feedback-<secs>.zip`。
pub fn bundle(root: &Path) -> io::Result<PathBuf> {
    let mut entries = Vec::new();
    for name in [
        ".mynova/audit.log",
        ".mynova/debug/timeline.json",
        ".mynova/agent/agents.json",
        ".mynova/agent/locks.json",
    ] {
        if let Ok(data) = std::fs::read(root.join(name)) {
            let text = String::from_utf8_lossy(&data);
            push_entry(
                &mut entries,
                name,
                crate::redact::redact(&text).into_bytes(),
            );
        }
    }
    let env = format!(
        "version={}\nos={}\narch={}\nroot={}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        crate::redact::redact(&root.display().to_string())
    );
    push_entry(&mut entries, "environment.txt", env.into_bytes());
    push_entry(
        &mut entries,
        "README.txt",
        b"MyNova diagnostics bundle\nUpload to https://github.com/hhmdir123456789/MyNova/issues/new\n"
            .to_vec(),
    );
    let dir = root.join(".mynova").join("feedback");
    std::fs::create_dir_all(&dir)?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("feedback-{secs}.zip"));
    let mut file = std::fs::File::create(&path)?;
    file.write_all(&write_zip(&entries))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mynova-feedback-{nanos}"));
        std::fs::create_dir_all(dir.join(".mynova")).unwrap();
        dir
    }

    #[test]
    fn bundle_writes_zip_with_environment() {
        let root = temp_root();
        std::fs::write(root.join(".mynova/audit.log"), b"{\"event\":\"x\"}\n").unwrap();
        let path = bundle(&root).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert_eq!(&data[0..4], b"PK\x03\x04");
        assert!(data.windows(15).any(|window| window == b"environment.txt"));
        assert!(data.windows(9).any(|window| window == b"audit.log"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_project_still_gets_readme() {
        let root = temp_root();
        let path = bundle(&root).unwrap();
        let data = std::fs::read(path).unwrap();
        assert!(data.windows(10).any(|window| window == b"README.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
