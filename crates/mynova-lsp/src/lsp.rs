//! 最小 LSP 客户端（JSON-RPC over stdio）
//!
//! 支持：initialize / initialized / didOpen / didChange、
//! publishDiagnostics 通知、textDocument/definition 请求。
//! 补全（completion）尚未接入。
//!
//! 不依赖 tokio：一个读线程负责分帧与路由，请求用同步通道等结果。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub severity: u8,
    pub code: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct CompletionItem {
    pub label: String,
    pub insert_text: String,
    /// LSP `detail`（函数签名/类型），可能为空。
    pub detail: String,
    /// LSP `documentation`（字符串或 MarkupContent），可能为空。
    pub documentation: String,
    /// LSP `kind`（2=方法 3=函数 7=类 5=字段 6=变量 …，0=未知）。
    pub kind: u8,
}

fn apply_python_env(command: &mut std::process::Command, program: &str) {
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

pub struct LspClient {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    next_id: AtomicI64,
    version: AtomicI64,
    pending: Arc<Mutex<HashMap<i64, SyncSender<Value>>>>,
    diagnostics: Arc<Mutex<HashMap<PathBuf, Vec<Diagnostic>>>>,
    diagnostics_version: Arc<AtomicI64>,
    documents: Arc<Mutex<HashMap<PathBuf, Vec<String>>>>,
    pub server: String,
}

impl LspClient {
    pub fn start(program: &str, args: &[String], root: &Path) -> Result<Self> {
        let mut command = Command::new(program);
        apply_python_env(&mut command, program);
        let mut child = command
            .args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("LSP 进程没有 stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("LSP 进程没有 stdout"))?;

        let pending = Arc::new(Mutex::new(HashMap::new()));
        let diagnostics = Arc::new(Mutex::new(HashMap::new()));
        let documents = Arc::new(Mutex::new(HashMap::new()));
        let diagnostics_version = Arc::new(AtomicI64::new(0));
        spawn_reader(
            stdout,
            pending.clone(),
            diagnostics.clone(),
            diagnostics_version.clone(),
            documents.clone(),
        );

        let client = Self {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            next_id: AtomicI64::new(1),
            version: AtomicI64::new(1),
            pending,
            diagnostics,
            diagnostics_version,
            documents,
            server: program.to_string(),
        };

        let params = json!({
            "processId": null,
            "rootUri": path_to_uri(root),
            "capabilities": {
                "textDocument": {
                    "definition": { "linkSupport": true },
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "signatureHelp": {
                        "signatureInformation": {
                            "parameterInformation": { "labelOffsetSupport": true },
                            "activeParameterSupport": true
                        }
                    },
                    "codeAction": {
                        "codeActionLiteralSupport": {
                            "codeActionKind": {
                                "valueSet": ["quickfix", "refactor", "source"]
                            }
                        }
                    }
                }
            }
        });
        let response = client
            .request("initialize", params, Duration::from_secs(10))
            .ok_or_else(|| anyhow!("LSP initialize 超时"))?;
        if response.get("error").is_some() {
            return Err(anyhow!("LSP initialize 返回错误: {}", response["error"]));
        }
        client.notify("initialized", json!({}));
        Ok(client)
    }

    pub fn did_open(&self, path: &Path, text: &str) {
        self.store_document(path, text);
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": path_to_uri(path),
                    "languageId": "python",
                    "version": self.version.fetch_add(1, Ordering::SeqCst),
                    "text": text,
                }
            }),
        );
    }

    pub fn did_change(&self, path: &Path, text: &str) {
        self.store_document(path, text);
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": {
                    "uri": path_to_uri(path),
                    "version": self.version.fetch_add(1, Ordering::SeqCst),
                },
                "contentChanges": [{ "text": text }]
            }),
        );
    }

    pub fn rename(&self, path: &Path, line: usize, col_chars: usize, new_name: &str) -> Vec<RenameEdit> {
        let character = {
            let docs = self.documents.lock().unwrap();
            let text = docs
                .get(path)
                .and_then(|lines| lines.get(line))
                .cloned()
                .unwrap_or_default();
            chars_to_utf16(&text, col_chars)
        };
        let params = json!({
            "textDocument": { "uri": path_to_uri(path) },
            "position": { "line": line, "character": character },
            "newName": new_name,
        });
        let Some(response) = self.request("textDocument/rename", params, Duration::from_secs(5)) else {
            return Vec::new();
        };
        let Some(result) = response.get("result") else {
            return Vec::new();
        };
        parse_workspace_edit(result)
    }

    pub fn definition(&self, path: &Path, line: usize, col_chars: usize) -> Vec<(PathBuf, usize, usize)> {
        let character = {
            let docs = self.documents.lock().unwrap();
            let text = docs
                .get(path)
                .and_then(|lines| lines.get(line))
                .cloned()
                .unwrap_or_default();
            chars_to_utf16(&text, col_chars)
        };
        let params = json!({
            "textDocument": { "uri": path_to_uri(path) },
            "position": { "line": line, "character": character }
        });
        let Some(response) = self.request("textDocument/definition", params, Duration::from_secs(4))
        else {
            return Vec::new();
        };
        let Some(result) = response.get("result") else {
            return Vec::new();
        };
        let mut locations = Vec::new();
        let items: Vec<Value> = if let Some(array) = result.as_array() {
            array.clone()
        } else if result.is_object() {
            vec![result.clone()]
        } else {
            Vec::new()
        };
        for item in items {
            let Some(uri) = item["uri"]
                .as_str()
                .or_else(|| item["targetUri"].as_str())
            else {
                continue;
            };
            let range = item
                .get("range")
                .or_else(|| item.get("targetSelectionRange"))
                .or_else(|| item.get("targetRange"));
            let Some(range) = range else { continue };
            let line = range["start"]["line"].as_u64().unwrap_or(0) as usize;
            let character = range["start"]["character"].as_u64().unwrap_or(0) as usize;
            let Some(path) = uri_to_path(uri) else { continue };
            let col = {
                let docs = self.documents.lock().unwrap();
                let text = docs
                    .get(&path)
                    .and_then(|lines| lines.get(line))
                    .cloned()
                    .unwrap_or_default();
                utf16_to_chars(&text, character)
            };
            locations.push((path, line, col));
        }
        locations
    }

    /// `textDocument/hover`：返回纯文本（Markdown/MarkedString 压平成多行）。
    pub fn hover(&self, path: &Path, line: usize, col_chars: usize) -> Option<String> {
        let character = {
            let docs = self.documents.lock().unwrap();
            let text = docs
                .get(path)
                .and_then(|lines| lines.get(line))
                .cloned()
                .unwrap_or_default();
            chars_to_utf16(&text, col_chars)
        };
        let params = json!({
            "textDocument": { "uri": path_to_uri(path) },
            "position": { "line": line, "character": character }
        });
        let response = self.request("textDocument/hover", params, Duration::from_secs(3))?;
        let result = response.get("result")?;
        if result.is_null() {
            return None;
        }
        let contents = result.get("contents").unwrap_or(result);
        fn flatten(value: &Value) -> String {
            match value {
                Value::String(text) => text.clone(),
                Value::Array(items) => items.iter().map(flatten).collect::<Vec<_>>().join("\n"),
                Value::Object(map) => map
                    .get("value")
                    .and_then(|value| value.as_str())
                    .map(|text| text.to_string())
                    .unwrap_or_default(),
                _ => String::new(),
            }
        }
        let text = flatten(contents);
        let text = text
            .lines()
            .map(|line| line.trim_end())
            .filter(|line| !line.is_empty() && !line.starts_with("```"))
            .collect::<Vec<_>>()
            .join("\n");
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    /// `textDocument/signatureHelp`：返回签名文本 + 当前参数提示（纯文本）。
    pub fn signature_help(
        &self,
        path: &Path,
        line: usize,
        col_chars: usize,
    ) -> Option<Vec<String>> {
        let character = {
            let docs = self.documents.lock().unwrap();
            let text = docs
                .get(path)
                .and_then(|lines| lines.get(line))
                .cloned()
                .unwrap_or_default();
            chars_to_utf16(&text, col_chars)
        };
        let params = json!({
            "textDocument": { "uri": path_to_uri(path) },
            "position": { "line": line, "character": character }
        });
        let response =
            self.request("textDocument/signatureHelp", params, Duration::from_secs(3))?;
        let result = response.get("result")?;
        if result.is_null() {
            return None;
        }
        let signatures = result.get("signatures")?.as_array()?;
        if signatures.is_empty() {
            return None;
        }
        let active_signature = result
            .get("activeSignature")
            .and_then(|value| value.as_u64())
            .unwrap_or(0) as usize;
        let active_parameter = result
            .get("activeParameter")
            .and_then(|value| value.as_u64())
            .unwrap_or(0) as usize;
        let signature = signatures.get(active_signature)?;
        let label = signature
            .get("label")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let sig_label = label;
        let mut lines = vec![sig_label.to_string()];
        if let Some(parameters) = signature.get("parameters").and_then(|value| value.as_array()) {
            let labels: Vec<String> = parameters
                .iter()
                .enumerate()
                .map(|(index, parameter)| {
                    let text = parameter
                        .get("label")
                        .map(|label| match label {
                            Value::String(text) => text.clone(),
                            Value::Array(range) => {
                                let start = range.get(0).and_then(|v| v.as_u64()).unwrap_or(0)
                                    as usize;
                                let end =
                                    range.get(1).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                                slice_utf16(sig_label, start, end)
                            }
                            _ => String::new(),
                        })
                        .unwrap_or_default();
                    if index == active_parameter {
                        format!("[{text}]")
                    } else {
                        text
                    }
                })
                .collect();
            lines.push(format!(
                "参数 {}/{}: {}",
                (active_parameter + 1).min(parameters.len()),
                parameters.len(),
                labels.join(", ")
            ));
        }
        Some(lines)
    }

    /// `textDocument/codeAction`：返回标题 + WorkspaceEdit（没有 edit 的 command 先跳过）。
    pub fn code_actions(
        &self,
        path: &Path,
        line: usize,
        col_chars: usize,
    ) -> Vec<CodeActionItem> {
        self.code_actions_with_only(path, line, col_chars, &[])
    }

    pub fn code_actions_with_only(
        &self,
        path: &Path,
        line: usize,
        col_chars: usize,
        only: &[&str],
    ) -> Vec<CodeActionItem> {
        let character = {
            let docs = self.documents.lock().unwrap();
            let text = docs
                .get(path)
                .and_then(|lines| lines.get(line))
                .cloned()
                .unwrap_or_default();
            chars_to_utf16(&text, col_chars)
        };
        let diagnostics: Vec<Value> = self
            .diagnostics_for(path)
            .into_iter()
            .map(|diag| {
                json!({
                    "range": {
                        "start": { "line": diag.line, "character": diag.col },
                        "end": { "line": diag.end_line, "character": diag.end_col }
                    },
                    "severity": diag.severity,
                    "source": "pyright",
                    "message": diag.message
                })
            })
            .collect();
        let params = json!({
            "textDocument": { "uri": path_to_uri(path) },
            "range": {
                "start": { "line": line, "character": character },
                "end": { "line": line, "character": character }
            },
            "context": { "diagnostics": diagnostics, "only": only }
        });
        let Some(response) = self.request("textDocument/codeAction", params, Duration::from_secs(4))
        else {
            return Vec::new();
        };
        let Some(result) = response.get("result").and_then(|value| value.as_array()) else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        for action in result {
            let title = action
                .get("title")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            if title.is_empty() {
                continue;
            }
            let edits = action
                .get("edit")
                .map(parse_workspace_edit)
                .unwrap_or_default();
            actions.push(CodeActionItem { title, edits });
        }
        actions
    }

    pub fn completion(&self, path: &Path, line: usize, col_chars: usize) -> Vec<CompletionItem> {
        let character = {
            let docs = self.documents.lock().unwrap();
            let text = docs
                .get(path)
                .and_then(|lines| lines.get(line))
                .cloned()
                .unwrap_or_default();
            chars_to_utf16(&text, col_chars)
        };
        let params = json!({
            "textDocument": { "uri": path_to_uri(path) },
            "position": { "line": line, "character": character },
            "context": { "triggerKind": 1 }
        });
        let Some(response) =
            self.request("textDocument/completion", params, Duration::from_secs(3))
        else {
            return Vec::new();
        };
        let Some(result) = response.get("result") else {
            return Vec::new();
        };
        parse_completion(result)
    }

    pub fn diagnostics_for(&self, path: &Path) -> Vec<Diagnostic> {        self.diagnostics
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .unwrap_or_default()
    }

    pub fn total_diagnostics(&self) -> usize {
        self.diagnostics
            .lock()
            .unwrap()
            .values()
            .map(|list| list.len())
            .sum()
    }

    /// 全部文件的诊断快照（按文件、行、列排序），供 Problems 面板使用。
    pub fn all_diagnostics(&self) -> Vec<(PathBuf, Diagnostic)> {
        let mut out = Vec::new();
        if let Ok(map) = self.diagnostics.lock() {
            for (path, list) in map.iter() {
                for diag in list {
                    out.push((path.clone(), diag.clone()));
                }
            }
        }
        out.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.line.cmp(&b.1.line))
                .then(a.1.col.cmp(&b.1.col))
        });
        out
    }

    /// 诊断快照代号：每次收到 publishDiagnostics 自增，GUI 用它决定何时重绘。
    pub fn diagnostics_version(&self) -> i64 {
        self.diagnostics_version.load(Ordering::SeqCst)
    }

    /// 服务端进程是否还活着（崩溃/被外部杀掉时为 false）。
    pub fn is_alive(&self) -> bool {
        self.child
            .lock()
            .map(|mut child| matches!(child.try_wait(), Ok(None)))
            .unwrap_or(false)
    }

    pub fn shutdown(&self) {
        let _ = self.request("shutdown", json!(null), Duration::from_millis(400));
        self.notify("exit", json!(null));
        let _ = self.child.lock().unwrap().kill();
    }

    fn store_document(&self, path: &Path, text: &str) {
        self.documents.lock().unwrap().insert(
            path.to_path_buf(),
            text.lines().map(|line| line.to_string()).collect(),
        );
    }

    fn notify(&self, method: &str, params: Value) {
        let _ = self.write(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }));
    }

    fn request(&self, method: &str, params: Value, timeout: Duration) -> Option<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = mpsc::sync_channel(1);
        self.pending.lock().unwrap().insert(id, sender);
        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        if self.write(&message).is_err() {
            self.pending.lock().unwrap().remove(&id);
            return None;
        }
        match receiver.recv_timeout(timeout) {
            Ok(value) => {
                self.pending.lock().unwrap().remove(&id);
                Some(value)
            }
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                None
            }
        }
    }

    fn write(&self, value: &Value) -> std::io::Result<()> {
        let body = serde_json::to_vec(value)?;
        let mut stdin = self.stdin.lock().unwrap();
        write!(stdin, "Content-Length: {}\r\n\r\n", body.len())?;
        stdin.write_all(&body)?;
        stdin.flush()
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        let _ = self
            .child
            .lock()
            .map(|mut child| child.kill())
            .map(|_| ());
    }
}

