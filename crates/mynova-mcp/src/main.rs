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

fn notebook_tool_path(root: &Path, args: &Value) -> PathBuf {
    let raw = args["path"].as_str().unwrap_or("");
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn load_notebook_cells(path: &Path) -> anyhow::Result<Vec<mynova_notebook::Cell>> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| anyhow::anyhow!("读取 {} 失败：{err}", path.display()))?;
    if text.trim_start().starts_with('{') {
        Ok(mynova_notebook::Notebook::parse(&text)?.cells)
    } else {
        Ok(mynova_notebook::parse_percent(&text))
    }
}

fn save_notebook_cells(path: &Path, cells: &[mynova_notebook::Cell]) -> anyhow::Result<()> {
    let text = if path.extension().map(|ext| ext == "ipynb").unwrap_or(false) {
        mynova_notebook::Notebook {
            cells: cells.to_vec(),
        }
        .to_json()?
    } else {
        mynova_notebook::serialize_percent(cells)
    };
    let temp = path.with_extension("mynova-tmp");
    std::fs::write(&temp, text)
        .map_err(|err| anyhow::anyhow!("写入 {} 失败：{err}", temp.display()))?;
    std::fs::rename(&temp, path)
        .map_err(|err| anyhow::anyhow!("替换 {} 失败：{err}", path.display()))?;
    Ok(())
}

fn cell_kind_name(kind: mynova_notebook::CellKind) -> &'static str {
    match kind {
        mynova_notebook::CellKind::Code => "code",
        mynova_notebook::CellKind::Markdown => "markdown",
        mynova_notebook::CellKind::Raw => "raw",
    }
}

fn notebook_cells(path: &Path) -> anyhow::Result<String> {
    let cells = load_notebook_cells(path)?;
    let list: Vec<Value> = cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            json!({
                "index": index,
                "kind": cell_kind_name(cell.kind),
                "lines": cell.source.lines().count(),
                "chars": cell.source.chars().count(),
                "preview": cell.source.lines().find(|line| !line.trim().is_empty()).unwrap_or(""),
            })
        })
        .collect();
    Ok(serde_json::to_string_pretty(&list)?)
}

fn notebook_read_cell(path: &Path, index: usize) -> anyhow::Result<String> {
    let cells = load_notebook_cells(path)?;
    let cell = cells
        .get(index)
        .ok_or_else(|| anyhow::anyhow!("cell 下标越界：{index}（共 {} 个）", cells.len()))?;
    Ok(serde_json::to_string_pretty(&json!({
        "index": index,
        "kind": cell_kind_name(cell.kind),
        "source": cell.source,
    }))?)
}

fn notebook_edit_cell(path: &Path, index: usize, source: &str) -> anyhow::Result<String> {
    let mut cells = load_notebook_cells(path)?;
    let count = cells.len();
    let cell = cells
        .get_mut(index)
        .ok_or_else(|| anyhow::anyhow!("cell 下标越界：{index}（共 {count} 个）"))?;
    cell.source = source.to_string();
    save_notebook_cells(path, &cells)?;
    Ok(serde_json::to_string_pretty(&json!({
        "ok": true,
        "cells": cells.len(),
        "path": path.to_string_lossy(),
    }))?)
}

fn notebook_run(path: &Path, limit: Option<usize>) -> anyhow::Result<String> {
    let cells = load_notebook_cells(path)?;
    let python = std::env::var("MYNOVA_PYTHON").unwrap_or_else(|_| "python".to_string());
    let script = std::env::var("MYNOVA_NOTEBOOK_KERNEL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| Path::new("tools/notebook_kernel.py").to_path_buf());
    let mut kernel = mynova_notebook::Kernel::start(&python, &script)?;
    let mut results = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        if cell.kind != mynova_notebook::CellKind::Code {
            continue;
        }
        if let Some(limit) = limit {
            if index > limit {
                break;
            }
        }
        let output = kernel.execute(&cell.source)?;
        if !output.stdout.trim().is_empty() {
            texts.push(output.stdout.trim().to_string());
        }
        if let Some(value) = &output.result {
            texts.push(value.clone());
        }
        let error = output
            .error
            .map(|text| text.lines().last().unwrap_or(&text).to_string());
        if let Some(err) = &error {
            texts.push(format!("error: {err}"));
        }
        results.push(json!({
            "index": index,
            "stdout": output.stdout,
            "result": output.result,
            "error": error,
        }));
    }
    // 写 sidecar：GUI 轮询到后会直接显示 MCP 的执行结果。
    let sidecar = mynova_notebook::write_sidecar(path, &texts)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(serde_json::to_string_pretty(&json!({
        "cells": results,
        "sidecar": sidecar,
    }))?)
}

