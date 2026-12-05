//! 远程开发（SSH）：复用系统 OpenSSH 客户端执行远端命令。
//!
//! 不自己实现 SSH 加密；`MYNOVA_SSH` 可覆盖 ssh 可执行文件，
//! `MYNOVA_SSH_TARGET` / `MYNOVA_SSH_KEY` 提供 GUI 演示用的目标与私钥。

pub mod ssh_session;

pub use ssh_session::{RemoteOutput, SshSession, SshTarget};