fn spawn_reader(
    stdout: ChildStdout,
    pending: Arc<Mutex<HashMap<i64, SyncSender<Value>>>>,
    diagnostics: Arc<Mutex<HashMap<PathBuf, Vec<Diagnostic>>>>,
    diagnostics_version: Arc<AtomicI64>,
    documents: Arc<Mutex<HashMap<PathBuf, Vec<String>>>>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Some(length) = read_content_length(&mut reader) {
            let mut body = vec![0u8; length];
            if reader.read_exact(&mut body).is_err() {
                break;
            }
            let Ok(value) = serde_json::from_slice::<Value>(&body) else {
                continue;
            };
            if let Some(id) = value.get("id").and_then(Value::as_i64) {
                if let Some(sender) = pending.lock().unwrap().remove(&id) {
                    let _ = sender.send(value);
                }
                continue;
            }
            if value.get("method").and_then(Value::as_str)
                == Some("textDocument/publishDiagnostics")
            {
                if let Some(params) = value.get("params") {
                    store_diagnostics(params, &diagnostics, &documents);
                    diagnostics_version.fetch_add(1, Ordering::SeqCst);
                }
            }
        }
    });
}

fn read_content_length(reader: &mut impl BufRead) -> Option<usize> {
    let mut length = None;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).ok()?;
        if read == 0 {
            return None;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            length = rest.trim().parse().ok();
        }
    }
    length
}

