//! PTY 终端（portable-pty）+ ANSI 屏幕模型对接
//!
//! 读线程把原始输出喂给 `ansi::Screen`；GUI 渲染屏幕网格并按 raw 模式转发按键。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

use crate::ansi::Screen;

/// 终端面板实际能显示的行数（见 renderer 的 PANEL_H / PANEL_LINE_H）。
/// PTY 按这个尺寸创建，vim/top 这类全屏程序才能把状态行放在可见区。
pub const PTY_ROWS: usize = 9;
pub const PTY_COLS: usize = 120;

pub struct PtyTerminal {
    _master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    screen: Arc<Mutex<Screen>>,
    alive: Arc<AtomicBool>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    pub shell: String,
}

impl PtyTerminal {
    pub fn spawn() -> Result<Self> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: PTY_ROWS as u16,
                cols: PTY_COLS as u16,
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
        let writer = Arc::new(Mutex::new(
            pair.master.take_writer().context("获取 PTY 写入端失败")?,
        ));

        let screen = Arc::new(Mutex::new(Screen::new(PTY_ROWS, PTY_COLS)));
        let alive = Arc::new(AtomicBool::new(true));
        let screen_reader = screen.clone();
        let alive_reader = alive.clone();
        let writer_reader = writer.clone();
        thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buffer[..n]).to_string();
                        if let Ok(mut screen) = screen_reader.lock() {
                            screen.feed(&text);
                            // 回写 DSR/DA，vim 等 TUI 依赖它定位光标
                            for response in screen.take_responses() {
                                if let Ok(mut writer) = writer_reader.lock() {
                                    let _ = writer.write_all(response.as_bytes());
                                    let _ = writer.flush();
                                }
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            alive_reader.store(false, Ordering::SeqCst);
        });

        Ok(Self {
            _master: Mutex::new(pair.master),
            writer,
            screen,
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

    pub fn snapshot(
        &self,
        offset: usize,
    ) -> (
        Vec<Vec<(String, [u8; 3], Option<[u8; 3]>)>>,
        Option<(usize, usize)>,
        usize,
        [u8; 3],
    ) {
        if let Ok(screen) = self.screen.lock() {
            let (rows, caret, start_abs) = screen.view(offset, screen.rows);
            (rows, caret, start_abs, screen.background())
        } else {
            (Vec::new(), None, 0, [36, 36, 36])
        }
    }

    pub fn absolute_text(&self, start: (usize, usize), end: (usize, usize)) -> String {
        self.screen
            .lock()
            .map(|screen| screen.absolute_text(start, end))
            .unwrap_or_default()
    }

    #[allow(dead_code)]
    pub fn screen_version(&self) -> u64 {
        self.screen.lock().map(|screen| screen.version).unwrap_or(0)
    }

    pub fn mouse_mode(&self) -> u16 {
        self.screen
            .lock()
            .map(|screen| screen.mouse_mode())
            .unwrap_or(0)
    }

    pub fn encode_mouse(&self, button: u8, x: usize, y: usize, release: bool) -> String {
        self.screen
            .lock()
            .map(|screen| screen.encode_mouse(button, x, y, release))
            .unwrap_or_default()
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn history_len(&self) -> usize {
        self.screen
            .lock()
            .map(|screen| screen.history_len())
            .unwrap_or(0)
    }

    /// 当前屏幕网格 (rows, cols)。
    #[allow(dead_code)]
    pub fn screen_size(&self) -> (usize, usize) {
        self.screen
            .lock()
            .map(|screen| (screen.rows, screen.cols))
            .unwrap_or((0, 0))
    }

    /// 按面板尺寸调整 PTY 与屏幕网格。
    pub fn resize(&self, rows: usize, cols: usize) {
        let rows = rows.max(2);
        let cols = cols.max(20);
        if let Ok(master) = self._master.lock() {
            let _ = master.resize(PtySize {
                rows: rows as u16,
                cols: cols as u16,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        if let Ok(mut screen) = self.screen.lock() {
            screen.resize(rows, cols);
        }
    }
}

impl Drop for PtyTerminal {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            // 给子进程一点时间退出并回收，避免僵尸/句柄泄漏
            for _ in 0..10 {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
                    Err(_) => break,
                }
            }
        }
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;
    use std::time::Duration;

    /// 由 MYNOVA_PTY_TEST=1 触发：真实 PTY resize 后让 cmd 用 `mode con` 报尺寸。
    #[test]
    fn pty_resize_reaches_child() {
        if std::env::var("MYNOVA_PTY_TEST").is_err() {
            return;
        }
        let pty = PtyTerminal::spawn().expect("spawn pty");
        std::thread::sleep(Duration::from_millis(600));
        pty.resize(12, 90);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(pty.screen_size(), (12, 90));
        pty.send("mode con\r");
        let mut text = String::new();
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(100));
            text = pty
                .snapshot(0)
                .0
                .iter()
                .map(|row| row.iter().map(|(t, _, _)| t.as_str()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            if text.contains("90") && text.contains("12") {
                break;
            }
        }
        assert!(text.contains("90") && text.contains("12"), "mode con 输出:\n{text}");
    }
}