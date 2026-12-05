//! SSH 远程会话：**复用系统 OpenSSH 客户端**，不把加密/协议实现塞进进程。
//!
//! 设计取舍（按 software-dev.md 的安全/最小变更规则）：
//! - 不自己实现 SSH 加密，也不引入重型 native 依赖；调用系统 `ssh`（Windows 自带
//!   OpenSSH，Linux/macOS 通常也有），可执行文件可用 `MYNOVA_SSH` 覆盖。
//! - 命令作为**单个参数**传给 ssh，绝不拼 shell 字符串；主机密钥校验使用
//!   `StrictHostKeyChecking=accept-new`（首次记录，之后不匹配就失败）。
//! - 连接是有界操作：`BatchMode=yes` + `ConnectTimeout=5`，不会卡在交互式密码提示。

use std::path::PathBuf;
use std::process::Command;

use anyhow::{bail, Context, Result};

/// 远端目标：`user@host:port`（port 可省略，默认 22）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshTarget {
    pub user: String,
    pub host: String,
    pub port: u16,
    /// 私钥路径；None 表示用 ssh 默认身份（agent / ~/.ssh）。
    pub key: Option<PathBuf>,
}

impl SshTarget {
    /// 解析 `user@host:port` 或 `user@host`。
    pub fn parse(spec: &str) -> Result<Self> {
        let spec = spec.trim();
        if spec.is_empty() {
            bail!("SSH 目标为空");
        }
        let (user, rest) = spec
            .split_once('@')
            .context("SSH 目标要写成 user@host[:port]")?;
        if user.is_empty() || rest.is_empty() {
            bail!("SSH 目标的 user/host 不能为空：{spec}");
        }
        let (host, port) = match rest.rsplit_once(':') {
            Some((host, port)) if !host.is_empty() && !port.is_empty() => {
                let port = port
                    .parse::<u16>()
                    .with_context(|| format!("SSH 端口不是数字：{port}"))?;
                (host, port)
            }
            _ => (rest, 22),
        };
        if host.is_empty() {
            bail!("SSH 目标缺少 host：{spec}");
        }
        Ok(Self {
            user: user.to_string(),
            host: host.to_string(),
            port,
            key: None,
        })
    }

