//! 会话持久化：主题、打开的文件、最近文件、窗口尺寸。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub dark: bool,
    pub tabs: Vec<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub format_on_save: bool,
    /// 文件树侧栏位置：false = 左侧（默认），true = 右侧。
    pub sidebar_right: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            dark: true,
            tabs: Vec::new(),
            recent: Vec::new(),
            x: -1.0,
            y: -1.0,
            width: 0.0,
            height: 0.0,
            format_on_save: false,
            sidebar_right: false,
        }
    }
}

impl Session {
    pub fn window_position(&self) -> Option<(f32, f32)> {
        if self.x >= 0.0 && self.y >= 0.0 {
            Some((self.x, self.y))
        } else {
            None
        }
    }

    pub fn window_size(&self) -> Option<(f32, f32)> {
        if self.width > 200.0 && self.height > 100.0 {
            Some((self.width, self.height))
        } else {
            None
        }
    }
}

pub fn path() -> PathBuf {
    if let Ok(custom) = std::env::var("MYNOVA_SETTINGS") {
        return PathBuf::from(custom);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MyNova").join("settings.json")
}

pub fn load() -> Session {
    load_from(&path())
}

pub fn save(session: &Session) {
    let _ = save_to(&path(), session);
}

pub fn load_from(path: &Path) -> Session {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Session::default();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Session::default();
    };
    let strings = |key: &str| -> Vec<PathBuf> {
        value[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    Session {
        dark: value["dark"].as_bool().unwrap_or(true),
        tabs: strings("tabs"),
        recent: strings("recent"),
        x: value["x"].as_f64().unwrap_or(-1.0) as f32,
        y: value["y"].as_f64().unwrap_or(-1.0) as f32,
        width: value["width"].as_f64().unwrap_or(0.0) as f32,
        height: value["height"].as_f64().unwrap_or(0.0) as f32,
        format_on_save: value["format_on_save"].as_bool().unwrap_or(false),
        sidebar_right: value["sidebar_right"].as_bool().unwrap_or(false),
    }
}

pub fn save_to(path: &Path, session: &Session) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tabs: Vec<String> = session
        .tabs
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    let recent: Vec<String> = session
        .recent
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    let value = json!({
        "dark": session.dark,
        "tabs": tabs,
        "recent": recent,
        "x": session.x,
        "y": session.y,
        "width": session.width,
        "height": session.height,
        "format_on_save": session.format_on_save,
        "sidebar_right": session.sidebar_right,
    });
    std::fs::write(path, serde_json::to_string_pretty(&value).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mynova-session-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let session = Session {
            dark: false,
            tabs: vec![PathBuf::from("C:/a.py")],
            recent: vec![PathBuf::from("C:/b.py"), PathBuf::from("C:/c.py")],
            x: 80.0,
            y: 40.0,
            width: 1200.0,
            height: 800.0,
            format_on_save: true,
            sidebar_right: true,
        };
        save_to(&path, &session).unwrap();
        assert_eq!(load_from(&path), session);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_right_defaults_to_left_and_reads_old_settings() {
        // 旧版 settings.json 没有 sidebar_right 字段：默认左侧。
        assert!(!Session::default().sidebar_right);
        let dir = std::env::temp_dir().join(format!("mynova-session-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"dark":false,"tabs":[],"recent":[],"x":1,"y":2,"width":800,"height":600,"format_on_save":false}"#).unwrap();
        let session = load_from(&path);
        assert!(!session.sidebar_right);
        assert!(!session.dark);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
