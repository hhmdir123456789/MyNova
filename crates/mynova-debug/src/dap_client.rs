//! DAP（Debug Adapter Protocol）客户端：Content-Length 分帧 + 同步请求 + 异步事件队列。
//!
//! 与 `mynova-app/src/lsp.rs` 同一套路：子进程 stdin 写请求、stdout 由读线程分帧后
//! 通过 channel 回传；`request()` 阻塞等对应 `request_seq` 的响应（带超时），
//! 期间收到的 event 进队列，GUI 每帧 `poll_event()` 取。

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

pub struct DapClient {
    child: Option<Child>,
    stdin: Option<Box<dyn Write + Send>>,
    rx: Receiver<Value>,
    events: VecDeque<Value>,
    next_id: i64,
}

impl DapClient {
    /// 启动适配器进程并连上它的 stdio。
    pub fn spawn(program: &str, args: &[String], cwd: &Path) -> Result<Self> {
        let mut child = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("启动调试适配器失败: {program}"))?;
        let stdin = child.stdin.take().context("调试适配器没有 stdin")?;
        let stdout = child.stdout.take().context("调试适配器没有 stdout")?;
        let (sender, rx) = mpsc::channel();
        spawn_reader(BufReader::new(stdout), sender);
        Ok(Self {
            child: Some(child),
            stdin: Some(Box::new(stdin)),
            rx,
            events: VecDeque::new(),
            next_id: 1,
        })
    }

    /// 通过 TCP 连一个已经监听的 DAP 端点（debugpy debugServer 模式）。
    /// 注意：传输层单独可测；attach 语义仍待 spike（见 HACKING 3.47/3.48）。
    pub fn connect_tcp(host: &str, port: u16) -> Result<Self> {
        let stream = TcpStream::connect((host, port))
            .with_context(|| format!("连接 DAP TCP 端点失败 {host}:{port}"))?;
        stream.set_nodelay(true).ok();
        let writer = stream.try_clone().context("复制 DAP TCP 连接失败")?;
        let (sender, rx) = mpsc::channel();
        spawn_reader(BufReader::new(stream), sender);
        Ok(Self {
            child: None,
            stdin: Some(Box::new(writer)),
            rx,
            events: VecDeque::new(),
            next_id: 1,
        })
    }

    /// 只发 request、不等 response（`launch` 在 debugpy 里会延迟到 configurationDone
    /// 之后才回；阻塞等会把启动流程卡死）。
    pub fn send_request(&mut self, command: &str, arguments: Value) -> Result<i64> {
        let id = self.next_id;
        self.next_id += 1;
        let message = json!({
            "seq": id,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        let stdin = self.stdin.as_mut().context("调试适配器已断开")?;
        write_message(stdin, &message)?;
        if std::env::var_os("MYNOVA_DEBUG_DAP").is_some() {
            eprintln!("DAP > {message}");
        }
        Ok(id)
    }

    /// 发一条 request 并等它的 response（期间到的 event 入队）。
    pub fn request(&mut self, command: &str, arguments: Value, timeout: Duration) -> Result<Value> {
        let id = self.send_request(command, arguments)?;

        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                bail!("DAP 请求 {command} 超时（{}ms）", timeout.as_millis());
            }
            match self.rx.recv_timeout(remaining) {
                Ok(message) => match message.get("type").and_then(Value::as_str) {
                    Some("response")
                        if message.get("request_seq").and_then(Value::as_i64) == Some(id) =>
                    {
                        if message.get("success").and_then(Value::as_bool) == Some(false) {
                            let text = message
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("未知错误");
                            bail!("DAP {command} 失败: {text}");
                        }
                        return Ok(message.get("body").cloned().unwrap_or(Value::Null));
                    }
                    Some("event") => self.events.push_back(message),
                    _ => {}
                },
                Err(RecvTimeoutError::Timeout) => {
                    bail!("DAP 请求 {command} 超时（{}ms）", timeout.as_millis())
                }
                Err(RecvTimeoutError::Disconnected) => bail!("调试适配器进程已退出"),
            }
        }
    }

    /// 取一条已收到的事件（非阻塞）。
    pub fn poll_event(&mut self) -> Option<Value> {
        while let Ok(message) = self.rx.try_recv() {
            if message.get("type").and_then(Value::as_str) == Some("event") {
                self.events.push_back(message);
            }
        }
        self.events.pop_front()
    }

    /// 尽力断开（disconnect 请求 + 杀子进程）。
    pub fn disconnect(&mut self) {
        if self.stdin.is_some() {
            let _ = self.request(
                "disconnect",
                json!({ "terminateDebuggee": true }),
                Duration::from_millis(500),
            );
        }
        self.stdin = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for DapClient {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn spawn_reader<R: BufRead + Send + 'static>(mut reader: R, sender: mpsc::Sender<Value>) {
    std::thread::spawn(move || {
        while let Ok(Some(message)) = read_message(&mut reader) {
            if std::env::var_os("MYNOVA_DEBUG_DAP").is_some() {
                eprintln!("DAP < {message}");
            }
            if sender.send(message).is_err() {
                break;
            }
        }
    });
}

/// 写一条 DAP 消息：`Content-Length: N\r\n\r\n<body>`。
pub fn write_message<W: Write>(writer: &mut W, message: &Value) -> Result<()> {
    let body = serde_json::to_vec(message)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()?;
    Ok(())
}

/// 读一条 DAP 消息；EOF 或坏数据返回 Ok(None)（不让读线程 panic）。
pub fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<Value>> {
    let mut content_length = None;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            content_length = value.trim().parse::<usize>().ok();
        }
    }
    let Some(length) = content_length else {
        return Ok(None);
    };
    let mut body = vec![0u8; length];
    if reader.read_exact(&mut body).is_err() {
        return Ok(None);
    }
    Ok(serde_json::from_slice(&body).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn write_message_uses_content_length_header() {
        let mut out = Vec::new();
        write_message(&mut out, &json!({"seq": 1, "type": "request"})).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        let (header, body) = text.split_once("\r\n\r\n").unwrap();
        assert_eq!(header, format!("Content-Length: {}", body.len()));
        assert!(body.contains("\"type\":\"request\""));
    }

    #[test]
    fn connect_tcp_speaks_dap_over_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let request = read_message(&mut reader).unwrap().unwrap();
            assert_eq!(request["command"], "initialize");
            let request_seq = request["seq"].as_i64().unwrap();
            let mut writer = stream;
            write_message(
                &mut writer,
                &json!({
                    "seq": 1,
                    "type": "response",
                    "request_seq": request_seq,
                    "success": true,
                    "command": "initialize",
                    "body": { "ok": true },
                }),
            )
            .unwrap();
            std::thread::sleep(Duration::from_millis(200));
        });

        let mut client = DapClient::connect_tcp("127.0.0.1", port).unwrap();
        let body = client
            .request("initialize", json!({}), Duration::from_secs(2))
            .unwrap();
        assert_eq!(body["ok"], true);
        server.join().unwrap();
    }

    #[test]
    fn read_message_parses_multiple_messages_in_one_stream() {
        let mut stream = Vec::new();
        write_message(&mut stream, &json!({"seq": 1, "type": "event"})).unwrap();
        write_message(&mut stream, &json!({"seq": 2, "type": "response"})).unwrap();
        let mut cursor = Cursor::new(stream);
        let first = read_message(&mut cursor).unwrap().unwrap();
        assert_eq!(first["seq"], 1);
        let second = read_message(&mut cursor).unwrap().unwrap();
        assert_eq!(second["seq"], 2);
        assert!(read_message(&mut cursor).unwrap().is_none());
    }

    #[test]
    fn read_message_rejects_truncated_or_missing_length() {
        let mut missing = Cursor::new(b"\r\n{}".to_vec());
        assert!(read_message(&mut missing).unwrap().is_none());

        let mut truncated = Cursor::new(b"Content-Length: 99\r\n\r\n{\"a\":1}".to_vec());
        assert!(read_message(&mut truncated).unwrap().is_none());
    }
}
