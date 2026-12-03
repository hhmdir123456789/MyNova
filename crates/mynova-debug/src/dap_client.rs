//! DAP 客户端占位
pub struct Debugger;
impl Debugger {
    pub fn new() -> Self { Self }
    pub fn set_breakpoint(&mut self, _file: &str, _line: usize) {}
}
