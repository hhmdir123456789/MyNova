//! 极简 ANSI 终端屏幕模型
//!
//! 只实现"看清一台终端"必需的部分：字符网格、换行/回显、光标移动、
//! 清屏/清行、SGR 前景/背景色、滚动。不做备用屏、鼠标上报、宽字符列宽。
//!
//! 不变量：`cells.len() == rows * cols`；光标始终在网格内。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: [u8; 3],
    pub bg: Option<[u8; 3]>,
}

pub const DEFAULT_FG: [u8; 3] = [220, 220, 220];
const DEFAULT_BG: [u8; 3] = [36, 36, 36];

#[derive(Clone)]
pub struct Screen {
    pub rows: usize,
    pub cols: usize,
    cells: Vec<Cell>,
    pub row: usize,
    pub col: usize,
    fg: [u8; 3],
    bg: Option<[u8; 3]>,
    state: State,
}

#[derive(Clone)]
enum State {
    Ground,
    Esc,
    Csi(String),
    Osc,
}

impl Screen {
    pub fn new(rows: usize, cols: usize) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Self {
            rows,
            cols,
            cells: vec![blank_cell(); rows * cols],
            row: 0,
            col: 0,
            fg: DEFAULT_FG,
            bg: None,
            state: State::Ground,
        }
    }

    #[allow(dead_code)]
    pub fn resize(&mut self, rows: usize, cols: usize) {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if rows == self.rows && cols == self.cols {
            return;
        }
        let mut cells = vec![blank_cell(); rows * cols];
        for row in 0..rows.min(self.rows) {
            for col in 0..cols.min(self.cols) {
                cells[row * cols + col] = self.cells[row * self.cols + col];
            }
        }
        self.rows = rows;
        self.cols = cols;
        self.cells = cells;
        self.row = self.row.min(rows - 1);
        self.col = self.col.min(cols - 1);
    }

    pub fn feed(&mut self, input: &str) {
        for ch in input.chars() {
            self.feed_char(ch);
        }
    }

    fn feed_char(&mut self, ch: char) {
        let state = self.state.clone();
        self.state = State::Ground;
        match state {
            State::Ground => match ch {
                '\u{1b}' => self.state = State::Esc,
                '\r' => self.col = 0,
                '\n' => self.newline(),
                '\u{8}' => {
                    if self.col > 0 {
                        self.col -= 1;
                    }
                }
                '\t' => {
                    let next = ((self.col / 8) + 1) * 8;
                    self.col = next.min(self.cols - 1);
                }
                c if !c.is_control() => self.put(c),
                _ => {}
            },
            State::Esc => match ch {
                '[' => self.state = State::Csi(String::new()),
                ']' => self.state = State::Osc,
                _ => {}
            },
            State::Csi(mut buffer) => {
                if is_csi_final(ch) {
                    self.handle_csi(ch, &buffer);
                } else {
                    buffer.push(ch);
                    if buffer.len() < 32 {
                        self.state = State::Csi(buffer);
                    }
                }
            }
            State::Osc => {
                if ch == '\u{7}' {
                    self.state = State::Ground;
                } else if ch == '\u{1b}' {
                    self.state = State::Esc;
                } else {
                    self.state = State::Osc;
                }
            }
        }
    }

    fn put(&mut self, ch: char) {
        let index = self.row * self.cols + self.col;
        if index < self.cells.len() {
            self.cells[index] = Cell {
                ch,
                fg: self.fg,
                bg: self.bg,
            };
        }
        self.col += 1;
        if self.col >= self.cols {
            self.col = 0;
            self.newline();
        }
    }

    fn newline(&mut self) {
        if self.row + 1 >= self.rows {
            self.cells.drain(0..self.cols);
            self.cells
                .resize(self.rows * self.cols, blank_cell());
            self.row = self.rows - 1;
        } else {
            self.row += 1;
        }
    }

    fn handle_csi(&mut self, final_byte: char, buffer: &str) {
        let params: Vec<Option<usize>> = buffer
            .split(';')
            .map(|part| part.parse::<usize>().ok())
            .collect();
        let first = params.first().copied().flatten().unwrap_or(1).max(1);
        let second = params.get(1).copied().flatten().unwrap_or(1).max(1);
        match final_byte {
            'A' => self.row = self.row.saturating_sub(first),
            'B' => self.row = (self.row + first).min(self.rows - 1),
            'C' => self.col = (self.col + first).min(self.cols - 1),
            'D' => self.col = self.col.saturating_sub(first),
            'G' => self.col = (first - 1).min(self.cols - 1),
            'd' => self.row = (first - 1).min(self.rows - 1),
            'H' | 'f' => {
                self.row = (first - 1).min(self.rows - 1);
                self.col = (second - 1).min(self.cols - 1);
            }
            'J' => self.erase_display(params.first().copied().flatten().unwrap_or(0)),
            'K' => self.erase_line(params.first().copied().flatten().unwrap_or(0)),
            'm' => self.apply_sgr(&params),
            _ => {}
        }
    }

    fn erase_display(&mut self, mode: usize) {
        match mode {
            2 | 3 => {
                for cell in &mut self.cells {
                    *cell = blank_cell();
                }
                self.row = 0;
                self.col = 0;
            }
            0 => {
                let start = (self.row * self.cols + self.col).min(self.cells.len());
                for cell in &mut self.cells[start..] {
                    *cell = blank_cell();
                }
            }
            _ => {}
        }
    }

    fn erase_line(&mut self, mode: usize) {
        let base = self.row * self.cols;
        let cursor_col = self.col;
        match mode {
            0 => {
                for col in cursor_col..self.cols {
                    self.cells[base + col] = blank_cell();
                }
            }
            1 => {
                for col in 0..=cursor_col.min(self.cols - 1) {
                    self.cells[base + col] = blank_cell();
                }
            }
            2 => {
                for col in 0..self.cols {
                    self.cells[base + col] = blank_cell();
                }
            }
            _ => {}
        }
    }

    fn apply_sgr(&mut self, params: &[Option<usize>]) {
        if params.is_empty() {
            self.fg = DEFAULT_FG;
            self.bg = None;
            return;
        }
        for param in params {
            match param.unwrap_or(0) {
                0 => {
                    self.fg = DEFAULT_FG;
                    self.bg = None;
                }
                1 => {}
                30..=37 => self.fg = basic_color((param.unwrap_or(0) - 30) as usize, false),
                39 => self.fg = DEFAULT_FG,
                40..=47 => self.bg = Some(basic_color((param.unwrap_or(0) - 40) as usize, false)),
                49 => self.bg = None,
                90..=97 => self.fg = basic_color((param.unwrap_or(0) - 90) as usize, true),
                100..=107 => {
                    self.bg = Some(basic_color((param.unwrap_or(0) - 100) as usize, true))
                }
                _ => {}
            }
        }
    }

    /// 每行的 (文本, 前景色) 片段，背景色暂不参与渲染。
    pub fn lines(&self) -> Vec<Vec<(String, [u8; 3])>> {
        let mut lines = Vec::with_capacity(self.rows);
        for row in 0..self.rows {
            let mut spans: Vec<(String, [u8; 3])> = Vec::new();
            for col in 0..self.cols {
                let cell = self.cells[row * self.cols + col];
                if let Some((text, color)) = spans.last_mut() {
                    if *color == cell.fg {
                        text.push(cell.ch);
                        continue;
                    }
                }
                spans.push((cell.ch.to_string(), cell.fg));
            }
            // 去掉行尾空白，避免整屏空白占满宽度
            while let Some((text, _)) = spans.last_mut() {
                let trimmed = text.trim_end().len();
                if trimmed == 0 {
                    spans.pop();
                } else {
                    text.truncate(trimmed);
                    break;
                }
            }
            lines.push(spans);
        }
        lines
    }

    pub fn background(&self) -> [u8; 3] {
        self.bg.unwrap_or(DEFAULT_BG)
    }
}

