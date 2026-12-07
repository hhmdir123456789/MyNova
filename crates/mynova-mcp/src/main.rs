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
use std::sync::Mutex;

static AGENT_STATE_LOCK: Mutex<()> = Mutex::new(());
static AUDIT_LOCK: Mutex<()> = Mutex::new(());

fn main() {
    if let Ok(addr) = std::env::var("MYNOVA_MCP_HTTP") {
        if let Err(err) = run_http(&addr) {
            eprintln!("mynova-mcp http: {err:#}");
            std::process::exit(1);
        }
        return;
    }
    let stdin = io::stdin();
    let stdout = std::sync::Arc::new(std::sync::Mutex::new(io::stdout()));
    let mut handles = Vec::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let stdout = std::sync::Arc::clone(&stdout);
        handles.push(std::thread::spawn(move || {
            if let Some(response) = handle(&request) {
                let mut output = stdout.lock().unwrap();
                let _ = writeln!(output, "{response}");
                let _ = output.flush();
            }
        }));
    }
    for handle in handles {
        let _ = handle.join();
    }
}

fn token_ok(expected: &str, header: &str) -> bool {
    let got = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
        .unwrap_or("");
    if expected.len() != got.len() {
        return false;
    }
    expected
        .bytes()
        .zip(got.bytes())
        .fold(0u8, |acc, (left, right)| acc | (left ^ right))
        == 0
}

fn read_http_request(stream: &mut std::net::TcpStream) -> anyhow::Result<(String, String, Vec<u8>)> {
    use std::io::Read;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            anyhow::bail!("empty request");
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > 128 * 1024 {
            anyhow::bail!("header too large");
        }
        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            header_end = index + 4;
            break;
        }
    }
    let header_text = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut content_length = 0usize;
    let mut auth = String::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name == "content-length" {
                content_length = value.parse().unwrap_or(0);
            } else if name == "authorization" {
                auth = value.to_string();
            }
        }
    }
    if content_length > 1024 * 1024 {
        anyhow::bail!("body too large");
    }
    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);
    Ok((format!("{method} {path}"), auth, body))
}

