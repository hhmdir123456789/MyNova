//! DAP 图形化调试器：断点、协议分帧、调用栈/变量解析。
//!
//! - [`DapClient`]：启动调试适配器（stdin/stdout 上的 DAP），同步请求 + 事件队列；
//! - [`Breakpoints`]：按文件保存断点行；
//! - [`DebugFrame`] / [`format_variable`]：把 DAP 响应转成面板文本。

pub mod breakpoints;
pub mod dap_client;
pub mod variables;

pub use breakpoints::Breakpoints;
pub use dap_client::{read_message, write_message, DapClient};
pub use variables::{
    first_scope_reference, format_variable, format_variables, parse_stack_frames,
    parse_variables, DebugFrame,
};
