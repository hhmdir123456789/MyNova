//! 极简 ANSI 终端屏幕模型
//!
//! 支持：字符网格、宽字符（CJK 占两列）、前景/背景色、光标移动、
//! 清屏/清行、滚动区域（DECSTBM）、备用屏（1049/1047/47）。
//!
//! 不变量：`cells.len() == rows * cols`；光标在网格内；`scroll_top <= row <= scroll_bottom`。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: [u8; 3],
    pub bg: Option<[u8; 3]>,
    /// 宽字符占用的第二列，渲染时跳过。
    pub continuation: bool,
}

pub const DEFAULT_FG: [u8; 3] = [220, 220, 220];
const DEFAULT_BG: [u8; 3] = [36, 36, 36];

#[derive(Clone)]
struct Buffer {
    cells: Vec<Cell>,
    row: usize,
    col: usize,
    scroll_top: usize,
    scroll_bottom: usize,
}

#[derive(Clone)]
pub struct Screen {
    pub rows: usize,
    pub cols: usize,
    buffer: Buffer,
    saved: Option<Box<Buffer>>,
    pub version: u64,
    pub row: usize,
    pub col: usize,
    fg: [u8; 3],
    bg: Option<[u8; 3]>,
    state: State,
    /// 需要回写给程序端的序列（DSR/DA）。
    responses: Vec<String>,
    /// 滚出屏幕顶部的历史行（最多 HISTORY_LIMIT 行）。
    history: Vec<Vec<Cell>>,
    /// 鼠标上报模式：0=关，1000=点击，1002=拖拽，1003=移动。
    mouse_mode: u16,
    /// 1006：SGR 扩展鼠标坐标。
    sgr_mouse: bool,
}