fn write_http(stream: &mut std::net::TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.as_bytes().len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn run_http(addr: &str) -> anyhow::Result<()> {
    use std::net::TcpListener;
    let token = std::env::var("MYNOVA_MCP_TOKEN").unwrap_or_default();
    if token.trim().is_empty() {
        anyhow::bail!("MYNOVA_MCP_TOKEN 必须设置（HTTP 模式拒绝无认证）");
    }
    let listener = TcpListener::bind(addr)?;
    let local = listener.local_addr()?;
    if !local.ip().is_loopback() {
        anyhow::bail!("只允许绑定 loopback（当前 {}）", local.ip());
    }
    eprintln!("mynova-mcp http listening on http://{local}/mcp");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let token = token.clone();
        std::thread::spawn(move || {
            let Ok((request_line, auth, body)) = read_http_request(&mut stream) else {
                write_http(&mut stream, "400 Bad Request", "{\"error\":\"bad request\"}");
                return;
            };
            if request_line == "GET /health" {
                write_http(&mut stream, "200 OK", "{\"ok\":true}");
                return;
            }
            if request_line != "POST /mcp" {
                write_http(&mut stream, "404 Not Found", "{\"error\":\"not found\"}");
                return;
            }
            if !token_ok(&token, &auth) {
                write_http(&mut stream, "401 Unauthorized", "{\"error\":\"unauthorized\"}");
                return;
            }
            let Ok(request) = serde_json::from_slice::<Value>(&body) else {
                write_http(&mut stream, "400 Bad Request", "{\"error\":\"invalid json\"}");
                return;
            };
            match handle(&request) {
                Some(response) => write_http(&mut stream, "200 OK", &response.to_string()),
                None => write_http(&mut stream, "200 OK", "{}"),
            }
        });
    }
    Ok(())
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
            "name": "agent_propose_patch",
            "description": "Stage a file change as a proposal (never writes the project file). Path must stay inside root; content size <= 1 MiB. Human/agent applies it later with agent_apply_patch + authorized=true. Audit under <root>/.mynova/audit.log.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "reason": { "type": "string" }
                },
                "required": ["root", "path", "content"]
            }
        },
        {
            "name": "agent_list_patches",
            "description": "List staged agent proposals under <root>/.mynova/agent/proposals.",
            "inputSchema": {
                "type": "object",
                "properties": { "root": { "type": "string" } },
                "required": ["root"]
            }
        },
        {
            "name": "agent_apply_patch",
            "description": "Apply one staged proposal to the project (atomic write); requires authorized=true and is rejected when MYNOVA_MCP_READONLY=1. Path is re-validated against the project root. Audited.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "id": { "type": "string" },
                    "authorized": { "type": "boolean" },
                    "force": { "type": "boolean" }
                },
                "required": ["root", "id", "authorized"]
            }
        },
        {
            "name": "agent_propose_batch",
            "description": "Stage a multi-file change set atomically (all-or-nothing). Each file gets a base_sha256; nothing is written to the project until agent_apply_batch + authorized=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "reason": { "type": "string" },
                    "files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "content": { "type": "string" }
                            },
                            "required": ["path", "content"]
                        }
                    }
                },
                "required": ["root", "files"]
            }
        },
        {
            "name": "agent_apply_batch",
            "description": "Apply a staged batch atomically: re-check every base_sha256 and lock, back up all originals, then write all files; on any failure restore originals. Requires authorized=true and rejects readonly mode.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "id": { "type": "string" },
                    "authorized": { "type": "boolean" },
                    "force": { "type": "boolean" }
                },
                "required": ["root", "id", "authorized"]
            }
        },
        {
            "name": "agent_reject_patch",
            "description": "Drop one staged proposal without touching the project file.",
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
            "name": "agent_lock_file",
            "description": "Acquire an advisory file lock for multi-agent coordination (stored under <root>/.mynova/agent/locks.json). Other owners cannot lock the same path until unlock/expiry; agent_apply_patch refuses locked paths.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" },
                    "owner": { "type": "string" },
                    "ttl_ms": { "type": "integer" }
                },
                "required": ["root", "path", "owner"]
            }
        },
        {
            "name": "agent_unlock_file",
            "description": "Release an advisory file lock owned by the given owner.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" },
                    "owner": { "type": "string" }
                },
                "required": ["root", "path", "owner"]
            }
        },
        {
            "name": "agent_list_locks",
            "description": "List active advisory file locks (expired entries are pruned).",
            "inputSchema": {
                "type": "object",
                "properties": { "root": { "type": "string" } },
                "required": ["root"]
            }
        },
        {
            "name": "agent_read_file",
            "description": "Read one project file through the path jail (relative path only, no .., <=64 KiB). Read-only virtual-FS entry for agents; writes must go through agent_propose_patch.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["root", "path"]
            }
        },
        {
            "name": "agent_register",
            "description": "Register/update an agent in <root>/.mynova/agent/agents.json (name, role, status). Used by the Agent board.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "name": { "type": "string" },
                    "role": { "type": "string" },
                    "status": { "type": "string" }
                },
                "required": ["root", "name"]
            }
        },
        {
            "name": "agent_update",
            "description": "Update an agent's status/task (heartbeat) in the Agent board.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "name": { "type": "string" },
                    "status": { "type": "string" },
                    "task": { "type": "string" }
                },
                "required": ["root", "name"]
            }
        },
        {
            "name": "agent_board",
            "description": "Return the Agent board: registered agents, pending proposals and active file locks.",
            "inputSchema": {
                "type": "object",
                "properties": { "root": { "type": "string" } },
                "required": ["root"]
            }
        },
        {
            "name": "code_index_build",
            "description": "Scan the project for Python/Rust symbols (def/class/fn/struct/enum/trait) and write a lightweight index to <root>/.mynova/index/symbols.json. Skips .git/target/.mynova/node_modules/venv dirs.",
            "inputSchema": {
                "type": "object",
                "properties": { "root": { "type": "string" } },
                "required": ["root"]
            }
        },
        {
            "name": "code_index_search",
            "description": "Search the lightweight code index by symbol/path substring; returns path, line, name, kind.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["root", "query"]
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
        "agent_propose_patch" => agent_propose_patch(args),
        "agent_list_patches" => agent_list_patches(args),
        "agent_apply_patch" => agent_apply_patch(args),
        "agent_propose_batch" => agent_propose_batch(args),
        "agent_apply_batch" => agent_apply_batch(args),
        "agent_reject_patch" => agent_reject_patch(args),
        "agent_lock_file" => agent_lock_file(args),
        "agent_unlock_file" => agent_unlock_file(args),
        "agent_list_locks" => agent_list_locks(args),
        "agent_read_file" => agent_read_file(args),
        "agent_register" => agent_register(args),
        "agent_update" => agent_update(args),
        "agent_board" => agent_board(args),
        "code_index_build" => code_index_build(args),
        "code_index_search" => code_index_search(args),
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
    let run = match args["root"].as_str() {
        Some(root) => sandbox.run_wat_in_root(wat, function, &ints, Path::new(root)),
        None => sandbox.run_wat(wat, function, &ints),
    };
    let result = match run {
        Ok(outcome) => serde_json::json!({
            "ok": true,
            "value": outcome.value,
            "logs": outcome.logs,
            "fuel_used": outcome.fuel_used,
            "fuel_limit": outcome.fuel_limit,
            "memory_bytes": outcome.memory_bytes,
            "staged": outcome.staged,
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

fn audit_json(root: &Path, value: Value) {
    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let dir = root.join(".mynova");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.log"))
    {
        use std::io::Write;
        let _ = writeln!(file, "{value}");
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn proposal_dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("agent").join("proposals")
}

fn proposal_path(root: &Path, id: &str) -> anyhow::Result<PathBuf> {
    if id.is_empty()
        || !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        anyhow::bail!("非法提案 id");
    }
    Ok(proposal_dir(root).join(format!("{id}.json")))
}

/// 拒绝绝对路径/`..`/盘符，并确保已存在的祖先 canonicalize 后仍在 root 内。
fn jailed_path(root: &Path, relative: &str) -> anyhow::Result<PathBuf> {
    use std::path::Component;
    if relative.trim().is_empty() {
        anyhow::bail!("path 不能为空");
    }
    if relative.contains(':') {
        anyhow::bail!("拒绝盘符/绝对路径（{relative}）");
    }
    let rel = Path::new(relative);
    if rel.is_absolute() {
        anyhow::bail!("拒绝绝对路径");
    }
    for component in rel.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => anyhow::bail!("拒绝路径穿越（{relative}）"),
        }
    }
    let root_canon = root
        .canonicalize()
        .map_err(|err| anyhow::anyhow!("项目根不可用: {err}"))?;
    let target = root_canon.join(rel);
    if target.exists() {
        let target_canon = target
            .canonicalize()
            .map_err(|err| anyhow::anyhow!("目标路径不可用: {err}"))?;
        if !target_canon.starts_with(&root_canon) {
            anyhow::bail!("拒绝写出项目根（符号链接/挂载点）");
        }
        return Ok(target_canon);
    }
    let mut ancestor = target.parent().unwrap_or(&root_canon).to_path_buf();
    loop {
        if ancestor.exists() {
            let canon = ancestor
                .canonicalize()
                .map_err(|err| anyhow::anyhow!("路径不可用: {err}"))?;
            if !canon.starts_with(&root_canon) {
                anyhow::bail!("拒绝写出项目根");
            }
            break;
        }
        match ancestor.parent() {
            Some(parent) => ancestor = parent.to_path_buf(),
            None => break,
        }
    }
    Ok(target)
}

fn agent_propose_patch(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let relative = args["path"].as_str().unwrap_or("");
    let content = args["content"].as_str().unwrap_or("");
    if content.len() > 1024 * 1024 {
        anyhow::bail!("content 超过 1 MiB 上限");
    }
    jailed_path(root, relative)?;
    let id = format!(
        "{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0),
        std::process::id()
    );
    let dir = proposal_dir(root);
    std::fs::create_dir_all(&dir)?;
    let base_sha256 = std::fs::read(jailed_path(root, relative)?)
        .ok()
        .map(|bytes| sha256_hex(&bytes))
        .unwrap_or_default();
    let proposal = json!({
        "id": id,
        "path": relative,
        "content": content,
        "reason": args["reason"].as_str().unwrap_or(""),
        "base_sha256": base_sha256,
        "created_at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    });
    std::fs::write(proposal_path(root, &id)?, serde_json::to_vec_pretty(&proposal)?)?;
    audit_json(
        root,
        json!({"event":"agent_propose_patch","id":id,"path":relative,"bytes":content.len()}),
    );
    Ok(json!({"ok": true, "id": id, "path": relative, "bytes": content.len()}).to_string())
}

fn agent_list_patches(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let dir = proposal_dir(root);
    let mut proposals = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(value) = serde_json::from_str::<Value>(&text) {
                    proposals.push(value);
                }
            }
        }
    }
    Ok(json!({"ok": true, "proposals": proposals}).to_string())
}

fn load_proposal(root: &Path, id: &str) -> anyhow::Result<Value> {
    let path = proposal_path(root, id)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|err| anyhow::anyhow!("找不到提案 {id}: {err}"))?;
    Ok(serde_json::from_str(&text)?)
}

