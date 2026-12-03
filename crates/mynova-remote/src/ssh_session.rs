//! SSH 会话占位实现
//!
//! 设计意图（尚未实现）：
//! - PTY 与 SFTP 使用两条独立连接，避免高延迟下的 EAGAIN 死锁；
//! - SFTP 写入带 5 秒超时，超时后重建通道。
//!
//! 这些只是计划，不是现状。依赖里 `thrussh` 目前是关闭的，
//! 所以这个类型只能保存配置，不能建立连接。

#[derive(Debug, Default, Clone)]
pub struct SshSession {
    pub host: String,
    pub port: u16,
    pub connected: bool,
}

impl SshSession {
    pub fn new(host: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port: 22,
            connected: false,
        }
    }

    pub fn with_port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    /// 占位：真实实现需要 thrussh 客户端 + 独立通道 + 超时复位。
    pub fn connect(&mut self) -> anyhow::Result<()> {
        anyhow::bail!("SSH 远程会话尚未实现（{}:{}）", self.host, self.port)
    }
}
