//! 内核管理器占位
pub struct KernelManager;
impl KernelManager {
    pub fn new() -> Self { Self }
    pub fn execute_cell(&mut self, _code: &str) {}
}
