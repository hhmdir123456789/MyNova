#![allow(dead_code)] // 面板/审计 UI 接入前由测试与 diff 命令使用
//! 执行记录（Run）：每次"与磁盘比较"或 Agent 执行留一条可审计记录。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct RunRecord {
    pub id: String,
    pub scheme_id: String,
    pub status: String,
    pub output: String,
    pub started_at: u64,
    pub finished_at: u64,
}

impl RunRecord {
    pub fn new(id: impl Into<String>, scheme_id: impl Into<String>) -> Self {
        let now = crate::scheme::unix_now();
        Self {
            id: id.into(),
            scheme_id: scheme_id.into(),
            status: "review".to_string(),
            output: String::new(),
            started_at: now,
            finished_at: now,
        }
    }

    pub fn to_json(&self) -> String {
        json!({
            "id": self.id,
            "scheme_id": self.scheme_id,
            "status": self.status,
            "output": self.output,
            "started_at": self.started_at,
            "finished_at": self.finished_at,
        })
        .to_string()
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        Some(Self {
            id: value["id"].as_str()?.to_string(),
            scheme_id: value["scheme_id"].as_str().unwrap_or("").to_string(),
            status: value["status"].as_str().unwrap_or("review").to_string(),
            output: value["output"].as_str().unwrap_or("").to_string(),
            started_at: value["started_at"].as_u64().unwrap_or(0),
            finished_at: value["finished_at"].as_u64().unwrap_or(0),
        })
    }
}

pub fn dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("runs")
}

fn safe_id(id: &str) -> String {
    let mut out = String::new();
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        "run".to_string()
    } else {
        out
    }
}

pub fn save(root: &Path, record: &RunRecord) -> std::io::Result<PathBuf> {
    let dir = dir(root);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.json", safe_id(&record.id)));
    let temp = dir.join(format!("{}.tmp", safe_id(&record.id)));
    std::fs::write(&temp, record.to_json())?;
    std::fs::rename(&temp, &path)?;
    Ok(path)
}

pub fn load_all(root: &Path) -> Vec<RunRecord> {
    let Ok(read_dir) = std::fs::read_dir(dir(root)) else {
        return Vec::new();
    };
    let mut records: Vec<RunRecord> = read_dir
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .map(|ext| ext == "json")
                .unwrap_or(false)
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| RunRecord::from_json(&text))
        .collect();
    records.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    records
}

pub fn remove(root: &Path, id: &str) -> std::io::Result<bool> {
    let path = dir(root).join(format!("{}.json", safe_id(id)));
    if !path.exists() {
        return Ok(false);
    }
    std::fs::remove_file(path)?;
    Ok(true)
}

/// 把一条运行记录导出到 `<root>/.mynova/exports/<id>.json`。
pub fn export(root: &Path, record: &RunRecord) -> std::io::Result<PathBuf> {
    let exports = root.join(".mynova").join("exports");
    std::fs::create_dir_all(&exports)?;
    let path = exports.join(format!("{}.json", safe_id(&record.id)));
    std::fs::write(&path, record.to_json())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_roundtrip() {
        let root = std::env::temp_dir().join(format!("mynova-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut record = RunRecord::new("run-1", "scheme-1");
        record.output = "+2 -1".to_string();
        record.status = "review".to_string();
        save(&root, &record).unwrap();
        let loaded = load_all(&root);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "run-1");
        assert_eq!(loaded[0].scheme_id, "scheme-1");
        assert_eq!(loaded[0].output, "+2 -1");
        assert!(remove(&root, "run-1").unwrap());
        assert!(load_all(&root).is_empty());
        assert!(!remove(&root, "run-1").unwrap());
        let mut record = RunRecord::new("run-2", "scheme-2");
        record.output = "ok".to_string();
        let exported = export(&root, &record).unwrap();
        assert!(exported.exists());
        assert!(std::fs::read_to_string(&exported).unwrap().contains("\"run-2\""));
        let _ = std::fs::remove_dir_all(&root);
    }
}