fn store_diagnostics(
    params: &Value,
    diagnostics: &Arc<Mutex<HashMap<PathBuf, Vec<Diagnostic>>>>,
    documents: &Arc<Mutex<HashMap<PathBuf, Vec<String>>>>,
) {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return;
    };
    let Some(path) = uri_to_path(uri) else { return };
    let lines = documents
        .lock()
        .unwrap()
        .get(&path)
        .cloned()
        .unwrap_or_default();
    let mut parsed = Vec::new();
    if let Some(items) = params.get("diagnostics").and_then(Value::as_array) {
        for item in items {
            let line = item["range"]["start"]["line"].as_u64().unwrap_or(0) as usize;
            let character = item["range"]["start"]["character"].as_u64().unwrap_or(0) as usize;
            let end_line = item["range"]["end"]["line"].as_u64().unwrap_or(0) as usize;
            let end_character = item["range"]["end"]["character"]
                .as_u64()
                .unwrap_or(character as u64) as usize;
            let text = lines.get(line).cloned().unwrap_or_default();
            let end_text = lines.get(end_line).cloned().unwrap_or_default();
            parsed.push(Diagnostic {
                line,
                col: utf16_to_chars(&text, character),
                end_line,
                end_col: utf16_to_chars(&end_text, end_character),
                severity: item["severity"].as_u64().unwrap_or(1) as u8,
                code: item["code"].as_str().map(|value| value.to_string()),
                message: sanitize_message(item["message"].as_str().unwrap_or("")),
            });
        }
    }
    diagnostics.lock().unwrap().insert(path, parsed);
}

