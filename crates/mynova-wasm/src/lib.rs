//! WASM 沙箱插件系统：默认拒绝能力 + 燃料上限（见 [`sandbox`]）。
//!
//! 边界：没有 WASI（文件/网络/环境变量），只暴露 `mynova.log`；每次运行
//! 消耗固定燃料，死循环会 trap。GUI 的「WASM 沙箱」命令跑 [`DEMO_WAT`]。

pub mod host;
pub mod sandbox;

pub use host::{SandboxState, LOG_MODULE, LOG_NAME, MAX_LOG_BYTES};
pub use sandbox::{RunOutcome, Sandbox, DEFAULT_FUEL, DEMO_WAT};
