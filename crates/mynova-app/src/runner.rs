//! 运行命令并捕获输出（纯逻辑，可单测）
//!
//! GUI 只负责把 `spawn_capture` 的结果显示出来。这里不依赖 winit/wgpu，
//! 因此可以直接跑单元测试。

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Info,
    Stdout,
    Stderr,
    Error,
}

#[derive(Clone, Debug)]
pub struct OutputLine {
    pub kind: LineKind,
    pub text: String,
}

/// 同步运行一条命令，返回 stdout/stderr 行和退出码。
pub fn run_capture(program: &str, args: &[String], tag: &str) -> Vec<OutputLine> {
    let mut lines = Vec::new();
    // Windows 下 Python 的管道输出默认走 GBK；强制 UTF-8，否则中文会变成乱码。
    let output = Command::new(program)
        .args(args)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .output();
    match output {
        Ok(output) => {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                lines.push(OutputLine {
                    kind: LineKind::Stdout,
                    text: line.to_string(),
                });
            }
            for line in String::from_utf8_lossy(&output.stderr).lines() {
                lines.push(OutputLine {
                    kind: LineKind::Stderr,
                    text: line.to_string(),
                });
            }
            let code = output.status.code().unwrap_or(-1);
            lines.push(OutputLine {
                kind: LineKind::Info,
                text: format!("[{tag}] 退出码 {code}"),
            });
        }
        Err(err) => lines.push(OutputLine {
            kind: LineKind::Error,
            text: format!("无法启动 `{program}`: {err}"),
        }),
    }
    lines
}

/// 在后台线程运行命令，把输出写进 `sink`，完成后把 `done` 置 true。
pub fn spawn_capture(
    program: String,
    args: Vec<String>,
    sink: Arc<Mutex<Vec<OutputLine>>>,
    done: Arc<AtomicBool>,
    tag: String,
) {
    thread::spawn(move || {
        let lines = run_capture(&program, &args, &tag);
        if let Ok(mut guard) = sink.lock() {
            guard.extend(lines);
            if guard.len() > 2000 {
                let extra = guard.len() - 2000;
                guard.drain(0..extra);
            }
        }
        done.store(true, Ordering::SeqCst);
    });
}

/// Python 解释器：可用 `MYNOVA_PYTHON` 覆盖（例如 py -3 或绝对路径）。
pub fn python_program() -> String {
    std::env::var("MYNOVA_PYTHON").unwrap_or_else(|_| "python".to_string())
}

/// 把一条 shell 命令包装成 (程序, 参数)。
pub fn shell_command(command: &str) -> (String, Vec<String>) {
    if cfg!(windows) {
        (
            "cmd".to_string(),
            vec!["/C".to_string(), command.to_string()],
        )
    } else {
        (
            "sh".to_string(),
            vec!["-c".to_string(), command.to_string()],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(command: &str) -> (String, Vec<String>) {
        if cfg!(windows) {
            (
                "cmd".to_string(),
                vec!["/C".to_string(), command.to_string()],
            )
        } else {
            (
                "sh".to_string(),
                vec!["-c".to_string(), command.to_string()],
            )
        }
    }

    #[test]
    fn captures_stdout_and_exit_code() {
        let (program, args) = shell("echo hello");
        let lines = run_capture(&program, &args, "sh");
        assert!(lines
            .iter()
            .any(|line| line.kind == LineKind::Stdout && line.text.contains("hello")));
        assert!(lines
            .iter()
            .any(|line| line.kind == LineKind::Info && line.text.contains("退出码 0")));
    }

    #[test]
    fn captures_stderr_separately() {
        let (program, args) = shell("echo oops 1>&2");
        let lines = run_capture(&program, &args, "sh");
        assert!(lines
            .iter()
            .any(|line| line.kind == LineKind::Stderr && line.text.contains("oops")));
    }

    #[test]
    fn reports_spawn_failure() {
        let lines = run_capture("mynova_definitely_missing_program", &[], "x");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].kind, LineKind::Error);
        assert!(lines[0].text.contains("无法启动"));
    }

    #[test]
    fn non_zero_exit_is_reported() {
        let (program, args) = if cfg!(windows) {
            (
                "cmd".to_string(),
                vec!["/C".to_string(), "exit 3".to_string()],
            )
        } else {
            ("sh".to_string(), vec!["-c".to_string(), "exit 3".to_string()])
        };
        let lines = run_capture(&program, &args, "sh");
        assert!(lines
            .iter()
            .any(|line| line.kind == LineKind::Info && line.text.contains("退出码 3")));
    }

    #[test]
    fn shell_command_wraps_with_platform_shell() {
        let (program, args) = shell_command("echo hi");
        assert_eq!(program, if cfg!(windows) { "cmd" } else { "sh" });
        assert!(args.iter().any(|arg| arg == "echo hi"));
    }

    #[test]
    fn spawn_capture_sets_done_and_sink() {
        let sink = Arc::new(Mutex::new(Vec::new()));
        let done = Arc::new(AtomicBool::new(false));
        let (program, args) = shell("echo async");
        spawn_capture(
            program,
            args,
            sink.clone(),
            done.clone(),
            "sh".to_string(),
        );
        let mut waited = 0;
        while !done.load(Ordering::SeqCst) && waited < 100 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            waited += 1;
        }
        assert!(done.load(Ordering::SeqCst), "后台任务 2 秒内未完成");
        let lines = sink.lock().unwrap();
        assert!(lines.iter().any(|line| line.text.contains("async")));
    }
}