const HISTORY_LIMIT: usize = 2000;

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
            buffer: Buffer {
                cells: vec![blank_cell(); rows * cols],
                version: 0,
            row: 0,
                col: 0,
                scroll_top: 0,
                scroll_bottom: rows - 1,
            },
            saved: None,
            version: 0,
            row: 0,
            col: 0,
            fg: DEFAULT_FG,
            bg: None,
            state: State::Ground,
            responses: Vec::new(),
            history: Vec::new(),
            mouse_mode: 0,
            sgr_mouse: false,
        }
    }

    pub fn feed(&mut self, input: &str) {
        for ch in input.chars() {
            self.feed_char(ch);
        }
        self.version = self.version.wrapping_add(1);
    }

    /// 调整网格尺寸（保留左上角内容，光标/滚动区夹紧）。
    pub fn resize(&mut self, rows: usize, cols: usize) {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if rows == self.rows && cols == self.cols {
            return;
        }
        let mut cells = vec![blank_cell(); rows * cols];
        for row in 0..rows.min(self.rows) {
            for col in 0..cols.min(self.cols) {
                cells[row * cols + col] = self.buffer.cells[row * self.cols + col];
            }
        }
        self.rows = rows;
        self.cols = cols;
        self.version = self.version.wrapping_add(1);
        self.buffer.cells = cells;
        self.buffer.scroll_top = 0;
        self.buffer.scroll_bottom = rows - 1;
        self.row = self.row.min(rows - 1);
        self.col = self.col.min(cols - 1);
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
        let width = char_width(ch);
        if self.col + width > self.cols {
            self.col = 0;
            self.newline();
        }
        let index = self.row * self.cols + self.col;
        if index < self.buffer.cells.len() {
            self.buffer.cells[index] = Cell {
                ch,
                fg: self.fg,
                bg: self.bg,
                continuation: false,
            };
            if width == 2 && index + 1 < self.buffer.cells.len() {
                self.buffer.cells[index + 1] = Cell {
                    ch: ' ',
                    fg: self.fg,
                    bg: self.bg,
                    continuation: true,
                };
            }
        }
        self.col += width;
        if self.col >= self.cols {
            self.col = 0;
            self.newline();
        }
    }

    fn newline(&mut self) {
        if self.row == self.buffer.scroll_bottom {
            self.scroll_region_up(1);
        } else if self.row + 1 < self.rows {
            self.row += 1;
        } else {
            self.scroll_region_up(1);
        }
    }

    fn scroll_region_up(&mut self, count: usize) {
        let top = self.buffer.scroll_top;
        let bottom = self.buffer.scroll_bottom.min(self.rows - 1);
        if top >= bottom {
            return;
        }
        for _ in 0..count.max(1) {
            // 只有整屏滚动才记历史；区域滚动（如编辑器状态栏）不污染回看
            if top == 0 {
                let removed: Vec<Cell> = (0..self.cols)
                    .map(|col| self.buffer.cells[col])
                    .collect();
                self.history.push(removed);
                if self.history.len() > HISTORY_LIMIT {
                    self.history.remove(0);
                }
            }
            for row in top..bottom {
                for col in 0..self.cols {
                    self.buffer.cells[row * self.cols + col] =
                        self.buffer.cells[(row + 1) * self.cols + col];
                }
            }
            for col in 0..self.cols {
                self.buffer.cells[bottom * self.cols + col] = blank_cell();
            }
        }
    }

    fn scroll_region_down(&mut self, count: usize) {
        let top = self.buffer.scroll_top;
        let bottom = self.buffer.scroll_bottom.min(self.rows - 1);
        if top >= bottom {
            return;
        }
        for _ in 0..count.max(1) {
            for row in (top + 1..=bottom).rev() {
                for col in 0..self.cols {
                    self.buffer.cells[row * self.cols + col] =
                        self.buffer.cells[(row - 1) * self.cols + col];
                }
            }
            for col in 0..self.cols {
                self.buffer.cells[top * self.cols + col] = blank_cell();
            }
        }
    }

    fn handle_csi(&mut self, final_byte: char, buffer: &str) {
        let private = buffer.starts_with('?');
        let body = buffer.trim_start_matches('?');
        let params: Vec<Option<usize>> = body
            .split(';')
            .map(|part| part.parse::<usize>().ok())
            .collect();
        let first = params.first().copied().flatten().unwrap_or(1).max(1);
        let second = params.get(1).copied().flatten().unwrap_or(1).max(1);

        if private {
            match final_byte {
                'h' => {
                    match first {
                        1000 | 1002 | 1003 => self.mouse_mode = first as u16,
                        1006 => self.sgr_mouse = true,
                        1049 | 1047 | 47 => self.enter_alt_screen(),
                        _ => {}
                    }
                }
                'l' => {
                    match first {
                        1000 | 1002 | 1003 => self.mouse_mode = 0,
                        1006 => self.sgr_mouse = false,
                        1049 | 1047 | 47 => self.leave_alt_screen(),
                        _ => {}
                    }
                }
                _ => {}
            }
            return;
        }

        match final_byte {
            'A' => self.row = self.row.saturating_sub(first),            'B' => self.row = (self.row + first).min(self.rows - 1),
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
            'r' => {
                let top = first - 1;
                let bottom = params
                    .get(1)
                    .copied()
                    .flatten()
                    .map(|value| value.saturating_sub(1))
                    .unwrap_or(self.rows - 1)
                    .min(self.rows - 1);
                if top < bottom {
                    self.buffer.scroll_top = top;
                    self.buffer.scroll_bottom = bottom;
                    self.row = 0;
                    self.col = 0;
                }
            }
            'S' => self.scroll_region_up(first),
            'T' => self.scroll_region_down(first),
            'n' => {
                if first == 6 {
                    self.responses
                        .push(format!("\u{1b}[{};{}R", self.row + 1, self.col + 1));
                }
            }
            'c' => self.responses.push("\u{1b}[?1;2c".to_string()),
            _ => {}
        }
    }

    /// 取走待回写的终端应答（DSR 光标位置、DA 设备属性）。
    pub fn take_responses(&mut self) -> Vec<String> {
        std::mem::take(&mut self.responses)
    }

    fn enter_alt_screen(&mut self) {
        if self.saved.is_some() {
            return;
        }
        let keys = self.buffer.clone();
        self.saved = Some(Box::new(keys));
        self.buffer.cells = vec![blank_cell(); self.rows * self.cols];
        self.buffer.scroll_top = 0;
        self.buffer.scroll_bottom = self.rows - 1;
        self.row = 0;
        self.col = 0;
    }

    fn leave_alt_screen(&mut self) {
        if let Some(saved) = self.saved.take() {
            self.buffer = *saved;
            self.row = self.buffer.row;
            self.col = self.buffer.col;
        }
    }

    fn erase_display(&mut self, mode: usize) {
        match mode {
            2 | 3 => {
                for cell in &mut self.buffer.cells {
                    *cell = blank_cell();
                }
                self.row = 0;
                self.col = 0;
            }
            0 => {
                let start =
                    (self.row * self.cols + self.col).min(self.buffer.cells.len());
                for cell in &mut self.buffer.cells[start..] {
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
                    self.buffer.cells[base + col] = blank_cell();
                }
            }
            1 => {
                for col in 0..=cursor_col.min(self.cols - 1) {
                    self.buffer.cells[base + col] = blank_cell();
                }
            }
            2 => {
                for col in 0..self.cols {
                    self.buffer.cells[base + col] = blank_cell();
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

    /// 每行的 (文本, 前景色, 背景色) 片段；宽字符的第二列被跳过。
    #[allow(dead_code)]
    pub fn lines(&self) -> Vec<Vec<(String, [u8; 3], Option<[u8; 3]>)>> {
        (0..self.rows)
            .map(|row| self.row_spans(row))
            .collect()
    }

    fn row_spans(&self, row: usize) -> Vec<(String, [u8; 3], Option<[u8; 3]>)> {
        let mut spans: Vec<(String, [u8; 3], Option<[u8; 3]>)> = Vec::new();
        for col in 0..self.cols {
            let cell = self.buffer.cells[row * self.cols + col];
            if cell.continuation {
                continue;
            }
            if let Some((text, fg, bg)) = spans.last_mut() {
                if *fg == cell.fg && *bg == cell.bg {
                    text.push(cell.ch);
                    continue;
                }
            }
            spans.push((cell.ch.to_string(), cell.fg, cell.bg));
        }
        while let Some((text, _, _)) = spans.last_mut() {
            let trimmed = text.trim_end().len();
            if trimmed == 0 {
                spans.pop();
            } else {
                text.truncate(trimmed);
                break;
            }
        }
        spans
    }

    /// 供回看使用的视口：`offset > 0` 表示从历史里往回看多少行。
    /// 返回 (行片段, 光标)；回看时没有光标。
    pub fn view(
        &self,
        offset: usize,
        max_rows: usize,
    ) -> (
        Vec<Vec<(String, [u8; 3], Option<[u8; 3]>)>>,
        Option<(usize, usize)>,
        usize,
    ) {
        let max_rows = max_rows.max(1);
        let mut combined: Vec<Vec<(String, [u8; 3], Option<[u8; 3]>)>> = self
            .history
            .iter()
            .map(|cells| row_spans_from(cells))
            .collect();
        for row in 0..self.rows {
            combined.push(self.row_spans(row));
        }
        if offset == 0 {
            let start = combined.len().saturating_sub(max_rows);
            return (
                combined[start..].to_vec(),
                Some((self.row.saturating_sub(start), self.col)),
                start,
            );
        }
        let end = combined.len().saturating_sub(offset.min(combined.len()));
        let start = end.saturating_sub(max_rows);
        (combined[start..end.max(start)].to_vec(), None, start)
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub fn mouse_mode(&self) -> u16 {
        self.mouse_mode
    }

    #[allow(dead_code)]
    pub fn sgr_mouse(&self) -> bool {
        self.sgr_mouse
    }

    /// 编码鼠标事件（X10 或 SGR），坐标 0-based，输出 1-based。
    pub fn encode_mouse(&self, button: u8, x: usize, y: usize, release: bool) -> String {
        if self.sgr_mouse {
            let letter = if release { 'm' } else { 'M' };
            format!(
                "\u{1b}[<{};{};{}{}",
                button,
                x + 1,
                y + 1,
                letter
            )
        } else {
            let code = if release { 3 } else { button };
            let bx = (32 + code as usize).min(255) as u8;
            let by = (32 + x + 1).min(255) as u8;
            let bz = (32 + y + 1).min(255) as u8;
            let mut out = String::from("\u{1b}[M");
            out.push(bx as char);
            out.push(by as char);
            out.push(bz as char);
            out
        }
    }

    /// 跨历史/当前屏的绝对选择文本；(行, 列) 的绝对行 = history.len() + 当前屏行。
    pub fn absolute_text(&self, start: (usize, usize), end: (usize, usize)) -> String {
        let mut lines: Vec<String> = self
            .history
            .iter()
            .map(|cells| cells_text_for_copy(cells).trim_end().to_string())
            .collect();
        for row in 0..self.rows {
            lines.push(
                cells_text_for_copy(
                    &self.buffer.cells[row * self.cols..(row + 1) * self.cols],
                )
                .trim_end()
                .to_string(),
            );
        }
        // \u{1} 是宽字符第二列的占位，保证列号与屏幕列一致，复制时剔除
        slice_selection(&lines, start, end)
            .replace('\u{1}', "")
            .trim_end()
            .to_string()
    }

    pub fn background(&self) -> [u8; 3] {
        self.bg.unwrap_or(DEFAULT_BG)
    }
}

fn blank_cell() -> Cell {    Cell {
        ch: ' ',
        fg: DEFAULT_FG,
        bg: None,
        continuation: false,
    }
}

fn char_width(ch: char) -> usize {
    let code = ch as u32;
    let wide = matches!(
        code,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD
    );
    if wide {
        2
    } else {
        1
    }
}

fn row_spans_from(cells: &[Cell]) -> Vec<(String, [u8; 3], Option<[u8; 3]>)> {
    let mut spans: Vec<(String, [u8; 3], Option<[u8; 3]>)> = Vec::new();
    for cell in cells {
        if cell.continuation {
            continue;
        }
        if let Some((text, fg, bg)) = spans.last_mut() {
            if *fg == cell.fg && *bg == cell.bg {
                text.push(cell.ch);
                continue;
            }
        }
        spans.push((cell.ch.to_string(), cell.fg, cell.bg));
    }
    while let Some((text, _, _)) = spans.last_mut() {
        let trimmed = text.trim_end().len();
        if trimmed == 0 {
            spans.pop();
        } else {
            text.truncate(trimmed);
            break;
        }
    }
    spans
}

fn is_csi_final(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '@' || ch == '`' || ch == '~'
}


/// 复制用：保留宽字符第二列占位，使字符下标与屏幕列一一对应。
fn cells_text_for_copy(cells: &[Cell]) -> String {
    let mut text = String::new();
    for cell in cells {
        if cell.continuation {
            text.push('\u{1}');
        } else {
            text.push(cell.ch);
        }
    }
    text
}

fn slice_selection(
    lines: &[String],
    start: (usize, usize),
    end: (usize, usize),
) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let (r0, c0) = start;
    let (r1, c1) = end;
    let last = r1.min(lines.len().saturating_sub(1));
    let mut out = String::new();
    for row in r0..=last {
        let chars: Vec<char> = lines[row].chars().collect();
        let begin = if row == r0 { c0.min(chars.len()) } else { 0 };
        let finish = if row == r1 {
            (c1 + 1).min(chars.len())
        } else {
            chars.len()
        };
        if finish > begin {
            out.extend(&chars[begin..finish]);
        }
        if row < last {
            out.push('\n');
        }
    }
    out.trim_end_matches('\n').to_string()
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
        let before = screen.version;
        screen.feed("hello world");
        assert!(screen.version > before);
        let lines = screen.lines();
        assert_eq!(lines[0][0].0, "hello");
        assert_eq!(lines[1][0].0, " worl");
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
    fn sgr_sets_foreground_and_background() {
        let mut screen = Screen::new(2, 20);
        screen.feed("\x1b[31mR\x1b[0mG\x1b[44mB\x1b[0m");
        let line = &screen.lines()[0];
        assert_eq!(line[0].0, "R");
        assert_eq!(line[0].1, [205, 49, 49]);
        assert_eq!(line[1].1, DEFAULT_FG);
        assert_eq!(line[2].2, Some([36, 114, 200])); // 44 = 蓝底
    }

    #[test]
    fn wide_char_occupies_two_cells() {
        let mut screen = Screen::new(3, 10);
        screen.feed("中A");
        assert_eq!(screen.col, 3);
        assert!(screen.buffer.cells[1].continuation);
        let line = &screen.lines()[0];
        assert_eq!(line[0].0, "中A");
    }

    #[test]
    fn alternate_screen_switch_and_restore() {
        let mut screen = Screen::new(4, 10);
        screen.feed("main");
        screen.feed("\x1b[?1049h");
        screen.feed("alt");
        assert_eq!(screen.lines()[0][0].0, "alt");
        screen.feed("\x1b[?1049l");
        assert_eq!(screen.lines()[0][0].0, "main");
    }

    #[test]
    fn scroll_region_limits_scrolling() {
        let mut screen = Screen::new(5, 10);
        screen.feed("a\r\nb\r\nc\r\nd\r\ne");
        // 只看 2..4 行（1-based）滚动
        screen.feed("\x1b[2;3r");
        screen.feed("\x1b[3;1H");
        screen.feed("\r\nX");
        let lines = screen.lines();
        assert_eq!(lines[0][0].0, "a");
        assert_eq!(lines[1][0].0, "c");
        assert_eq!(lines[2][0].0, "X");
        assert_eq!(lines[3][0].0, "d");
    }

    #[test]
    fn answers_cursor_position_and_device_attribute() {
        let mut screen = Screen::new(24, 80);
        screen.feed("\x1b[6n");
        assert_eq!(screen.take_responses(), vec!["\u{1b}[1;1R"]);
        screen.feed("\x1b[3;4H\x1b[6n");
        assert_eq!(screen.take_responses(), vec!["\u{1b}[3;4R"]);
        screen.feed("\x1b[c");
        assert_eq!(screen.take_responses(), vec!["\u{1b}[?1;2c"]);
    }

    #[test]
    fn scrollback_keeps_old_lines_and_view_moves_back() {
        let mut screen = Screen::new(3, 20);
        for index in 0..12 {
            screen.feed(&format!("line-{index}\r\n"));
        }
        assert_eq!(screen.history_len(), 10);
        let (live, caret, _) = screen.view(0, 3);
        assert!(caret.is_some());
        assert_eq!(live[1][0].0, "line-11");
        let (older, caret, _) = screen.view(3, 3);
        assert!(caret.is_none());
        assert_eq!(older[0][0].0, "line-7");
    }

    #[test]
    fn mouse_modes_and_encoding() {
        let mut screen = Screen::new(5, 10);
        screen.feed("\x1b[?1000h\x1b[?1006h");
        assert_eq!(screen.mouse_mode(), 1000);
        assert_eq!(
            screen.encode_mouse(0, 3, 2, false),
            "\u{1b}[<0;4;3M"
        );
        assert_eq!(
            screen.encode_mouse(0, 3, 2, true),
            "\u{1b}[<0;4;3m"
        );
        screen.feed("\x1b[?1006l\x1b[?1002h");
        assert_eq!(screen.mouse_mode(), 1002);
        let x10 = screen.encode_mouse(0, 0, 0, false);
        assert!(x10.starts_with("\u{1b}[M"));
        screen.feed("\x1b[?1002l");
        assert_eq!(screen.mouse_mode(), 0);
    }

    #[test]
    fn absolute_text_spans_history() {
        let mut screen = Screen::new(3, 20);
        for index in 0..12 {
            screen.feed(&format!("line-{index}\r\n"));
        }
        // 绝对行 0 是 history 最早的一行
        assert_eq!(screen.absolute_text((0, 0), (1, 5)), "line-0\nline-1");
        // 绝对行 10 对应当前屏 line-10
        assert_eq!(screen.absolute_text((10, 0), (10, 6)), "line-10");
    }

    #[test]
    fn absolute_text_handles_wide_char_cells() {
        let mut screen = Screen::new(2, 10);
        screen.feed("中A");
        // 只选宽字符占的两列
        assert_eq!(screen.absolute_text((0, 0), (0, 1)), "中");
        // 选宽字符 + ASCII
        assert_eq!(screen.absolute_text((0, 0), (0, 2)), "中A");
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
        assert_eq!(screen.buffer.cells[2 * 10 + 3].ch, 'X');
        screen.feed("\x1b[1A");
        assert_eq!(screen.row, 1);
        screen.feed("\x1b[2D");
        assert_eq!(screen.col, 2);
    }
}