/// 依次尝试 MYNOVA_LSP、项目解释器、pyright、pylsp。
pub fn start_default(root: PathBuf) -> Receiver<Result<Arc<LspClient>, String>> {
    start_default_with_python(root, None)
}

pub fn start_default_with_python(
    root: PathBuf,
    python: Option<PathBuf>,
) -> Receiver<Result<Arc<LspClient>, String>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut last_error = String::from("没有可用的 LSP 服务端（可用 MYNOVA_LSP 指定）");
        for (program, args) in server_candidates(python.as_deref()) {
            match LspClient::start(&program, &args, &root) {
                Ok(client) => {
                    let _ = sender.send(Ok(Arc::new(client)));
                    return;
                }
                Err(err) => last_error = format!("{program}: {err}"),
            }
        }
        let _ = sender.send(Err(format!(
            "{last_error}；可安装 pyright: npm install -g pyright，或用 MYNOVA_LSP 指定"
        )));
    });
    receiver
}

fn server_candidates(python: Option<&std::path::Path>) -> Vec<(String, Vec<String>)> {
    if let Ok(value) = std::env::var("MYNOVA_LSP") {
        let mut parts = value.split_whitespace();
        if let Some(program) = parts.next() {
            return vec![(
                program.to_string(),
                parts.map(|part| part.to_string()).collect(),
            )];
        }
    }
    let mut candidates = Vec::new();
    if let Some(python) = python {
        let program = python.display().to_string();
        candidates.push((
            program.clone(),
            vec!["-m".to_string(), "pyright".to_string()],
        ));
        candidates.push((
            program,
            vec!["-m".to_string(), "pylsp".to_string()],
        ));
    }
    if cfg!(windows) {
        candidates.push((
            "pyright-langserver.cmd".to_string(),
            vec!["--stdio".to_string()],
        ));
    }
    candidates.push(("pyright-langserver".to_string(), vec!["--stdio".to_string()]));
    candidates.push(("pylsp".to_string(), Vec::new()));
    candidates.push((
        "python".to_string(),
        vec!["-m".to_string(), "pylsp".to_string()],
    ));
    candidates.push(("py".to_string(), vec!["-m".to_string(), "pylsp".to_string()]));
    candidates
}

