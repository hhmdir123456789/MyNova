//! MyNova MCP server（stdio，JSON-RPC 2.0，按行分隔）。
//!
//! 暴露给 Agent 的工具：
//! - `scheme_list` / `scheme_get`：读取项目内 `.mynova/schemes`；
//! - `task_run`：在项目根执行白名单命令，返回输出/退出码，并写一条 `.mynova/runs` 记录。
//!
//! 安全治理（最小实现）：
//! - 命令首词必须属于 `ALLOWED_COMMANDS`，否则返回 `command not allowed`；
//! - 每次 `task_run` 尝试（允许/拒绝）都追加一行 JSON 到 `.mynova/audit.log`；
//! - 环境变量 `MYNOVA_MCP_READONLY=1` 时 `task_run` 一律拒绝（错误 `MCP is read-only`）。
//!
//! 这是本地 MCP，权限等价于本机 shell；不要暴露到不可信网络。

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::{json, Value};

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(response) = handle(&request) {
            let _ = writeln!(stdout, "{response}");
            let _ = stdout.flush();
        }
    }
}

fn handle(request: &Value) -> Option<Value> {
    let id = request.get("id")?.clone();
    let method = request["method"].as_str().unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "mynova-mcp", "version": env!("CARGO_PKG_VERSION") },
        }),
        "tools/list" => json!({ "tools": tool_definitions() }),
        "tools/call" => call_tool(&request["params"]),
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": "method not found" },
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "scheme_list",
            "description": "List MyNova coding schemes under <root>/.mynova/schemes.",
            "inputSchema": {
                "type": "object",
                "properties": { "root": { "type": "string" } },
                "required": ["root"]
            }
        },
        {
            "name": "scheme_get",
            "description": "Read one MyNova coding scheme by id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "id": { "type": "string" }
                },
                "required": ["root", "id"]
            }
        },
        {
            "name": "task_run",
            "description": "Run a whitelisted shell command (python, python3, py, pytest, cargo, git, npm, node) in the project root; requires authorized=true; every attempt is audited under <root>/.mynova/audit.log; set MYNOVA_MCP_READONLY=1 to reject all runs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "command": { "type": "string" },
                    "authorized": { "type": "boolean" },
                    "scheme_id": { "type": "string" },
                    "timeout_ms": { "type": "integer" }
                },
                "required": ["root", "command"]
            }
        }
    ])
}

fn call_tool(params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let args = &params["arguments"];
    let root = args["root"].as_str().unwrap_or(".");
    let result: anyhow::Result<String> = match name {
        "scheme_list" => scheme_list(Path::new(root)),
        "scheme_get" => {
            let id = args["id"].as_str().unwrap_or("");
            scheme_get(Path::new(root), id)
        }
        "task_run" => {
            let command = args["command"].as_str().unwrap_or("");
            let scheme_id = args["scheme_id"].as_str().unwrap_or("");
            task_run(
                Path::new(root),
                command,
                scheme_id,
                args["timeout_ms"].as_u64(),
                args["authorized"].as_bool().unwrap_or(false),
            )
        }
        other => Err(anyhow::anyhow!("unknown tool: {other}")),
    };
    match result {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
        Err(err) => json!({
            "content": [{ "type": "text", "text": format!("error: {err}") }],
            "isError": true,
        }),
    }
}

fn scheme_dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("schemes")
}

fn scheme_list(root: &Path) -> anyhow::Result<String> {
    let dir = scheme_dir(root);
    let mut schemes = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(&dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().map(|ext| ext == "json").unwrap_or(false) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if let Ok(value) = serde_json::from_str::<Value>(&text) {
                        schemes.push(json!({
                            "id": value["id"],
                            "title": value["title"],
                            "status": value["status"],
                            "updated_at": value["updated_at"],
                        }));
                    }
                }
            }
        }
    }
    Ok(serde_json::to_string_pretty(&schemes)?)
}

fn scheme_get(root: &Path, id: &str) -> anyhow::Result<String> {
    let path = scheme_dir(root).join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path)?;
    let value: Value = serde_json::from_str(&text)?;
    Ok(serde_json::to_string_pretty(&value)?)
}

/// `task_run` 允许执行的首个命令词（大小写不敏感）。
const ALLOWED_COMMANDS: &[&str] = &[
    "python", "python3", "py", "pytest", "cargo", "git", "npm", "node",
];

/// 取命令首个非空白词；空命令返回 `None`。
fn first_command_word(command: &str) -> Option<&str> {
    command.trim_start().split_whitespace().next()
}

/// 白名单判定：只看首个命令词，忽略前置空白与大小写。
fn command_allowed(command: &str) -> bool {
    first_command_word(command)
        .map(|word| {
            ALLOWED_COMMANDS
                .iter()
                .any(|allowed| word.eq_ignore_ascii_case(allowed))
        })
        .unwrap_or(false)
}

/// `MYNOVA_MCP_READONLY=1` 时整个 MCP 进入只读模式（`task_run` 一律拒绝）。
fn readonly_mode() -> bool {
    std::env::var("MYNOVA_MCP_READONLY")
        .map(|value| value == "1")
        .unwrap_or(false)
}

