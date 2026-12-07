//! 宿主能力（默认拒绝）：不链接 WASI，没有文件/网络/环境变量；
//! 只向插件暴露一个 `mynova.log(ptr, len)`，用于把文本写回宿主。

/// 宿主函数所在的 import 模块名。
pub const LOG_MODULE: &str = "mynova";
/// 宿主函数名。
pub const LOG_NAME: &str = "log";
/// 单次日志上限：超过就丢弃，避免插件用一条日志撑爆内存。
pub const MAX_LOG_BYTES: usize = 4096;
/// 只读打开项目文件（路径 jail）。
pub const READ_NAME: &str = "read_file";
/// 把内容写进 `.mynova/agent/staging`（不直接改项目）。
pub const STAGE_NAME: &str = "stage_write";
/// 单次读取上限。
pub const MAX_READ_BYTES: usize = 64 * 1024;
/// 单次 staging 写入上限。
pub const MAX_STAGE_BYTES: usize = 256 * 1024;

use std::path::PathBuf;

use wasmtime::{StoreLimits, StoreLimitsBuilder};

/// 单次沙箱内存上限（64 MiB）。
pub const MAX_MEMORY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub struct SandboxState {
    pub logs: Vec<String>,
    pub limits: StoreLimits,
    pub root: Option<PathBuf>,
    pub staged: Vec<(String, usize)>,
}

impl Default for SandboxState {
    fn default() -> Self {
        Self {
            logs: Vec::new(),
            limits: StoreLimitsBuilder::new()
                .memory_size(MAX_MEMORY_BYTES)
                .build(),
            root: None,
            staged: Vec::new(),
        }
    }
}