fn agent_apply_patch(args: &Value) -> anyhow::Result<String> {
    if std::env::var("MYNOVA_MCP_READONLY").as_deref() == Ok("1") {
        anyhow::bail!("MCP is read-only");
    }
    if args["authorized"].as_bool() != Some(true) {
        anyhow::bail!("需要 authorized=true 才能落盘");
    }
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let id = args["id"].as_str().unwrap_or("");
    let proposal = load_proposal(root, id)?;
    let relative = proposal["path"].as_str().unwrap_or("");
    let content = proposal["content"].as_str().unwrap_or("");
    let base_sha256 = proposal["base_sha256"].as_str().unwrap_or("");
    let target = jailed_path(root, relative)?;
    let force = args["force"].as_bool() == Some(true);
    if !force {
        if base_sha256.is_empty() && target.exists() {
            anyhow::bail!("提案基于“文件不存在”，但目标现在已存在；请重新生成提案");
        }
        if !base_sha256.is_empty() {
            let current = std::fs::read(&target).unwrap_or_default();
            if sha256_hex(&current) != base_sha256 {
                anyhow::bail!("目标文件在提案生成后已变化；请重新生成 diff（或显式 force）");
            }
        }
    }
    if let Some((_, owner, _)) = load_locks(root)
        .into_iter()
        .find(|(path, _, _)| path == relative)
    {
        anyhow::bail!("文件当前被 {owner} 锁定，先 unlock 再 apply");
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension(format!(
        "mynova-tmp-{}",
        std::process::id()
    ));
    std::fs::write(&tmp, content)?;
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    std::fs::rename(&tmp, &target)?;
    audit_json(
        root,
        json!({"event":"agent_apply_patch","id":id,"path":relative,"bytes":content.len()}),
    );
    let _ = std::fs::remove_file(proposal_path(root, id)?);
    Ok(json!({"ok": true, "id": id, "path": relative, "bytes": content.len()}).to_string())
}

fn batches_dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("agent").join("batches")
}

