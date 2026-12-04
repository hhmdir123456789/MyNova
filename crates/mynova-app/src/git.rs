//! Git 最小闭环：状态、diff、提交。纯进程层，不依赖 GUI。

use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitEntry {
    /// porcelain 状态码（如 `??`、` M`、`M `）。
    pub status: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    pub branch: String,
    pub entries: Vec<GitEntry>,
}

fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("无法启动 git: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("git {:?} 失败", args)
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn is_repo(root: &Path) -> bool {
    run(root, &["rev-parse", "--is-inside-work-tree"])
        .map(|out| out.trim() == "true")
        .unwrap_or(false)
}

pub fn status(root: &Path) -> Result<GitStatus, String> {
    let out = run(root, &["status", "--porcelain=v1", "--branch"])?;
    let mut status = GitStatus::default();
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            status.branch = rest.split("...").next().unwrap_or(rest).to_string();
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let code = &line[..2];
        let mut path = line[3..].to_string();
        if let Some((_, new_path)) = path.split_once(" -> ") {
            path = new_path.to_string();
        }
        status.entries.push(GitEntry {
            status: code.to_string(),
            path,
        });
    }
    Ok(status)
}

pub fn diff(root: &Path, path: &Path) -> Result<String, String> {
    run(root, &["diff", "--", &path.to_string_lossy()])
}

/// 暂存全部改动并提交；返回提交输出。
pub fn commit_all(root: &Path, message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("提交信息不能为空".to_string());
    }
    run(root, &["add", "-A"])?;
    run(root, &["commit", "-m", message])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_repo() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mynova-git-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        run(&dir, &["init", "-q"]).unwrap();
        let _ = run(&dir, &["config", "user.email", "e2e@example.com"]);
        let _ = run(&dir, &["config", "user.name", "e2e"]);
        dir
    }

    #[test]
    fn status_reports_untracked_and_branch() {
        let dir = temp_repo();
        std::fs::write(dir.join("a.py"), "print(1)\n").unwrap();
        let status = status(&dir).unwrap();
        assert!(status.entries.iter().any(|e| e.path == "a.py" && e.status == "??"));
        assert!(!status.branch.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn commit_all_creates_commit_and_cleans_status() {
        let dir = temp_repo();
        std::fs::write(dir.join("a.py"), "print(1)\n").unwrap();
        commit_all(&dir, "first").unwrap();
        let status = status(&dir).unwrap();
        assert!(status.entries.is_empty(), "{:?}", status.entries);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn diff_shows_modification() {
        let dir = temp_repo();
        let file = dir.join("a.py");
        std::fs::write(&file, "one\n").unwrap();
        commit_all(&dir, "base").unwrap();
        std::fs::write(&file, "two\n").unwrap();
        let text = diff(&dir, Path::new("a.py")).unwrap();
        assert!(text.contains("-one") && text.contains("+two"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_message_is_rejected() {
        let dir = temp_repo();
        std::fs::write(dir.join("a.py"), "x\n").unwrap();
        assert!(commit_all(&dir, "  ").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
