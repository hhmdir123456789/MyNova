//! 远程开发（SSH / Docker / WSL）—— 占位 crate
//!
//! 目前只有类型骨架，没有真实网络连接。不要把这里的 `SshSession`
//! 当成可用的 SSH 实现。

pub mod ssh_session;

pub use ssh_session::SshSession;
