//! MyNova MCP server（stdio，JSON-RPC 2.0，按行分隔）。
//!
//! 暴露给 Agent 的工具：
//! - `scheme_list` / `scheme_get`：读取项目内 `.mynova/schemes`；
//! - `task_run`：在项目根执行命令，返回输出/退出码，并写一条 `.mynova/runs` 记录。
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
            "description": "Run a shell command in the project root; returns output, exit code, and records a Run under <root>/.mynova/runs.",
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

fn task_run(
    root: &Path,
    command: &str,
    scheme_id: &str,
    timeout_ms: Option<u64>,
    authorized: bool,
) -> anyhow::Result<String> {
    if !authorized {
        anyhow::bail!("task_run requires authorized=true (explicit per-call authorization)");
    }
    use std::io::Read;
    use std::process::Stdio;
    if command.trim().is_empty() {
        anyhow::bail!("command is empty");
    }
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

    fn temp_root() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mynova-mcp-{}-{}",
            unix_now(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join(".mynova").join("schemes")).unwrap();
        dir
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
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn task_run_records_and_reports() {
        let root = temp_root();
        let command = if cfg!(windows) { "echo hi" } else { "echo hi" };
        let request = json!({
            "jsonrpc":"2.0","id":4,"method":"tools/call",
            "params": {"name":"task_run","arguments":{
                "root": root.to_string_lossy(), "command": command,
                "authorized": true, "scheme_id": "s1"
            }}
        });
        let response = handle(&request).unwrap();
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("exit_code=0"), "{text}");
        assert!(text.contains("hi"));
        let runs = std::fs::read_dir(root.join(".mynova").join("runs")).unwrap();
        assert_eq!(runs.count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn task_run_times_out() {
        let root = temp_root();
        let command = if cfg!(windows) {
            "ping -n 5 127.0.0.1"
        } else {
            "sleep 5"
        };
        let request = json!({
            "jsonrpc":"2.0","id":5,"method":"tools/call",
            "params": {"name":"task_run","arguments":{
                "root": root.to_string_lossy(),
                "command": command,
                "authorized": true,
                "timeout_ms": 80
            }}
        });
        let response = handle(&request).unwrap();
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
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
        let _ = std::fs::remove_dir_all(&root);
    }
}
    #[test]
    fn task_run_requires_authorization() {
        assert!(task_run(Path::new("."), "echo hi", "", None, false).is_err());
    }