/// 追加一条审计记录；任何失败都静默忽略，不影响主流程。
fn append_audit(root: &Path, command: &str, allowed: bool, reason: &str) {
    let dir = root.join(".mynova");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.log"))
    else {
        return;
    };
    let record = json!({
        "ts": unix_now(),
        "command": command,
        "allowed": allowed,
        "reason": reason,
    });
    let _ = writeln!(file, "{record}");
}

fn task_run(
    root: &Path,
    command: &str,
    scheme_id: &str,
    timeout_ms: Option<u64>,
    authorized: bool,
) -> anyhow::Result<String> {
    if readonly_mode() {
        append_audit(root, command, false, "MCP is read-only");
        anyhow::bail!("MCP is read-only");
    }
    if !authorized {
        append_audit(root, command, false, "not authorized");
        anyhow::bail!("task_run requires authorized=true (explicit per-call authorization)");
    }
    if command.trim().is_empty() {
        append_audit(root, command, false, "command is empty");
        anyhow::bail!("command is empty");
    }
    if !command_allowed(command) {
        append_audit(root, command, false, "command not allowed");
        anyhow::bail!("command not allowed");
    }
    append_audit(root, command, true, "allowed");
    use std::io::Read;
    use std::process::Stdio;
    let timeout = std::time::Duration::from_millis(timeout_ms.unwrap_or(30_000).max(1));
    let started = Instant::now();
    let mut process = if cfg!(windows) {
        let mut process = Command::new("cmd");
        process.args(["/C", command]);
        process
    } else {
        let mut process = Command::new("sh");
        process.args(["-c", command]);
        process
    };
    process
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = process.spawn()?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buffer);
        }
        buffer
    });
    let err_handle = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buffer);
        }
        buffer
    });
    let mut timed_out = false;
    let exit_code = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break status.code().unwrap_or(-1);
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            timed_out = true;
            break -2;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let stdout = String::from_utf8_lossy(&out_handle.join().unwrap_or_default()).to_string();
    let stderr = String::from_utf8_lossy(&err_handle.join().unwrap_or_default()).to_string();
    let duration_ms = started.elapsed().as_millis() as u64;
    let run_id = format!("run-{}", unix_now());
    let run = json!({
        "id": run_id,
        "scheme_id": scheme_id,
        "status": if timed_out || exit_code != 0 { "failed" } else { "passed" },
        "output": format!("exit={exit_code} timed_out={timed_out} duration_ms={duration_ms}"),
        "started_at": unix_now().saturating_sub(duration_ms / 1000),
        "finished_at": unix_now(),
    });
    let runs_dir = root.join(".mynova").join("runs");
    std::fs::create_dir_all(&runs_dir)?;
    std::fs::write(
        runs_dir.join(format!("{run_id}.json")),
        serde_json::to_string_pretty(&run)?,
    )?;
    Ok(format!(
        "exit_code={exit_code} timed_out={timed_out} duration_ms={duration_ms}\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    ))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// 串行化会读取/改写进程环境变量或调用 `task_run` 的测试。
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn test_lock() -> MutexGuard<'static, ()> {
        TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 唯一临时目录（进程号 + 纳秒 + 原子计数），并行测试互不覆盖。
    fn temp_root() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mynova-mcp-{}-{}-{}",
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join(".mynova").join("schemes")).unwrap();
        dir
    }

    /// 测试期间临时改写环境变量，`Drop` 时恢复原值。
    struct EnvGuard {
        key: &'static str,
        previous: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: Option<&str>) -> Self {
            let previous = std::env::var(key).ok();
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
            Self { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.previous {
                Some(value) => std::env::set_var(self.key, value),
                None => std::env::remove_var(self.key),
            }
        }
    }

    fn call_task_run(
        root: &Path,
        command: &str,
        authorized: bool,
        timeout_ms: Option<u64>,
    ) -> Value {
        let mut arguments = json!({
            "root": root.to_string_lossy(),
            "command": command,
            "authorized": authorized,
            "scheme_id": "s1"
        });
        if let Some(timeout_ms) = timeout_ms {
            arguments["timeout_ms"] = json!(timeout_ms);
        }
        let request = json!({
            "jsonrpc":"2.0","id":99,"method":"tools/call",
            "params": {"name":"task_run","arguments": arguments}
        });
        handle(&request).unwrap()
    }

    fn response_text(response: &Value) -> &str {
        response["result"]["content"][0]["text"].as_str().unwrap()
    }

    fn run_count(root: &Path) -> usize {
        std::fs::read_dir(root.join(".mynova").join("runs"))
            .map(|entries| entries.count())
            .unwrap_or(0)
    }

    fn read_audit(root: &Path) -> Vec<Value> {
        std::fs::read_to_string(root.join(".mynova").join("audit.log"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn cleanup(root: &Path) {
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn initialize_and_tools_list() {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}});
        let response = handle(&request).unwrap();
        assert_eq!(response["result"]["serverInfo"]["name"], "mynova-mcp");
        let list = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 3);
        assert!(tools.iter().any(|tool| tool["name"] == "task_run"));
    }

    #[test]
    fn scheme_list_reads_json() {
        let root = temp_root();
        std::fs::write(
            root.join(".mynova").join("schemes").join("s1.json"),
            r#"{"id":"s1","title":"demo","status":"active","updated_at":1}"#,
        )
        .unwrap();
        let request = json!({
            "jsonrpc":"2.0","id":3,"method":"tools/call",
            "params": {"name":"scheme_list","arguments":{"root": root.to_string_lossy()}}
        });
        let response = handle(&request).unwrap();
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("\"id\": \"s1\""));
        cleanup(&root);
    }

    #[test]
    fn command_allowlist_matches_first_word_case_insensitively() {
        assert!(command_allowed("git status"));
        assert!(command_allowed("  GIT status"));
        assert!(command_allowed("cargo"));
        assert!(command_allowed("python3 -V"));
        assert!(command_allowed("\tNode index.js"));
        assert!(!command_allowed("echo hi"));
        assert!(!command_allowed("gitk"));
        assert!(!command_allowed(""));
        assert!(!command_allowed("   "));
    }

    #[test]
    fn task_run_rejects_disallowed_command_without_run() {
        let _lock = test_lock();
        let _env = EnvGuard::set("MYNOVA_MCP_READONLY", None);
        let root = temp_root();
        let response = call_task_run(&root, "echo hi", true, None);
        assert_eq!(response["result"]["isError"], true);
        let text = response_text(&response);
        assert!(text.contains("command not allowed"), "{text}");
        assert_eq!(run_count(&root), 0);
        let audit = read_audit(&root);
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0]["allowed"], false);
        assert_eq!(audit[0]["reason"], "command not allowed");
        cleanup(&root);
    }

    #[test]
    fn task_run_readonly_mode_rejects_everything() {
        let _lock = test_lock();
        let _env = EnvGuard::set("MYNOVA_MCP_READONLY", Some("1"));
        let root = temp_root();
        let response = call_task_run(&root, "cargo --version", true, None);
        assert_eq!(response["result"]["isError"], true);
        let text = response_text(&response);
        assert!(text.contains("MCP is read-only"), "{text}");
        assert_eq!(run_count(&root), 0);
        let audit = read_audit(&root);
        assert_eq!(audit[0]["command"], "cargo --version");
        assert_eq!(audit[0]["allowed"], false);
        assert_eq!(audit[0]["reason"], "MCP is read-only");
        cleanup(&root);
    }

    #[test]
    fn task_run_allowed_command_writes_audit_log() {
        let _lock = test_lock();
        let _env = EnvGuard::set("MYNOVA_MCP_READONLY", None);
        let root = temp_root();
        let response = call_task_run(&root, "cargo --version", true, None);
        let text = response_text(&response);
        assert!(text.contains("exit_code=0"), "{text}");
        let audit = read_audit(&root);
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0]["command"], "cargo --version");
        assert_eq!(audit[0]["allowed"], true);
        assert_eq!(audit[0]["reason"], "allowed");
        assert!(audit[0]["ts"].as_u64().unwrap() > 0);
        assert_eq!(run_count(&root), 1);
        cleanup(&root);
    }

    #[test]
    fn task_run_requires_authorization() {
        let _lock = test_lock();
        let _env = EnvGuard::set("MYNOVA_MCP_READONLY", None);
        let root = temp_root();
        let response = call_task_run(&root, "cargo --version", false, None);
        let text = response_text(&response);
        assert!(text.contains("authorized=true"), "{text}");
        assert_eq!(run_count(&root), 0);
        let audit = read_audit(&root);
        assert_eq!(audit[0]["allowed"], false);
        assert_eq!(audit[0]["reason"], "not authorized");
        cleanup(&root);
    }

    #[test]
    fn task_run_records_and_reports() {
        let _lock = test_lock();
        let _env = EnvGuard::set("MYNOVA_MCP_READONLY", None);
        let root = temp_root();
        let response = call_task_run(&root, "cargo --version", true, None);
        let text = response_text(&response);
        assert!(text.contains("exit_code=0"), "{text}");
        assert!(text.to_ascii_lowercase().contains("cargo"), "{text}");
        let runs = std::fs::read_dir(root.join(".mynova").join("runs")).unwrap();
        assert_eq!(runs.count(), 1);
        cleanup(&root);
    }

    #[test]
    fn task_run_times_out() {
        let _lock = test_lock();
        let _env = EnvGuard::set("MYNOVA_MCP_READONLY", None);
        let root = temp_root();
        std::fs::write(root.join("sleep.py"), "import time\ntime.sleep(2)\n").unwrap();
        let command = if cfg!(windows) {
            "python sleep.py"
        } else {
            "python3 sleep.py"
        };
        let response = call_task_run(&root, command, true, Some(80));
        let text = response_text(&response);
        assert!(text.contains("timed_out=true"), "{text}");
        assert!(text.contains("exit_code=-2"), "{text}");
        let run = std::fs::read_dir(root.join(".mynova").join("runs"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(run.path()).unwrap()).unwrap();
        assert_eq!(json["status"], "failed");
        cleanup(&root);
    }
}