fn batch_path(root: &Path, id: &str) -> anyhow::Result<PathBuf> {
    if id.is_empty()
        || !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        anyhow::bail!("非法 batch id");
    }
    Ok(batches_dir(root).join(format!("{id}.json")))
}

fn agent_propose_batch(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let files = args["files"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("files 必须是数组"))?;
    if files.is_empty() || files.len() > 50 {
        anyhow::bail!("files 数量必须在 1..=50");
    }
    let mut staged = Vec::new();
    let mut total = 0usize;
    for item in files {
        let relative = item["path"].as_str().unwrap_or("");
        let content = item["content"].as_str().unwrap_or("");
        total += content.len();
        if content.len() > 1024 * 1024 {
            anyhow::bail!("单个文件超过 1 MiB: {relative}");
        }
        let target = jailed_path(root, relative)?;
        let base_sha256 = std::fs::read(target)
            .ok()
            .map(|bytes| sha256_hex(&bytes))
            .unwrap_or_default();
        staged.push(json!({
            "path": relative,
            "content": content,
            "base_sha256": base_sha256,
        }));
    }
    if total > 4 * 1024 * 1024 {
        anyhow::bail!("batch 总大小超过 4 MiB");
    }
    let id = format!(
        "{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0),
        std::process::id()
    );
    std::fs::create_dir_all(batches_dir(root))?;
    let payload = json!({
        "id": id,
        "reason": args["reason"].as_str().unwrap_or(""),
        "files": staged,
        "created_at": now_secs(),
    });
    std::fs::write(batch_path(root, &id)?, serde_json::to_vec_pretty(&payload)?)?;
    audit_json(
        root,
        json!({"event":"agent_propose_batch","id":id,"files":payload["files"].as_array().map(|items| items.len()).unwrap_or(0)}),
    );
    Ok(json!({"ok": true, "id": id, "files": files.len()}).to_string())
}

fn agent_apply_batch(args: &Value) -> anyhow::Result<String> {
    if std::env::var("MYNOVA_MCP_READONLY").as_deref() == Ok("1") {
        anyhow::bail!("MCP is read-only");
    }
    if args["authorized"].as_bool() != Some(true) {
        anyhow::bail!("需要 authorized=true 才能落盘");
    }
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let id = args["id"].as_str().unwrap_or("");
    let path = batch_path(root, id)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|err| anyhow::anyhow!("找不到 batch {id}: {err}"))?;
    let payload: Value = serde_json::from_str(&text)?;
    let files = payload["files"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("batch 缺少 files"))?;
    let force = args["force"].as_bool() == Some(true);
    let locks = load_locks(root);
    let mut targets = Vec::new();
    for item in files {
        let relative = item["path"].as_str().unwrap_or("");
        let content = item["content"].as_str().unwrap_or("");
        let base = item["base_sha256"].as_str().unwrap_or("");
        let target = jailed_path(root, relative)?;
        if !force {
            if base.is_empty() && target.exists() {
                anyhow::bail!("{relative} 提案时不存在，但现在已存在");
            }
            if !base.is_empty() {
                let current = std::fs::read(&target).unwrap_or_default();
                if sha256_hex(&current) != base {
                    anyhow::bail!("{relative} 在提案后已变化，拒绝 batch");
                }
            }
        }
        if let Some((_, owner, _)) = locks.iter().find(|(locked, _, _)| locked == relative) {
            anyhow::bail!("{relative} 被 {owner} 锁定");
        }
        targets.push((target, content.to_string(), relative.to_string()));
    }

    let txn = root.join(".mynova").join("agent").join("txn").join(id);
    std::fs::create_dir_all(&txn)?;
    let mut backups: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    for (index, (target, _, relative)) in targets.iter().enumerate() {
        let backup = txn.join(index.to_string());
        let original = std::fs::read(target).ok();
        if let Some(data) = &original {
            std::fs::write(&backup, data)?;
        }
        backups.push((target.clone(), original));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temp = target.with_extension("mynova-batch-tmp");
        if let Err(err) = std::fs::write(&temp, targets[index].1.as_str())
            .and_then(|()| std::fs::rename(&temp, target))
        {
            let _ = std::fs::remove_file(&temp);
            for (target, original) in backups.iter().rev() {
                match original {
                    Some(data) => {
                        let _ = std::fs::write(target, data);
                    }
                    None => {
                        let _ = std::fs::remove_file(target);
                    }
                }
            }
            anyhow::bail!("batch 写入 {relative} 失败并已回滚: {err}");
        }
    }
    audit_json(
        root,
        json!({"event":"agent_apply_batch","id":id,"files":targets.len()}),
    );
    let _ = std::fs::remove_file(path);
    Ok(json!({"ok": true, "id": id, "files": targets.len()}).to_string())
}

fn agent_reject_patch(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let id = args["id"].as_str().unwrap_or("");
    let path = proposal_path(root, id)?;
    std::fs::remove_file(&path).map_err(|err| anyhow::anyhow!("删除提案失败: {err}"))?;
    audit_json(root, json!({"event":"agent_reject_patch","id":id}));
    Ok(json!({"ok": true, "id": id}).to_string())
}