pub fn path_to_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let encoded = percent_encode(&text);
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let decoded = percent_decode(rest)?;
    Some(PathBuf::from(decoded))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn chars_to_utf16(line: &str, char_index: usize) -> usize {
    line.chars()
        .take(char_index)
        .map(|ch| ch.len_utf16())
        .sum()
}

pub fn utf16_to_chars(line: &str, units: usize) -> usize {
    let mut acc = 0;
    let mut chars = 0;
    for ch in line.chars() {
        if acc >= units {
            break;
        }
        acc += ch.len_utf16();
        chars += 1;
    }
    chars
}

fn parse_completion(result: &Value) -> Vec<CompletionItem> {
    let items: Vec<Value> = if let Some(array) = result.as_array() {
        array.clone()
    } else if let Some(array) = result.get("items").and_then(Value::as_array) {
        array.clone()
    } else {
        Vec::new()
    };
    items
        .iter()
        .filter_map(|item| {
            let label = item["label"].as_str()?.to_string();
            let insert_text = item["textEdit"]["newText"]
                .as_str()
                .or_else(|| item["insertText"].as_str())
                .map(|text| text.to_string())
                .unwrap_or_else(|| label.clone());
            let detail = item["detail"].as_str().unwrap_or("").to_string();
            let kind = item["kind"].as_u64().unwrap_or(0) as u8;
            let documentation = match &item["documentation"] {
                Value::String(text) => text.clone(),
                Value::Object(object) => object["value"].as_str().unwrap_or("").to_string(),
                _ => String::new(),
            };
            Some(CompletionItem {
                label,
                insert_text,
                detail,
                documentation,
                kind,
            })
        })
        .collect()
}

