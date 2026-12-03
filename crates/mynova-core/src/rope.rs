//! Rope 数据结构 - 高效的文本存储
//!
//! 索引约定：**所有公开位置参数都是字符（char / Unicode scalar）下标**，
//! 不是字节下标。文本内部仍用 UTF-8 的 `String` 存储，边界换算集中在
//! `byte_index` 里。历史上这里混用字节/字符下标，导致含中文的文档在
//! 插入、删除、查找时光标错位甚至 panic。

#[derive(Clone, Default)]
pub struct Rope {
    text: String,
}

impl Rope {
    pub fn new() -> Self {
        Self {
            text: String::new(),
        }
    }

    pub fn from_str(s: &str) -> Self {
        Self {
            text: s.to_string(),
        }
    }

    /// 字符数（不是字节数）。
    pub fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn to_string(&self) -> String {
        self.text.clone()
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// 把字符下标换算成字节下标；越界时夹到字符串末尾。
    fn byte_index(&self, char_idx: usize) -> usize {
        if char_idx == 0 {
            return 0;
        }
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(i, _)| i)
            .unwrap_or(self.text.len())
    }

    /// 在字符下标 `pos` 处插入文本。
    pub fn insert(&mut self, pos: usize, text: &str) {
        let byte = self.byte_index(pos);
        self.text.insert_str(byte, text);
    }

    /// 从字符下标 `pos` 起删除 `count` 个字符。
    pub fn remove(&mut self, pos: usize, count: usize) {
        if count == 0 {
            return;
        }
        let start = self.byte_index(pos);
        let end = self.byte_index(pos + count);
        if start < end {
            self.text.replace_range(start..end, "");
        }
    }

    pub fn char_at(&self, pos: usize) -> char {
        self.text.chars().nth(pos).unwrap_or('\0')
    }

    /// 按字符下标切片。
    pub fn slice(&self, start: usize, end: usize) -> String {
        let start_byte = self.byte_index(start);
        let end_byte = self.byte_index(end.max(start));
        self.text
            .get(start_byte..end_byte)
            .unwrap_or("")
            .to_string()
    }

    pub fn line_at_pos(&self, pos: usize) -> usize {
        self.text.chars().take(pos).filter(|&c| c == '\n').count()
    }

    pub fn col_at_pos(&self, pos: usize) -> usize {
        let mut col = 0;
        for (i, ch) in self.text.chars().enumerate() {
            if i >= pos {
                break;
            }
            if ch == '\n' {
                col = 0;
            } else {
                col += 1;
            }
        }
        col
    }

    /// 行首的字符下标（`pos` 所在行）。
    pub fn line_start(&self, pos: usize) -> usize {
        let mut start = 0;
        let mut idx = 0;
        for ch in self.text.chars() {
            if idx >= pos {
                break;
            }
            idx += 1;
            if ch == '\n' {
                start = idx;
            }
        }
        start
    }

    /// 行尾的字符下标，**不含**换行符。
    pub fn line_end(&self, pos: usize) -> usize {
        for (i, ch) in self.text.chars().enumerate() {
            if i >= pos && ch == '\n' {
                return i;
            }
        }
        self.len()
    }

    /// 行尾的字符下标，**含**换行符（没有换行时等于 `line_end`）。
    pub fn line_end_with_newline(&self, pos: usize) -> usize {
        let end = self.line_end(pos);
        if end < self.len() {
            end + 1
        } else {
            end
        }
    }

    /// 第 `line` 行行首的字符下标（行号从 0 开始，越界返回末尾）。
    pub fn line_start_of(&self, line: usize) -> usize {
        let mut current = 0;
        let mut idx = 0;
        for ch in self.text.chars() {
            if current == line {
                return idx;
            }
            idx += 1;
            if ch == '\n' {
                current += 1;
            }
        }
        idx
    }

    /// 第 `line` 行行尾的字符下标，不含换行符（行号从 0 开始，越界返回末尾）。
    pub fn line_end_of(&self, line: usize) -> usize {
        let mut current = 0;
        for (i, ch) in self.text.chars().enumerate() {
            if current == line && ch == '\n' {
                return i;
            }
            if ch == '\n' {
                current += 1;
            }
        }
        self.len()
    }

    /// 行数，空文档算 1 行。
    pub fn line_count(&self) -> usize {
        self.text.lines().count().max(1)
    }

    pub fn get_line(&self, line_num: usize) -> String {
        self.text
            .lines()
            .nth(line_num)
            .unwrap_or("")
            .to_string()
    }

    pub fn lines(&self) -> Vec<String> {
        self.text.lines().map(|s| s.to_string()).collect()
    }

    /// 查找全部出现位置（字符下标）。允许重叠，便于高亮。
    pub fn find_all(&self, query: &str) -> Vec<SearchResult> {
        let mut results = Vec::new();
        let needle: Vec<char> = query.chars().collect();
        if needle.is_empty() {
            return results;
        }
        let hay: Vec<char> = self.text.chars().collect();
        if hay.len() < needle.len() {
            return results;
        }

        let mut i = 0;
        while i + needle.len() <= hay.len() {
            if hay[i..i + needle.len()] == needle[..] {
                results.push(SearchResult {
                    start: i,
                    end: i + needle.len(),
                    line: self.line_at_pos(i),
                    col: self.col_at_pos(i),
                    text: query.to_string(),
                });
                i += 1;
            } else {
                i += 1;
            }
        }
        results
    }

    /// 全部替换（不重叠，从左到右），返回替换次数。
    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        let needle: Vec<char> = query.chars().collect();
        if needle.is_empty() {
            return 0;
        }
        let hay: Vec<char> = self.text.chars().collect();
        if hay.len() < needle.len() {
            return 0;
        }

        let mut out = String::with_capacity(self.text.len());
        let mut count = 0;
        let mut i = 0;
        while i < hay.len() {
            if i + needle.len() <= hay.len() && hay[i..i + needle.len()] == needle[..] {
                out.push_str(replacement);
                i += needle.len();
                count += 1;
            } else {
                out.push(hay[i]);
                i += 1;
            }
        }
        self.text = out;
        count
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    /// 字符下标（含）
    pub start: usize,
    /// 字符下标（不含）
    pub end: usize,
    pub line: usize,
    pub col: usize,
    pub text: String,
}
