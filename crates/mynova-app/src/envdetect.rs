//! 项目 Python 环境探测：MYNOVA_PYTHON > 激活的虚拟环境 > 项目 .venv/venv/env > conda > 系统。

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PythonEnv {
    pub label: String,
    pub interpreter: PathBuf,
}

fn venv_python(dir: &Path) -> Option<PathBuf> {
    let candidates = if cfg!(windows) {
        vec![
            dir.join("Scripts").join("python.exe"),
            dir.join("python.exe"),
        ]
    } else {
        vec![dir.join("bin").join("python"), dir.join("python")]
    };
    candidates.into_iter().find(|path| path.is_file())
}

fn push_unique(envs: &mut Vec<PythonEnv>, label: String, interpreter: PathBuf) {
    let canonical = interpreter.canonicalize().unwrap_or(interpreter);
    if envs.iter().any(|env| {
        env.interpreter
            .canonicalize()
            .unwrap_or_else(|_| env.interpreter.clone())
            == canonical
    }) {
        return;
    }
    envs.push(PythonEnv {
        label,
        interpreter: canonical,
    });
}

/// 探测顺序：MYNOVA_PYTHON、VIRTUAL_ENV、项目 `.venv/venv/env`、CONDA_PREFIX、系统 python。
pub fn detect(root: &Path) -> Vec<PythonEnv> {
    let mut envs = Vec::new();
    if let Ok(value) = std::env::var("MYNOVA_PYTHON") {
        if !value.trim().is_empty() {
            push_unique(&mut envs, "Python (MYNOVA_PYTHON)".to_string(), PathBuf::from(value));
        }
    }
    if let Ok(value) = std::env::var("VIRTUAL_ENV") {
        if let Some(python) = venv_python(Path::new(&value)) {
            push_unique(&mut envs, "Python (active venv)".to_string(), python);
        }
    }
    for name in [".venv", "venv", "env"] {
        if let Some(python) = venv_python(&root.join(name)) {
            push_unique(&mut envs, format!("Python ({name})"), python);
        }
    }
    if let Ok(prefix) = std::env::var("CONDA_PREFIX") {
        if let Some(python) = venv_python(Path::new(&prefix)) {
            push_unique(&mut envs, "Python (conda)".to_string(), python);
        }
    }
    if let Some(python) = which_on_path(if cfg!(windows) { "python.exe" } else { "python" }) {
        push_unique(&mut envs, "Python (system)".to_string(), python);
    }
    envs
}

fn which_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// 当前应使用的解释器；没有探测到时回退到 PATH 上的 `python`。
pub fn active(root: &Path) -> Option<PathBuf> {
    detect(root).into_iter().next().map(|env| env.interpreter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mynova-env-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detects_project_venv() {
        let root = temp_root();
        let dir = if cfg!(windows) {
            root.join(".venv").join("Scripts")
        } else {
            root.join(".venv").join("bin")
        };
        std::fs::create_dir_all(&dir).unwrap();
        let python = dir.join(if cfg!(windows) { "python.exe" } else { "python" });
        std::fs::write(&python, b"fake").unwrap();
        let envs = detect(&root);
        assert!(envs.iter().any(|env| env.label.contains(".venv")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_venv_is_not_reported() {
        let root = temp_root();
        let envs = detect(&root);
        assert!(!envs.iter().any(|env| env.label.contains(".venv")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
