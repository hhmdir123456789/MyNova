//! 崩溃恢复：把未保存内容备份到用户目录，启动时可枚举。
//!
//! 备份键由原文件路径（或未命名标签名）哈希得到；写入是"临时文件 + rename"，
//! 避免备份本身写坏。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    if let Ok(custom) = std::env::var("MYNOVA_BACKUP_DIR") {
        return PathBuf::from(custom);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MyNova").join("backup")
}

fn key(original: Option<&Path>, name: &str) -> String {
    let mut hasher = DefaultHasher::new();
    match original {
        Some(path) => path.to_string_lossy().hash(&mut hasher),
        None => name.hash(&mut hasher),
    }
    format!("{:016x}", hasher.finish())
}

/// 写入备份，返回备份文件路径。
pub fn write(original: Option<&Path>, name: &str, content: &str) -> std::io::Result<PathBuf> {
    let dir = dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.bak", key(original, name)));
    let temp = dir.join(format!("{}.tmp", key(original, name)));
    std::fs::write(&temp, content)?;
    std::fs::rename(&temp, &path)?;
    let meta = serde_json::json!({
        "original": original.map(|value| value.to_string_lossy().to_string()),
        "name": name,
        "saved_at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    });
    let meta_path = dir.join(format!("{}.meta.json", key(original, name)));
    let _ = std::fs::write(&meta_path, meta.to_string());
    Ok(path)
}

/// 列出所有备份文件，按修改时间从新到旧。
pub fn list() -> Vec<PathBuf> {
    let Ok(read_dir) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = read_dir
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .map(|ext| ext == "bak")
                .unwrap_or(false)
        })
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_write_and_list() {
        let dir = std::env::temp_dir().join(format!("mynova-backup-{}", std::process::id()));
        std::env::set_var("MYNOVA_BACKUP_DIR", &dir);
        let path = write(Some(Path::new("C:/p/a.py")), "a.py", "int x = 1;\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "int x = 1;\n");
        let listed = list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0], path);
        let metas: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .map(|ext| ext == "json")
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(metas.len(), 1);
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(metas[0].path()).unwrap()).unwrap();
        assert_eq!(meta["name"], "a.py");
        assert!(meta["original"].as_str().unwrap().contains("a.py"));
        std::env::remove_var("MYNOVA_BACKUP_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
