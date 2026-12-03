//! Jupyter Notebook 支持

pub mod kernel_manager;
// pub mod cell_renderer;  // 暂时禁用

pub use kernel_manager::KernelManager;