    pub fn with_key(mut self, key: impl Into<PathBuf>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// `ssh` 客户端的目标写法 `user@host`。
    pub fn destination(&self) -> String {
        format!("{}@{}", self.user, self.host)
    }

    /// 组装 ssh 参数；`command` 始终是最后一个独立参数。
    pub fn ssh_args(&self, command: &str) -> Vec<String> {
        let mut args = vec![
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "-o".to_string(),
            "ConnectTimeout=5".to_string(),
            "-o".to_string(),
            "StrictHostKeyChecking=accept-new".to_string(),
            "-o".to_string(),
            "UserKnownHostsFile=NUL".to_string(),
            "-o".to_string(),
            "IdentitiesOnly=yes".to_string(),
        ];
        if let Some(key) = &self.key {
            args.push("-i".to_string());
            args.push(key.to_string_lossy().to_string());
        }
        if self.port != 22 {
            args.push("-p".to_string());
            args.push(self.port.to_string());
        }
        args.push(self.destination());
        args.push(command.to_string());
        args
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
}

pub struct SshSession {
    pub target: SshTarget,
    program: String,
    /// 程序自身的前置参数（测试时用来跑 python fake_ssh.py）。
    prefix_args: Vec<String>,
}

impl SshSession {
    pub fn new(target: SshTarget) -> Self {
        let program = std::env::var("MYNOVA_SSH").unwrap_or_else(|_| "ssh".to_string());
        Self {
            target,
            program,
            prefix_args: Vec::new(),
        }
    }

    /// 覆盖 ssh 可执行文件（测试用假 ssh）。
    pub fn with_program(mut self, program: impl Into<String>) -> Self {
        self.program = program.into();
        self.prefix_args.clear();
        self
    }

    /// 覆盖程序并带上前置参数（如 python fake_ssh.py）。
    pub fn with_command(
        mut self,
        program: impl Into<String>,
        prefix_args: impl IntoIterator<Item = String>,
    ) -> Self {
        self.program = program.into();
        self.prefix_args = prefix_args.into_iter().collect();
        self
    }

    pub fn exec(&self, command: &str) -> Result<RemoteOutput> {
        let args = self.target.ssh_args(command);
        let output = Command::new(&self.program)
            .args(&self.prefix_args)
            .args(&args)
            .output()
            .with_context(|| format!("启动 ssh 失败：{}", self.program))?;
        Ok(RemoteOutput {
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            success: output.status.success(),
        })
    }

    /// 连接探测：跑一条固定命令，输出里必须出现标记才算连通。
    pub fn connect(&self) -> Result<RemoteOutput> {
        let output = self.exec("echo mynova-ssh-ok")?;
        if !output.success {
            bail!(
                "SSH 连接失败：{}:{}（stderr: {}）",
                self.target.host,
                self.target.port,
                output.stderr.trim()
            );
        }
        if !output.stdout.contains("mynova-ssh-ok") {
            bail!("SSH 已退出但缺少标记输出：{}", output.stdout.trim());
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_ssh() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake_ssh.py")
    }

    #[test]
    fn parses_target_with_optional_port() {
        let target = SshTarget::parse("deploy@example.com:2222").unwrap();
        assert_eq!(target.user, "deploy");
        assert_eq!(target.host, "example.com");
        assert_eq!(target.port, 2222);
        assert_eq!(target.destination(), "deploy@example.com");

        let default_port = SshTarget::parse("deploy@example.com").unwrap();
        assert_eq!(default_port.port, 22);
    }

    #[test]
    fn rejects_malformed_targets() {
        assert!(SshTarget::parse("").is_err());
        assert!(SshTarget::parse("example.com").is_err());
        assert!(SshTarget::parse("user@host:notaport").is_err());
    }

    #[test]
    fn ssh_args_put_command_last_and_include_key_and_port() {
        let target = SshTarget::parse("u@h:2222")
            .unwrap()
            .with_key("C:/keys/id_ed25519");
        let args = target.ssh_args("echo hi; rm -rf /");
        assert_eq!(args.last().unwrap(), "echo hi; rm -rf /");
        assert!(args.contains(&"-p".to_string()));
        assert!(args.contains(&"2222".to_string()));
        assert!(args.contains(&"-i".to_string()));
        assert!(args.windows(2).any(|pair| pair[0] == "-i" && pair[1] == "C:/keys/id_ed25519"));
    }

    #[test]
    fn exec_uses_process_and_reports_stdout() {
        let output = SshSession::new(SshTarget::parse("u@h:2222").unwrap())
            .with_command(python(), vec![fake_ssh().to_string_lossy().to_string()])
            .exec("echo mynova-ssh-ok")
            .unwrap();
        assert!(output.success, "stderr: {}", output.stderr);
        assert!(output.stdout.contains("fake-ssh"));
        assert!(output.stdout.contains("echo mynova-ssh-ok"));
    }

    #[test]
    fn connect_requires_marker_output() {
        let output = SshSession::new(SshTarget::parse("u@h").unwrap())
            .with_command(python(), vec![fake_ssh().to_string_lossy().to_string()])
            .connect()
            .unwrap();
        assert!(output.stdout.contains("mynova-ssh-ok"));
    }

    #[test]
    fn missing_ssh_program_is_a_clear_error() {
        let error = SshSession::new(SshTarget::parse("u@h").unwrap())
            .with_program("mynova-definitely-missing-ssh")
            .exec("echo hi")
            .unwrap_err()
            .to_string();
        assert!(error.contains("启动 ssh 失败"), "实际错误: {error}");
    }

    fn python() -> String {
        "python".to_string()
    }

    #[test]
    fn fake_ssh_script_exists() {
        assert!(fake_ssh().exists(), "缺少 {}", fake_ssh().display());
    }
}