fn locks_path(root: &Path) -> PathBuf {
    root.join(".mynova").join("agent").join("locks.json")
}

fn load_locks(root: &Path) -> Vec<(String, String, u64)> {
    let Ok(text) = std::fs::read_to_string(locks_path(root)) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    value["locks"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let path = item["path"].as_str()?.to_string();
                    let owner = item["owner"].as_str()?.to_string();
                    let expires_at = item["expires_at"].as_u64().unwrap_or(0);
                    if expires_at > now {
                        Some((path, owner, expires_at))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn save_locks(root: &Path, locks: &[(String, String, u64)]) {
    let dir = root.join(".mynova").join("agent");
    let _ = std::fs::create_dir_all(&dir);
    let items: Vec<Value> = locks
        .iter()
        .map(|(path, owner, expires_at)| {
            json!({"path": path, "owner": owner, "expires_at": expires_at})
        })
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&json!({"locks": items})) {
        let _ = std::fs::write(locks_path(root), text);
    }
}

fn agent_lock_file(args: &Value) -> anyhow::Result<String> {
    let _guard = AGENT_STATE_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let relative = args["path"].as_str().unwrap_or("");
    let owner = args["owner"].as_str().unwrap_or("");
    if owner.trim().is_empty() {
        anyhow::bail!("owner 不能为空");
    }
    jailed_path(root, relative)?;
    let ttl_ms = args["ttl_ms"].as_u64().unwrap_or(60_000).clamp(1_000, 3_600_000);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let mut locks = load_locks(root);
    if let Some((_, held_by, _)) = locks
        .iter()
        .find(|(path, held_by, _)| path == relative && held_by != owner)
    {
        anyhow::bail!("文件已被 {held_by} 锁定");
    }
    locks.retain(|(path, held_by, _)| !(path == relative && held_by == owner));
    locks.push((
        relative.to_string(),
        owner.to_string(),
        now + (ttl_ms / 1000).max(1),
    ));
    save_locks(root, &locks);
    audit_json(
        root,
        json!({"event":"agent_lock_file","path":relative,"owner":owner,"ttl_ms":ttl_ms}),
    );
    Ok(json!({"ok": true, "path": relative, "owner": owner, "ttl_ms": ttl_ms}).to_string())
}

fn agent_unlock_file(args: &Value) -> anyhow::Result<String> {
    let _guard = AGENT_STATE_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let relative = args["path"].as_str().unwrap_or("");
    let owner = args["owner"].as_str().unwrap_or("");
    let mut locks = load_locks(root);
    let before = locks.len();
    locks.retain(|(path, held_by, _)| !(path == relative && held_by == owner));
    if locks.len() == before {
        anyhow::bail!("没有由 {owner} 持有的锁");
    }
    save_locks(root, &locks);
    audit_json(
        root,
        json!({"event":"agent_unlock_file","path":relative,"owner":owner}),
    );
    Ok(json!({"ok": true, "path": relative, "owner": owner}).to_string())
}

fn agent_list_locks(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let locks = load_locks(root);
    let items: Vec<Value> = locks
        .iter()
        .map(|(path, owner, expires_at)| {
            json!({"path": path, "owner": owner, "expires_at": expires_at})
        })
        .collect();
    Ok(json!({"ok": true, "locks": items}).to_string())
}

fn agent_read_file(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let relative = args["path"].as_str().unwrap_or("");
    let target = jailed_path(root, relative)?;
    let data = std::fs::read(&target)
        .map_err(|err| anyhow::anyhow!("读取 {relative} 失败: {err}"))?;
    if data.len() > 64 * 1024 {
        anyhow::bail!("文件超过 64 KiB 读取上限");
    }
    let content = String::from_utf8_lossy(&data).to_string();
    Ok(json!({"ok": true, "path": relative, "bytes": data.len(), "content": content}).to_string())
}

fn agents_path(root: &Path) -> PathBuf {
    root.join(".mynova").join("agent").join("agents.json")
}

fn load_agents(root: &Path) -> Vec<Value> {
    let Ok(text) = std::fs::read_to_string(agents_path(root)) else {
        return Vec::new();
    };
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|value| value["agents"].as_array().cloned())
        .unwrap_or_default()
}

fn save_agents(root: &Path, agents: &[Value]) {
    let dir = root.join(".mynova").join("agent");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string_pretty(&json!({"agents": agents})) {
        let _ = std::fs::write(agents_path(root), text);
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn agent_register(args: &Value) -> anyhow::Result<String> {
    let _guard = AGENT_STATE_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let name = args["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        anyhow::bail!("name 不能为空");
    }
    let role = args["role"].as_str().unwrap_or("agent");
    let status = args["status"].as_str().unwrap_or("idle");
    let mut agents = load_agents(root);
    agents.retain(|agent| agent["name"].as_str() != Some(name));
    agents.push(json!({
        "name": name,
        "role": role,
        "status": status,
        "task": "",
        "updated_at": now_secs(),
    }));
    save_agents(root, &agents);
    audit_json(root, json!({"event":"agent_register","name":name,"role":role}));
    Ok(json!({"ok": true, "name": name, "role": role, "status": status}).to_string())
}

fn agent_update(args: &Value) -> anyhow::Result<String> {
    let _guard = AGENT_STATE_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let name = args["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        anyhow::bail!("name 不能为空");
    }
    let mut agents = load_agents(root);
    let mut found = false;
    for agent in agents.iter_mut() {
        if agent["name"].as_str() == Some(name) {
            if let Some(status) = args["status"].as_str() {
                agent["status"] = json!(status);
            }
            if let Some(task) = args["task"].as_str() {
                agent["task"] = json!(task);
            }
            agent["updated_at"] = json!(now_secs());
            found = true;
        }
    }
    if !found {
        agents.push(json!({
            "name": name,
            "role": args["role"].as_str().unwrap_or("agent"),
            "status": args["status"].as_str().unwrap_or("idle"),
            "task": args["task"].as_str().unwrap_or(""),
            "updated_at": now_secs(),
        }));
    }
    save_agents(root, &agents);
    Ok(json!({"ok": true, "name": name}).to_string())
}

fn agent_board(args: &Value) -> anyhow::Result<String> {
    let _guard = AGENT_STATE_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let agents = load_agents(root);
    let mut proposals = Vec::new();
    if let Ok(entries) = std::fs::read_dir(proposal_dir(root)) {
        for entry in entries.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path()) {
                if let Ok(value) = serde_json::from_str::<Value>(&text) {
                    proposals.push(json!({
                        "id": value["id"],
                        "path": value["path"],
                        "bytes": value["content"].as_str().map(|c| c.len()).unwrap_or(0),
                    }));
                }
            }
        }
    }
    let locks: Vec<Value> = load_locks(root)
        .into_iter()
        .map(|(path, owner, expires_at)| {
            json!({"path": path, "owner": owner, "expires_at": expires_at})
        })
        .collect();
    Ok(json!({"ok": true, "agents": agents, "proposals": proposals, "locks": locks}).to_string())
}

fn index_dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("index")
}

