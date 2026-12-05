//! 宿主能力（默认拒绝）：不链接 WASI，没有文件/网络/环境变量；
//! 只向插件暴露一个 `mynova.log(ptr, len)`，用于把文本写回宿主。

/// 宿主函数所在的 import 模块名。
pub const LOG_MODULE: &str = "mynova";
/// 宿主函数名。
pub const LOG_NAME: &str = "log";
/// 单次日志上限：超过就丢弃，避免插件用一条日志撑爆内存。
pub const MAX_LOG_BYTES: usize = 4096;

/// 沙箱的 Store 数据：插件通过 `mynova.log` 写进来的内容。
#[derive(Default, Debug)]
pub struct SandboxState {
    pub logs: Vec<String>,
}
