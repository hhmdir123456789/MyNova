#![allow(dead_code)] // UI 接入前只被测试使用
//! 编程方案（Scheme）：项目内可版本化的"编码任务契约"。
//!
//! 每个方案存为 `.mynova/schemes/<id>.json`，与仓库一起提交；
//! `acceptance` 就是验收命令，和 `mynova-verify` 流程共用。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemeStatus {
    Draft,
    Active,
    Done,
    Blocked,
}

impl SchemeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SchemeStatus::Draft => "draft",
            SchemeStatus::Active => "active",
            SchemeStatus::Done => "done",
            SchemeStatus::Blocked => "blocked",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "active" => SchemeStatus::Active,
            "done" => SchemeStatus::Done,
            "blocked" => SchemeStatus::Blocked,
            _ => SchemeStatus::Draft,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub constraints: Vec<String>,
    pub files: Vec<String>,
    pub acceptance: Vec<String>,
    pub status: SchemeStatus,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Scheme {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        let now = unix_now();
        Self {
            id: id.into(),
            title: title.into(),
            goal: String::new(),
            constraints: Vec::new(),
            files: Vec::new(),
            acceptance: Vec::new(),
            status: SchemeStatus::Draft,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn to_json(&self) -> String {
        json!({
            "id": self.id,
            "title": self.title,
            "goal": self.goal,
            "constraints": self.constraints,
            "files": self.files,
            "acceptance": self.acceptance,
            "status": self.status.as_str(),
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        })
        .to_string()
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let id = value["id"].as_str()?.trim().to_string();
        if id.is_empty() {
            return None;
        }
        let strings = |key: &str| -> Vec<String> {
            value[key]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        Some(Self {
            id,
            title: value["title"].as_str().unwrap_or("未命名方案").to_string(),
            goal: value["goal"].as_str().unwrap_or("").to_string(),
            constraints: strings("constraints"),
            files: strings("files"),
            acceptance: strings("acceptance"),
            status: SchemeStatus::parse(value["status"].as_str().unwrap_or("draft")),
            created_at: value["created_at"].as_u64().unwrap_or(0),
            updated_at: value["updated_at"].as_u64().unwrap_or(0),
        })
    }
}

pub fn dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("schemes")
}

/// 只允许字母、数字、`-`、`_`，其余替换为 `-`，避免路径穿越。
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
        "scheme".to_string()
    } else {
        out
    }
}

/// 把方案导出到 `<root>/.mynova/exports/scheme-<id>.json`。
pub fn export(root: &Path, scheme: &Scheme) -> std::io::Result<PathBuf> {
    let exports = root.join(".mynova").join("exports");
    std::fs::create_dir_all(&exports)?;
    let path = exports.join(format!("scheme-{}.json", safe_id(&scheme.id)));
    std::fs::write(&path, scheme.to_json())?;
    Ok(path)
}

pub fn save(root: &Path, scheme: &Scheme) -> std::io::Result<PathBuf> {
    let dir = dir(root);
    std::fs::create_dir_all(&dir)?;
    let mut scheme = scheme.clone();
    scheme.updated_at = unix_now();
    let path = dir.join(format!("{}.json", safe_id(&scheme.id)));
    let temp = dir.join(format!("{}.tmp", safe_id(&scheme.id)));
    std::fs::write(&temp, scheme.to_json())?;
    std::fs::rename(&temp, &path)?;
    Ok(path)
}

pub fn load_all(root: &Path) -> Vec<Scheme> {    let Ok(read_dir) = std::fs::read_dir(dir(root)) else {
        return Vec::new();
    };
    let mut schemes: Vec<Scheme> = read_dir
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .map(|ext| ext == "json")
                .unwrap_or(false)
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| Scheme::from_json(&text))
        .collect();
    schemes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    schemes
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "mynova-scheme-{}-{}",
            std::process::id(),
            unique
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scheme_roundtrip() {
        let root = temp_root();
        let mut scheme = Scheme::new("undo-diff", "撤销 diff");
        scheme.goal = "改成 Edit 栈".to_string();
        scheme.constraints = vec!["不改 GUI 调用方".to_string()];
        scheme.files = vec!["crates/mynova-core/src/history.rs".to_string()];
        scheme.acceptance = vec!["cargo test --workspace".to_string()];
        scheme.status = SchemeStatus::Active;
        let path = save(&root, &scheme).unwrap();
        assert!(path.exists());
        let loaded = load_all(&root);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "undo-diff");
        assert_eq!(loaded[0].title, "撤销 diff");
        assert_eq!(loaded[0].status, SchemeStatus::Active);
        assert_eq!(loaded[0].acceptance, scheme.acceptance);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bad_json_is_skipped() {
        let root = temp_root();
        std::fs::create_dir_all(dir(&root)).unwrap();
        std::fs::write(dir(&root).join("broken.json"), "{not json").unwrap();
        assert!(load_all(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_writes_json_to_exports_dir() {
        let root = temp_root();
        let scheme = Scheme::new("demo", "演示方案");
        let path = export(&root, &scheme).unwrap();
        assert!(path.starts_with(root.join(".mynova").join("exports")));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"demo\""));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn id_is_sanitized() {
        let root = temp_root();
        let scheme = Scheme::new("../evil", "x");
        let path = save(&root, &scheme).unwrap();
        assert!(path.starts_with(dir(&root)));
        assert!(!path.to_string_lossy().contains(".."));
        let _ = std::fs::remove_dir_all(&root);
    }
}