fn skip_index_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "target" | ".mynova" | "node_modules" | ".venv" | "venv" | "dist"
    )
}

fn extract_symbols(relative: &str, text: &str, out: &mut Vec<Value>) {
    let python = relative.ends_with(".py");
    let rust = relative.ends_with(".rs");
    if !python && !rust {
        return;
    }
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let (kind, rest) = if python && trimmed.starts_with("class ") {
            ("class", &trimmed[6..])
        } else if python && trimmed.starts_with("def ") {
            ("def", &trimmed[4..])
        } else if python && trimmed.starts_with("async def ") {
            ("def", &trimmed[10..])
        } else if rust && trimmed.starts_with("pub fn ") {
            ("fn", &trimmed[7..])
        } else if rust && trimmed.starts_with("fn ") {
            ("fn", &trimmed[3..])
        } else if rust && trimmed.starts_with("pub struct ") {
            ("struct", &trimmed[11..])
        } else if rust && trimmed.starts_with("struct ") {
            ("struct", &trimmed[7..])
        } else if rust && trimmed.starts_with("pub enum ") {
            ("enum", &trimmed[9..])
        } else if rust && trimmed.starts_with("enum ") {
            ("enum", &trimmed[5..])
        } else if rust && trimmed.starts_with("pub trait ") {
            ("trait", &trimmed[10..])
        } else if rust && trimmed.starts_with("trait ") {
            ("trait", &trimmed[6..])
        } else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        out.push(json!({
            "path": relative.replace('\\', "/"),
            "line": index + 1,
            "name": name,
            "kind": kind,
        }));
    }
}

fn scan_index(dir: &Path, root: &Path, out: &mut Vec<Value>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if skip_index_dir(name) {
                continue;
            }
            scan_index(&path, root, out);
        } else if let Ok(relative) = path.strip_prefix(root) {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if text.len() <= 2 * 1024 * 1024 {
                    extract_symbols(&relative.to_string_lossy(), &text, out);
                }
            }
        }
    }
}

fn code_index_build(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let root_canon = root
        .canonicalize()
        .map_err(|err| anyhow::anyhow!("项目根不可用: {err}"))?;
    let mut symbols = Vec::new();
    scan_index(&root_canon, &root_canon, &mut symbols);
    let dir = index_dir(root);
    std::fs::create_dir_all(&dir)?;
    let payload = json!({
        "generated_at": now_secs(),
        "symbols": symbols,
    });
    std::fs::write(
        dir.join("symbols.json"),
        serde_json::to_vec_pretty(&payload)?,
    )?;
    audit_json(
        root,
        json!({"event":"code_index_build","symbols":payload["symbols"].as_array().map(|items| items.len()).unwrap_or(0)}),
    );
    Ok(json!({
        "ok": true,
        "symbols": payload["symbols"].as_array().map(|items| items.len()).unwrap_or(0),
        "path": ".mynova/index/symbols.json",
    })
    .to_string())
}