fn ipc_from_file() -> Option<(u16, String)> {
    let path = std::env::var("MYNOVA_NOTEBOOK_IPC_FILE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| ".mynova/notebook/ipc.json".to_string());
    let text = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let port = value["port"].as_u64()? as u16;
    let token = value["token"].as_str()?.to_string();
    Some((port, token))
}

fn notebook_gui_run_cell(port: u16, token: &str, index: usize) -> anyhow::Result<String> {
    use std::io::{BufRead, BufReader, Write};
    if port == 0 {
        anyhow::bail!("需要 port（MyNova 的 Notebook：启动本地内核服务）");
    }
    if token.is_empty() {
        anyhow::bail!("需要 token（STATE.notebook.ipc_token）");
    }
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port))
        .map_err(|err| anyhow::anyhow!("连接 127.0.0.1:{port} 失败：{err}"))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(15)));
    writeln!(
        stream,
        "{}",
        json!({"cmd": "run_cell", "token": token, "index": index})
    )?;
    stream.flush()?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    if reply.trim().is_empty() {
        anyhow::bail!("GUI 没有返回结果");
    }
    Ok(reply.trim().to_string())
}

fn notebook_outputs(path: &Path) -> anyhow::Result<String> {
    let sidecar = mynova_notebook::sidecar_path(path);
    if !sidecar.exists() {
        anyhow::bail!(
            "没有 sidecar（先在 MyNova 里执行 Notebook，或调用 notebook_run_*）：{}",
            sidecar.display()
        );
    }
    let text = std::fs::read_to_string(&sidecar)
        .map_err(|err| anyhow::anyhow!("读取 {} 失败：{err}", sidecar.display()))?;
    Ok(text)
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
        },
        {
            "name": "sandbox_run",
            "description": "Run untrusted WAT (WebAssembly text) inside Wasmtime with a fuel limit and NO WASI: no filesystem, network or env access; only mynova.log is available. Returns {ok,value,logs} or {ok:false,error}; traps (fuel/deadloop) are returned as structured errors.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "wat": { "type": "string" },
                    "function": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "integer" } }
                },
                "required": ["root", "wat"]
            }
        },
        {
            "name": "notebook_cells",
            "description": "List cells of a .py (py:percent) or .ipynb notebook.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "notebook_read_cell",
            "description": "Read one cell's source.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" },
                    "index": { "type": "integer" }
                },
                "required": ["path", "index"]
            }
        },
        {
            "name": "notebook_edit_cell",
            "description": "Replace one cell's source and save the notebook (keeps .py/.ipynb format).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" },
                    "index": { "type": "integer" },
                    "source": { "type": "string" }
                },
                "required": ["path", "index", "source"]
            }
        },
        {
            "name": "notebook_run_cell",
            "description": "Run code cells from 0 through index in a fresh kernel (deterministic prefix), return outputs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" },
                    "index": { "type": "integer" }
                },
                "required": ["path", "index"]
            }
        },
        {
            "name": "notebook_run_all",
            "description": "Run all code cells in a fresh kernel, return per-cell outputs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "notebook_outputs",
            "description": "Read the sidecar outputs (.mynova/notebook/<stem>/outputs.json) written by MyNova.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "notebook_gui_run_cell",
            "description": "Run a cell in the MyNova GUI's persistent kernel (true shared session). Start it with the Notebook：启动本地内核服务 command; port/token come from args, env MYNOVA_NOTEBOOK_IPC / MYNOVA_NOTEBOOK_IPC_TOKEN, or the IPC file .mynova/notebook/ipc.json (MYNOVA_NOTEBOOK_IPC_FILE). Connect only to 127.0.0.1.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "port": { "type": "integer" },
                    "token": { "type": "string" },
                    "index": { "type": "integer" }
                },
                "required": ["index"]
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
        "sandbox_run" => sandbox_run(args),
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
        "notebook_cells" => notebook_cells(&notebook_tool_path(Path::new(root), args)),
        "notebook_read_cell" => notebook_read_cell(
            &notebook_tool_path(Path::new(root), args),
            args["index"].as_u64().unwrap_or(0) as usize,
        ),
        "notebook_edit_cell" => notebook_edit_cell(
            &notebook_tool_path(Path::new(root), args),
            args["index"].as_u64().unwrap_or(0) as usize,
            args["source"].as_str().unwrap_or(""),
        ),
        "notebook_run_cell" => notebook_run(
            &notebook_tool_path(Path::new(root), args),
            Some(args["index"].as_u64().unwrap_or(0) as usize),
        ),
        "notebook_run_all" => notebook_run(&notebook_tool_path(Path::new(root), args), None),
        "notebook_outputs" => notebook_outputs(&notebook_tool_path(Path::new(root), args)),
        "notebook_gui_run_cell" => {
            let endpoint = std::env::var("MYNOVA_NOTEBOOK_IPC").ok();
            let file_ipc = ipc_from_file();
            let port = args["port"]
                .as_u64()
                .map(|value| value as u16)
                .or_else(|| {
                    endpoint
                        .as_deref()
                        .and_then(|value| value.rsplit(':').next())
                        .and_then(|value| value.parse::<u16>().ok())
                })
                .or_else(|| file_ipc.as_ref().map(|(port, _)| *port))
                .unwrap_or(0);
            let token = args["token"]
                .as_str()
                .map(str::to_string)
                .or_else(|| std::env::var("MYNOVA_NOTEBOOK_IPC_TOKEN").ok())
                .or_else(|| file_ipc.map(|(_, token)| token))
                .unwrap_or_default();
            notebook_gui_run_cell(
                port,
                &token,
                args["index"].as_u64().unwrap_or(0) as usize,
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

fn sandbox_run(args: &Value) -> anyhow::Result<String> {
    let wat = args["wat"].as_str().unwrap_or("");
    if wat.trim().is_empty() {
        anyhow::bail!("wat 不能为空");
    }
    let function = args["function"].as_str().unwrap_or("run");
    let ints: Vec<i32> = args["args"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_i64().map(|value| value as i32))
                .collect()
        })
        .unwrap_or_default();
    let sandbox = mynova_wasm::Sandbox::new()?;
    let result = match sandbox.run_wat(wat, function, &ints) {
        Ok(outcome) => serde_json::json!({
            "ok": true,
            "value": outcome.value,
            "logs": outcome.logs,
        }),
        Err(err) => serde_json::json!({
            "ok": false,
            "error": format!("{err:#}"),
        }),
    };
    if let Some(root) = args["root"].as_str() {
        let dir = Path::new(root).join(".mynova");
        let _ = std::fs::create_dir_all(&dir);
        let line = serde_json::json!({
            "event": "sandbox_run",
            "function": function,
            "ok": result["ok"].as_bool().unwrap_or(false),
            "at": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0),
        });
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("audit.log"))
        {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
    }
    Ok(result.to_string())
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
        assert_eq!(tools.len(), 11);
        assert!(tools.iter().any(|tool| tool["name"] == "task_run"));
        assert!(tools.iter().any(|tool| tool["name"] == "notebook_cells"));
        assert!(tools.iter().any(|tool| tool["name"] == "notebook_gui_run_cell"));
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
    fn notebook_tools_edit_read_and_outputs() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let root = temp_root();
        let file = root.join("cells.py");
        std::fs::write(&file, "# %%\na = 1\na\n\n# %%\nprint(a)\n").unwrap();

        let list = call_notebook(&root, "notebook_cells", json!({}));
        let text = response_text(&list);
        assert!(text.contains("\"index\": 0"));
        assert!(text.contains("\"kind\": \"code\""));

        let read = call_notebook(&root, "notebook_read_cell", json!({"index": 1}));
        assert!(response_text(&read).contains("print(a)"));

        let edit = call_notebook(
            &root,
            "notebook_edit_cell",
            json!({"index": 1, "source": "print(2)"}),
        );
        assert!(response_text(&edit).contains("\"ok\": true"));
        assert!(std::fs::read_to_string(&file).unwrap().contains("print(2)"));

        let outputs = call_notebook(&root, "notebook_outputs", json!({}));
        assert_eq!(outputs["result"]["isError"], true);
        cleanup(&root);
    }

    #[test]
    fn notebook_gui_run_cell_talks_to_local_server() {
        use std::io::{BufRead, BufReader, Write};
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            assert!(line.contains("run_cell"));
            assert!(line.contains("\"token\":\"tok-env\""));
            writeln!(stream, "{{\"ok\":true,\"result\":\"7\"}}").unwrap();
        });
        let endpoint = format!("127.0.0.1:{port}");
        let _endpoint = EnvGuard::set("MYNOVA_NOTEBOOK_IPC", Some(&endpoint));
        let _token = EnvGuard::set("MYNOVA_NOTEBOOK_IPC_TOKEN", Some("tok-env"));
        let response = handle(&json!({
            "jsonrpc": "2.0", "id": 11, "method": "tools/call",
            "params": {"name": "notebook_gui_run_cell", "arguments": {"index": 0}}
        }))
        .unwrap();
        assert!(response_text(&response).contains("\"ok\":true"));
        server.join().unwrap();
    }

    #[test]
    fn notebook_gui_run_cell_reads_ipc_file() {
        use std::io::{BufRead, BufReader, Write};
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            assert!(line.contains("\"token\":\"file-tok\""));
            writeln!(stream, "{{\"ok\":true,\"result\":\"file\"}}").unwrap();
        });
        let root = temp_root();
        let file = root.join("ipc.json");
        std::fs::write(&file, format!("{{\"port\":{port},\"token\":\"file-tok\"}}")).unwrap();
        let file_text = file.to_string_lossy().to_string();
        let _endpoint = EnvGuard::set("MYNOVA_NOTEBOOK_IPC", None);
        let _token = EnvGuard::set("MYNOVA_NOTEBOOK_IPC_TOKEN", None);
        let _file = EnvGuard::set("MYNOVA_NOTEBOOK_IPC_FILE", Some(&file_text));
        let response = handle(&json!({
            "jsonrpc": "2.0", "id": 12, "method": "tools/call",
            "params": {"name": "notebook_gui_run_cell", "arguments": {"index": 0}}
        }))
        .unwrap();
        assert!(response_text(&response).contains("\"ok\":true"));
        server.join().unwrap();
        cleanup(&root);
    }

    #[test]
    fn notebook_run_all_uses_kernel() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let python_ok = std::process::Command::new("python")
            .args(["-c", "pass"])
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if !python_ok {
            return;
        }
        let root = temp_root();
        let file = root.join("cells.py");
        std::fs::write(&file, "# %%\na = 41\na + 1\n\n# %%\nprint('mcp-ok')\n").unwrap();
        let kernel = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/notebook_kernel.py")
            .canonicalize()
            .unwrap();
        let kernel_text = kernel.to_string_lossy().to_string();
        let _env = EnvGuard::set("MYNOVA_NOTEBOOK_KERNEL", Some(&kernel_text));
        let response = call_notebook(&root, "notebook_run_all", json!({}));
        let text = response_text(&response);
        assert!(text.contains("mcp-ok") && text.contains("42"), "{text}");
        let sidecar = mynova_notebook::sidecar_path(&file);
        assert!(sidecar.exists(), "sidecar 未写：{}", sidecar.display());
        assert!(std::fs::read_to_string(&sidecar).unwrap().contains("mcp-ok"));
        cleanup(&root);
    }

    fn call_notebook(root: &Path, name: &str, extra: Value) -> Value {
        let mut arguments = json!({
            "root": root.to_string_lossy(),
            "path": "cells.py"
        });
        if let Some(object) = extra.as_object() {
            for (key, value) in object {
                arguments[key] = value.clone();
            }
        }
        handle(&json!({
            "jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        }))
        .unwrap()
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

    #[test]
    fn sandbox_run_returns_value_and_logs() {
        let wat = r#"(module
  (import "mynova" "log" (func $log (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "hi")
  (func (export "run") (result i32)
    (call $log (i32.const 0) (i32.const 2))
    (i32.const 42)))"#;
        let out = sandbox_run(&json!({ "wat": wat })).expect("sandbox_run");
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["ok"], true);
        assert_eq!(value["value"], 42);
        assert_eq!(value["logs"][0], "hi");
    }

    #[test]
    fn sandbox_run_traps_dead_loop_as_structured_error() {
        let wat = r#"(module (func (export "run") (result i32)
            (loop $l (br $l))
            (i32.const 0)))"#;
        let out = sandbox_run(&json!({ "wat": wat })).expect("sandbox_run");
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["ok"], false);
        assert!(value["error"].as_str().unwrap_or("").to_lowercase().contains("fuel"));
    }
}
