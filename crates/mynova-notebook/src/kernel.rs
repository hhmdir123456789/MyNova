//! Python 内核：一个持久子进程，按行 JSON 协议执行代码单元。
//!
//! 协议（`tools/notebook_kernel.py`）：请求 `{"protocol":1,"code":"..."}`，
//! 响应 `{"protocol":1,"stdout":"...","result":"repr 或 null","error":"traceback 或 null"}`。
//! 单元之间共享同一个 Python 全局命名空间，所以 `x = 21` 之后的单元能读到 `x`。

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

/// 内核协议版本；两端不一致直接报错，不做兼容猜测。
pub const PROTOCOL_VERSION: u64 = 1;
/// 单个单元默认超时（死循环/阻塞输入不会卡死 GUI）。
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellOutput {
    /// 单元内的 stdout（已重定向捕获）。
    pub stdout: String,
    /// 最后一个表达式的 `repr`（无表达式或值为 None 时为 None）。
    pub result: Option<String>,
    /// Python 异常（含异常类型），None 表示成功。
    pub error: Option<String>,
}

fn apply_python_env(command: &mut Command, program: &str) {
    let path = Path::new(program);
    let Some(parent) = path.parent() else { return };
    if !matches!(parent.file_name().and_then(|name| name.to_str()), Some("Scripts" | "bin")) {
        return;
    }
    let Some(root) = parent.parent() else { return };
    command.env("VIRTUAL_ENV", root);
    if let Some(existing) = std::env::var_os("PATH") {
        let mut paths = vec![parent.to_path_buf()];
        paths.extend(std::env::split_paths(&existing));
        if let Ok(joined) = std::env::join_paths(paths) {
            command.env("PATH", joined);
        }
    }
    command.env_remove("PYTHONHOME");
}

pub struct Kernel {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
}

impl Kernel {
    pub fn start(program: &str, script: &Path) -> Result<Self> {
        if !script.exists() {
            bail!("找不到内核脚本：{}", script.display());
        }
        let mut command = Command::new(program);
        apply_python_env(&mut command, program);
        let mut child = command
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("启动 Python 内核失败：{program}"))?;
        let stdin = child.stdin.take().context("内核没有 stdin")?;
        let stdout = child.stdout.take().context("内核没有 stdout")?;
        let (sender, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    if sender.send(value).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self { child, stdin, rx })
    }

    pub fn execute(&mut self, code: &str) -> Result<CellOutput> {
        self.execute_with_timeout(code, DEFAULT_TIMEOUT)
    }

    pub fn execute_with_timeout(&mut self, code: &str, timeout: Duration) -> Result<CellOutput> {
        let request = serde_json::to_string(&json!({
            "protocol": PROTOCOL_VERSION,
            "code": code,
        }))?;
        writeln!(self.stdin, "{request}").context("写内核 stdin 失败")?;
        self.stdin.flush().context("flush 内核 stdin 失败")?;
        let message = match self.rx.recv_timeout(timeout) {
            Ok(value) => value,
            Err(RecvTimeoutError::Timeout) => {
                bail!("代码单元执行超时（{}ms）", timeout.as_millis())
            }
            Err(RecvTimeoutError::Disconnected) => bail!("Python 内核已退出"),
        };
        let protocol = message.get("protocol").and_then(Value::as_u64).unwrap_or(0);
        if protocol != PROTOCOL_VERSION {
            bail!("内核协议版本不匹配：{protocol} != {PROTOCOL_VERSION}");
        }
        Ok(CellOutput {
            stdout: message
                .get("stdout")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            result: message
                .get("result")
                .and_then(Value::as_str)
                .map(str::to_string),
            error: message
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
fn python_available() -> bool {
    Command::new("python")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn script() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/notebook_kernel.py")
    }

    #[test]
    fn executes_cells_with_persisted_state() {
        if !python_available() {
            return;
        }
        let mut kernel = Kernel::start("python", &script()).unwrap();
        let first = kernel.execute("x = 21").unwrap();
        assert!(first.error.is_none(), "错误: {:?}", first.error);
        let second = kernel.execute("print('hello notebook')\nx * 2").unwrap();
        assert!(second.error.is_none(), "错误: {:?}", second.error);
        assert_eq!(second.result.as_deref(), Some("42"));
        assert!(second.stdout.contains("hello notebook"));
    }

    #[test]
    fn reports_python_errors_and_keeps_running() {
        if !python_available() {
            return;
        }
        let mut kernel = Kernel::start("python", &script()).unwrap();
        let output = kernel.execute("1 / 0").unwrap();
        let error = output.error.unwrap_or_default();
        assert!(error.contains("ZeroDivisionError"), "实际错误: {error}");
        let next = kernel.execute("2 + 2").unwrap();
        assert_eq!(next.result.as_deref(), Some("4"));
    }
}
