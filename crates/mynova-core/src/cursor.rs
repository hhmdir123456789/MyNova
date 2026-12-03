//! 光标位置管理

#[derive(Clone, Copy, Debug)]
pub struct Cursor {
    pub pos: usize,
    pub line: usize,
    pub col: usize,
}

impl Cursor {
    pub fn new(pos: usize) -> Self {
        Self {
            pos,
            line: 0,
            col: 0,
        }
    }

    pub fn set_pos(&mut self, pos: usize, line: usize, col: usize) {
        self.pos = pos;
        self.line = line;
        self.col = col;
    }
}
