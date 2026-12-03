//! 终端占位实现
pub struct Terminal;
impl Terminal {
    pub fn new(_cols: u16, _rows: u16) -> Self { Self }
    pub fn write(&mut self, _data: &[u8]) {}
}