fn blank_cell() -> Cell {
    Cell {
        ch: ' ',
        fg: DEFAULT_FG,
        bg: None,
    }
}

fn is_csi_final(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '@' || ch == '`' || ch == '~'
}

fn basic_color(index: usize, bright: bool) -> [u8; 3] {
    const NORMAL: [[u8; 3]; 8] = [
        [30, 30, 30],
        [205, 49, 49],
        [13, 188, 121],
        [229, 229, 16],
        [36, 114, 200],
        [188, 63, 188],
        [17, 168, 205],
        [229, 229, 229],
    ];
    const BRIGHT: [[u8; 3]; 8] = [
        [102, 102, 102],
        [241, 76, 76],
        [35, 209, 139],
        [245, 245, 67],
        [59, 142, 234],
        [214, 112, 214],
        [41, 184, 219],
        [255, 255, 255],
    ];
    if bright {
        BRIGHT[index % 8]
    } else {
        NORMAL[index % 8]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_plain_text_and_wraps() {
        let mut screen = Screen::new(3, 5);
        screen.feed("hello world");
        let lines = screen.lines();
        assert_eq!(lines[0][0].0, "hello");
        assert!(lines[1].iter().map(|(t, _)| t.as_str()).collect::<String>().starts_with(" worl"));
    }

    #[test]
    fn crlf_moves_to_next_line_start() {
        let mut screen = Screen::new(4, 10);
        screen.feed("ab\r\ncd");
        let lines = screen.lines();
        assert_eq!(lines[0][0].0, "ab");
        assert_eq!(lines[1][0].0, "cd");
        assert_eq!(screen.row, 1);
        assert_eq!(screen.col, 2);
    }

    #[test]
    fn cursor_positioning_and_clear() {
        let mut screen = Screen::new(5, 10);
        screen.feed("abc\x1b[2J\x1b[Hxy");
        let lines = screen.lines();
        assert_eq!(lines[0][0].0, "xy");
        assert!(lines[1].is_empty());
    }

    #[test]
    fn sgr_sets_colors() {
        let mut screen = Screen::new(2, 10);
        screen.feed("\x1b[31mR\x1b[0mG");
        let line = &screen.lines()[0];
        assert_eq!(line.len(), 2);
        assert_eq!(line[0].0, "R");
        assert_eq!(line[0].1, [205, 49, 49]);
        assert_eq!(line[1].1, DEFAULT_FG);
    }

    #[test]
    fn scrolls_when_full() {
        let mut screen = Screen::new(2, 10);
        screen.feed("one\r\ntwo\r\nthree");
        let lines = screen.lines();
        assert_eq!(lines[0][0].0, "two");
        assert_eq!(lines[1][0].0, "three");
    }

    #[test]
    fn cursor_movement_sequences() {
        let mut screen = Screen::new(5, 10);
        screen.feed("\x1b[3;4HX");
        assert_eq!(screen.cells[(2) * 10 + 3].ch, 'X');
        screen.feed("\x1b[1A"); // 上一行
        assert_eq!(screen.row, 1);
        screen.feed("\x1b[2D"); // 左移两列
        assert_eq!(screen.col, 2);
    }
}
