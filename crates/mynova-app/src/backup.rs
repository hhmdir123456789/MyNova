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
fn session_marker() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    dir().join(format!("session-{}.lock", key(None, &cwd.to_string_lossy())))
}

pub fn begin_session() {
    let _ = std::fs::create_dir_all(dir());
    let marker = session_marker();
    let text = format!(
        "{} {}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0)
    );
    let _ = std::fs::write(marker, text);
}

pub fn end_session() {
    let _ = std::fs::remove_file(session_marker());
}

pub fn crashed() -> bool {
    session_marker().exists()
}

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

/// 删除所有备份文件（.bak/.meta.json/.tmp），返回删除数量。
pub fn clear_all() -> usize {
    let Ok(read_dir) = std::fs::read_dir(dir()) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in read_dir.flatten() {
        let path = entry.path();
        let is_backup = path
            .extension()
            .map(|ext| ext == "bak" || ext == "tmp")
            .unwrap_or(false)
            || path
                .file_name()
                .map(|name| name.to_string_lossy().ends_with(".meta.json"))
                .unwrap_or(false);
        if is_backup && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// 备份条目：.bak 与 .meta.json 配对后的信息。
#[derive(Clone, Debug)]
pub struct BackupEntry {
    pub bak: PathBuf,
    pub original: Option<PathBuf>,
    pub name: String,
    pub saved_at: u64,
}

/// 枚举所有带 meta 的备份，按 saved_at 从新到旧。
pub fn list_meta() -> Vec<BackupEntry> {
    let mut entries: Vec<BackupEntry> = list()
        .into_iter()
        .filter_map(|bak| {
            let meta_path = bak.with_extension("meta.json");
            let text = std::fs::read_to_string(&meta_path).ok()?;
            let value: serde_json::Value = serde_json::from_str(&text).ok()?;
            Some(BackupEntry {
                bak,
                original: value["original"].as_str().map(PathBuf::from),
                name: value["name"].as_str().unwrap_or("未命名").to_string(),
                saved_at: value["saved_at"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    entries.sort_by(|a, b| b.saved_at.cmp(&a.saved_at));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn backup_write_and_list() {
        let _guard = ENV_LOCK.lock().unwrap();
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
        let entries = list_meta();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "a.py");
        assert!(entries[0].original.is_some());
        assert!(entries[0].saved_at > 0);
        std::env::remove_var("MYNOVA_BACKUP_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_all_removes_backup_files() {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("mynova-backup-clear-{}", std::process::id()));
        std::env::set_var("MYNOVA_BACKUP_DIR", &dir);
        write(Some(Path::new("C:/p/a.py")), "a.py", "x").unwrap();
        assert!(clear_all() >= 2);
        assert!(list().is_empty());
        std::env::remove_var("MYNOVA_BACKUP_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }
}