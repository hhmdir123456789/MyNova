//! LSP 客户端：JSON-RPC over stdio（initialize / didOpen / diagnostics / definition / rename）。
//!
//! 从 `mynova-app/src/lsp.rs` 迁入 crate 层；不依赖 tokio，读线程负责分帧与路由。

pub mod lsp;

pub use lsp::*;
