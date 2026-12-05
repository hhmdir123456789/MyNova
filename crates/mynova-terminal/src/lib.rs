//! 集成终端：PTY 会话 + 极简 ANSI 屏幕模型。
//!
//! 从 `mynova-app/src/pty.rs` / `ansi.rs` 迁入 crate 层；GUI 只负责渲染网格与转发按键。

pub mod ansi;
pub mod pty;

pub use ansi::Screen;
pub use pty::{PtyTerminal, PTY_COLS, PTY_ROWS};