/// 诊断文本里的弯引号/省略号换成 ASCII，避免字体缺字显示成方框。
fn sanitize_message(message: &str) -> String {
    message
        .chars()
        .map(|ch| match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2026}' => '.',
            _ => ch,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_roundtrip_with_spaces_and_chinese() {
        let path = PathBuf::from(r"C:\Users\86545\My Nova\测试.py");
        let uri = path_to_uri(&path);
        assert!(uri.starts_with("file:///C:/"), "uri={uri}");
        assert!(uri.contains("My%20Nova"));
        let back = uri_to_path(&uri).unwrap();
        assert_eq!(back.to_string_lossy().replace('\\', "/"), "C:/Users/86545/My Nova/测试.py");
    }

    #[test]
    fn utf16_conversion_handles_emoji() {
        let line = "a😀b";
        assert_eq!(chars_to_utf16(line, 0), 0);
        assert_eq!(chars_to_utf16(line, 1), 1);
        assert_eq!(chars_to_utf16(line, 2), 3);
        assert_eq!(utf16_to_chars(line, 0), 0);
        assert_eq!(utf16_to_chars(line, 1), 1);
        assert_eq!(utf16_to_chars(line, 2), 2);
        assert_eq!(utf16_to_chars(line, 3), 2);
        assert_eq!(utf16_to_chars(line, 4), 3);
    }

    #[test]
    fn content_length_parser_skips_other_headers() {
        let mut input = std::io::Cursor::new(
            b"Content-Length: 42\r\nContent-Type: application/vscode-jsonrpc\r\n\r\n",
        );
        assert_eq!(read_content_length(&mut input), Some(42));
    }

    #[test]
    fn content_length_parser_returns_none_on_eof() {
        let mut input = std::io::Cursor::new(b"");
        assert_eq!(read_content_length(&mut input), None);
    }

    #[test]
    fn diagnostics_are_converted_to_char_columns() {        let docs = Arc::new(Mutex::new(HashMap::new()));
        docs.lock().unwrap().insert(
            PathBuf::from("C:/p.py"),
            vec!["a😀b".to_string(), "x".to_string()],
        );
        let diagnostics = Arc::new(Mutex::new(HashMap::new()));
        let params = json!({
            "uri": "file:///C:/p.py",
            "diagnostics": [
                {"range": {"start": {"line": 0, "character": 3}}, "severity": 2, "message": "emoji column"},
                {"range": {"start": {"line": 1, "character": 0}}, "severity": 1, "message": "second line"}
            ]
        });
        store_diagnostics(&params, &diagnostics, &docs);
        let stored = diagnostics.lock().unwrap();
        let list = stored.get(&PathBuf::from("C:/p.py")).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].col, 2);
        assert_eq!(list[0].severity, 2);
        assert_eq!(list[1].line, 1);
    }

    #[test]
    fn completion_parses_array_and_item_list() {        let array = json!([
            {"label": "print", "insertText": "print()", "detail": "builtins.print", "documentation": "打印", "kind": 3},
            {"label": "range"}
        ]);
        let items = parse_completion(&array);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].insert_text, "print()");
        assert_eq!(items[0].detail, "builtins.print");
        assert_eq!(items[0].documentation, "打印");
        assert_eq!(items[0].kind, 3);
        assert_eq!(items[1].insert_text, "range");
        assert_eq!(items[1].kind, 0);
        assert!(items[1].detail.is_empty());

        let list = json!({"isIncomplete": false, "items": [
            {"label": "Point", "textEdit": {"newText": "Point"}, "documentation": {"kind": "markdown", "value": "一个点"}}
        ]});
        let items = parse_completion(&list);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "Point");
        assert_eq!(items[0].documentation, "一个点");
    }

    #[test]
    fn diagnostic_message_sanitizes_smart_quotes() {
        assert_eq!(
            sanitize_message("\u{201C}two\u{201D} isn\u{2019}t \u{2026}"),
            "\"two\" isn't ."
        );
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct RenameEdit {
    pub path: PathBuf,
    pub start_line: usize,
    pub start_character: usize,
    pub end_line: usize,
    pub end_character: usize,
    pub new_text: String,
}

#[derive(Clone, Debug)]
pub struct CodeActionItem {
    pub title: String,
    pub edits: Vec<RenameEdit>,
}

pub fn parse_workspace_edit(result: &Value) -> Vec<RenameEdit> {
    let mut out = Vec::new();
    let mut push_edits = |uri: &str, edits: &Value| {
        let Some(path) = uri_to_path(uri) else { return };
        let Some(array) = edits.as_array() else { return };
        for edit in array {
            let Some(range) = edit.get("range") else { continue };
            let start_line = range["start"]["line"].as_u64().unwrap_or(0) as usize;
            let start_character = range["start"]["character"].as_u64().unwrap_or(0) as usize;
            let end_line = range["end"]["line"].as_u64().unwrap_or(0) as usize;
            let end_character = range["end"]["character"].as_u64().unwrap_or(0) as usize;
            let new_text = edit["newText"].as_str().unwrap_or("").to_string();
            out.push(RenameEdit {
                path: path.clone(),
                start_line,
                start_character,
                end_line,
                end_character,
                new_text,
            });
        }
    };
    if let Some(changes) = result.get("changes").and_then(|value| value.as_object()) {
        for (uri, edits) in changes {
            push_edits(uri, edits);
        }
    }
    if let Some(changes) = result.get("documentChanges").and_then(|value| value.as_array()) {
        for change in changes {
            if let (Some(uri), Some(edits)) = (
                change["textDocument"]["uri"].as_str(),
                change.get("edits"),
            ) {
                push_edits(uri, edits);
            }
        }
    }
    out
}
/// 按 UTF-16 偏移切一段字符串（LSP 参数 label 的 range 用 UTF-16）。
fn slice_utf16(text: &str, start: usize, end: usize) -> String {
    let mut units = 0usize;
    let mut out = String::new();
    for ch in text.chars() {
        let width = ch.len_utf16();
        if units >= start && units + width <= end {
            out.push(ch);
        }
        units += width;
    }
    out
}