fn code_index_search(args: &Value) -> anyhow::Result<String> {
    let root = Path::new(args["root"].as_str().unwrap_or("."));
    let query = args["query"].as_str().unwrap_or("").trim().to_lowercase();
    if query.is_empty() {
        anyhow::bail!("query 不能为空");
    }
    let limit = args["limit"].as_u64().unwrap_or(10).clamp(1, 50) as usize;
    let text = std::fs::read_to_string(index_dir(root).join("symbols.json"))
        .map_err(|err| anyhow::anyhow!("请先 code_index_build：{err}"))?;
    let value: Value = serde_json::from_str(&text)?;
    let mut hits: Vec<Value> = value["symbols"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    let name = item["name"].as_str().unwrap_or("").to_lowercase();
                    let path = item["path"].as_str().unwrap_or("").to_lowercase();
                    name.contains(&query) || path.contains(&query)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    hits.sort_by_key(|item| {
        let name = item["name"].as_str().unwrap_or("").to_lowercase();
        (!name.starts_with(&query), name, item["path"].as_str().unwrap_or("").to_string())
    });
    hits.truncate(limit);
    Ok(json!({"ok": true, "query": query, "hits": hits}).to_string())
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
        assert_eq!(tools.len(), 26);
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

    #[test]
    fn batch_apply_is_all_or_nothing() {
        let _lock = test_lock();
        let root = temp_root();
        std::fs::write(root.join("a.txt"), "a0\n").unwrap();
        std::fs::write(root.join("b.txt"), "b0\n").unwrap();
        let root_s = root.to_string_lossy().to_string();
        let proposed = agent_propose_batch(&json!({
            "root": root_s,
            "files": [
                {"path": "a.txt", "content": "a1\n"},
                {"path": "b.txt", "content": "b1\n"}
            ]
        })).unwrap();
        let id = serde_json::from_str::<Value>(&proposed).unwrap()["id"].clone();
        std::fs::write(root.join("b.txt"), "changed\n").unwrap();
        let stale = agent_apply_batch(&json!({
            "root": root_s, "id": id, "authorized": true
        }));
        assert!(stale.is_err());
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "a0\n");
        assert_eq!(std::fs::read_to_string(root.join("b.txt")).unwrap(), "changed\n");
        let forced = agent_apply_batch(&json!({
            "root": root_s, "id": id, "authorized": true, "force": true
        }));
        assert!(forced.is_ok());
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "a1\n");
        assert_eq!(std::fs::read_to_string(root.join("b.txt")).unwrap(), "b1\n");
        cleanup(&root);
    }

    #[test]
    fn agent_apply_rejects_stale_base_hash() {
        let _lock = test_lock();
        let root = temp_root();
        std::fs::write(root.join("a.txt"), "old\n").unwrap();
        let root_s = root.to_string_lossy().to_string();
        let proposed = agent_propose_patch(&json!({
            "root": root_s, "path": "a.txt", "content": "new\n"
        })).unwrap();
        let id = serde_json::from_str::<Value>(&proposed).unwrap()["id"].clone();
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        let stale = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": true
        }));
        assert!(stale.is_err());
        let forced = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": true, "force": true
        }));
        assert!(forced.is_ok());
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "new\n");
        cleanup(&root);
    }

    #[test]
    fn agent_propose_rejects_traversal_and_absolute_paths() {
        let _lock = test_lock();
        let root = temp_root();
        let root_s = root.to_string_lossy().to_string();
        let bad = agent_propose_patch(&json!({
            "root": root_s, "path": "../escape.txt", "content": "x"
        }));
        assert!(bad.is_err());
        let absolute = agent_propose_patch(&json!({
            "root": root_s, "path": "C:\\evil.txt", "content": "x"
        }));
        assert!(absolute.is_err());
        cleanup(&root);
    }

    #[test]
    fn agent_propose_then_apply_writes_only_after_authorization() {
        let _lock = test_lock();
        let root = temp_root();
        let root_s = root.to_string_lossy().to_string();
        let proposed = agent_propose_patch(&json!({
            "root": root_s, "path": "src/new.py", "content": "print(42)\n"
        }))
        .unwrap();
        let value: Value = serde_json::from_str(&proposed).unwrap();
        let id = value["id"].as_str().unwrap().to_string();
        assert!(!root.join("src/new.py").exists());

        let unauthorized = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": false
        }));
        assert!(unauthorized.is_err());

        let applied = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": true
        }))
        .unwrap();
        let value: Value = serde_json::from_str(&applied).unwrap();
        assert_eq!(value["ok"], true);
        assert_eq!(
            std::fs::read_to_string(root.join("src/new.py")).unwrap(),
            "print(42)\n"
        );
        let listed = agent_list_patches(&json!({ "root": root_s })).unwrap();
        let value: Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(value["proposals"].as_array().unwrap().len(), 0);
        cleanup(&root);
    }

    #[test]
    fn agent_apply_respects_readonly_mode() {
        let _lock = test_lock();
        let root = temp_root();
        let root_s = root.to_string_lossy().to_string();
        let proposed = agent_propose_patch(&json!({
            "root": root_s, "path": "a.txt", "content": "x"
        }))
        .unwrap();
        let id: Value = serde_json::from_str::<Value>(&proposed).unwrap()["id"].clone();
        let _guard = EnvGuard::set("MYNOVA_MCP_READONLY", Some("1"));
        let result = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": true
        }));
        assert!(result.is_err());
        cleanup(&root);
    }

    #[test]
    fn agent_locks_prevent_other_owners_and_apply() {
        let _lock = test_lock();
        let root = temp_root();
        let root_s = root.to_string_lossy().to_string();
        assert!(agent_lock_file(&json!({
            "root": root_s, "path": "main.py", "owner": "coder"
        })).is_ok());
        assert!(agent_lock_file(&json!({
            "root": root_s, "path": "main.py", "owner": "tester"
        })).is_err());
        let listed = agent_list_locks(&json!({"root": root_s})).unwrap();
        let value: Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(value["locks"].as_array().unwrap().len(), 1);

        let proposed = agent_propose_patch(&json!({
            "root": root_s, "path": "main.py", "content": "print(1)\n"
        })).unwrap();
        let id = serde_json::from_str::<Value>(&proposed).unwrap()["id"].clone();
        let applied = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": true
        }));
        assert!(applied.is_err());

        assert!(agent_unlock_file(&json!({
            "root": root_s, "path": "main.py", "owner": "coder"
        })).is_ok());
        let applied = agent_apply_patch(&json!({
            "root": root_s, "id": id, "authorized": true
        }));
        assert!(applied.is_ok());
        cleanup(&root);
    }

    #[test]
    fn agent_read_file_jails_paths() {
        let _lock = test_lock();
        let root = temp_root();
        std::fs::write(root.join("a.txt"), "hello").unwrap();
        let root_s = root.to_string_lossy().to_string();
        let read = agent_read_file(&json!({"root": root_s, "path": "a.txt"})).unwrap();
        let value: Value = serde_json::from_str(&read).unwrap();
        assert_eq!(value["content"], "hello");
        assert!(agent_read_file(&json!({"root": root_s, "path": "../a.txt"})).is_err());
        cleanup(&root);
    }

    #[test]
    fn agent_board_lists_agents_proposals_and_locks() {
        let _lock = test_lock();
        let root = temp_root();
        let root_s = root.to_string_lossy().to_string();
        agent_register(&json!({"root": root_s, "name": "coder", "role": "coder"})).unwrap();
        agent_register(&json!({"root": root_s, "name": "tester", "role": "tester"})).unwrap();
        agent_update(&json!({"root": root_s, "name": "tester", "status": "busy", "task": "run tests"}))
            .unwrap();
        agent_propose_patch(&json!({"root": root_s, "path": "a.txt", "content": "x"})).unwrap();
        agent_lock_file(&json!({"root": root_s, "path": "a.txt", "owner": "coder"})).unwrap();
        let board = agent_board(&json!({"root": root_s})).unwrap();
        let value: Value = serde_json::from_str(&board).unwrap();
        assert_eq!(value["agents"].as_array().unwrap().len(), 2);
        assert_eq!(value["proposals"].as_array().unwrap().len(), 1);
        assert_eq!(value["locks"].as_array().unwrap().len(), 1);
        cleanup(&root);
    }

    #[test]
    fn sandbox_run_with_root_stages_instead_of_writing_project() {
        let _lock = test_lock();
        let root = temp_root();
        let root_s = root.to_string_lossy().to_string();
        let wat = r#"(module
  (import "mynova" "stage_write" (func $stage (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "out.txt")
  (data (i32.const 16) "hello")
  (func (export "run") (result i32)
    (call $stage (i32.const 0) (i32.const 7) (i32.const 16) (i32.const 5))))"#;
        let out = sandbox_run(&json!({ "wat": wat, "root": root_s })).expect("sandbox_run");
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["ok"], true);
        assert_eq!(value["staged"][0][0], "out.txt");
        assert!(!root.join("out.txt").exists());
        assert_eq!(
            std::fs::read_to_string(root.join(".mynova/agent/staging/out.txt")).unwrap(),
            "hello"
        );
        cleanup(&root);
    }

    #[test]
    fn code_index_builds_and_searches_symbols() {
        let _lock = test_lock();
        let root = temp_root();
        std::fs::write(root.join("a.py"), "class Beta:\n    pass\n\ndef alpha():\n    pass\n").unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/b.rs"), "pub fn gamma() {}\nstruct Delta;\n").unwrap();
        let root_s = root.to_string_lossy().to_string();
        let built = code_index_build(&json!({"root": root_s})).unwrap();
        let value: Value = serde_json::from_str(&built).unwrap();
        assert_eq!(value["symbols"], 4);
        let hits = code_index_search(&json!({"root": root_s, "query": "alp"})).unwrap();
        let value: Value = serde_json::from_str(&hits).unwrap();
        assert_eq!(value["hits"][0]["name"], "alpha");
        let hits = code_index_search(&json!({"root": root_s, "query": "gam"})).unwrap();
        let value: Value = serde_json::from_str(&hits).unwrap();
        assert_eq!(value["hits"][0]["path"], "src/b.rs");
        cleanup(&root);
    }
}
