//! 真正的 PTY 终端（portable-pty）
//!
//! 启动一个持久 shell（Windows `cmd.exe` / Unix `/bin/sh`），
//! 读线程把输出按行写入共享缓冲；输入写到 PTY master。
//! ANSI 控制序列会被剥离，只保留可见文本（不做光标寻址）。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

use crate::runner::{LineKind, OutputLine};

pub struct PtyTerminal {
    _master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    output: Arc<Mutex<Vec<OutputLine>>>,
    alive: Arc<AtomicBool>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    pub shell: String,
}

impl PtyTerminal {
    pub fn spawn() -> Result<Self> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 30,
                cols: 120,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("打开 PTY 失败")?;

        let shell = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
        let mut command = CommandBuilder::new(shell);
        command.cwd(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let child = pair
            .slave
            .spawn_command(command)
            .context("在 PTY 中启动 shell 失败")?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("克隆 PTY 读取端失败")?;
        let writer = pair.master.take_writer().context("获取 PTY 写入端失败")?;

        let output = Arc::new(Mutex::new(Vec::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let output_reader = output.clone();
        let alive_reader = alive.clone();
        thread::spawn(move || {
            let mut pending = String::new();
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buffer[..n]);
                        pending.push_str(&strip_ansi(&text));
                        while let Some(position) = pending.find('\n') {
                            let line: String = pending.drain(..=position).collect();
                            push_line(&output_reader, line);
                        }
                        if pending.len() > 8192 {
                            let rest = std::mem::take(&mut pending);
                            push_line(&output_reader, rest);
                        }
                    }
                    Err(_) => break,
                }
            }
            if !pending.is_empty() {
                push_line(&output_reader, pending);
            }
            alive_reader.store(false, Ordering::SeqCst);
        });

        Ok(Self {
            _master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            output,
            alive,
            child: Mutex::new(child),
            shell: shell.to_string(),
        })
    }

    pub fn send(&self, data: &str) {
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.write_all(data.as_bytes());
            let _ = writer.flush();
        }
    }

    pub fn output(&self) -> Vec<OutputLine> {
        self.output
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }
}

impl Drop for PtyTerminal {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

fn push_line(output: &Arc<Mutex<Vec<OutputLine>>>, line: String) {
    let text = line.trim_end_matches(['\r', '\n']).to_string();
    if let Ok(mut guard) = output.lock() {
        guard.push(OutputLine {
            kind: LineKind::Stdout,
            text,
        });
        if guard.len() > 2000 {
            let extra = guard.len() - 2000;
            guard.drain(0..extra);
        }
    }
}

/// 去掉 ANSI CSI/OSC 序列与退格，保留可见字符。
fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\u{1b}' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c.is_ascii_alphabetic() || c == '~' {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\u{8}' => {
                out.pop();
            }
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::strip_ansi;

    #[test]
    fn strips_csi_color_sequences() {
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m"), "red");
        assert_eq!(strip_ansi("plain \u{1b}[1;32mgreen\u{1b}[0m text"), "plain green text");
    }

    #[test]
    fn strips_osc_and_handles_backspace() {
        assert_eq!(strip_ansi("a\u{1b}]0;title\u{7}b"), "ab");
        assert_eq!(strip_ansi("ab\u{8}c"), "ac");
    }
}
