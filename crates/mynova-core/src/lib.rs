//! 编辑器核心库
//!
//! 位置约定：`Rope`、`Editor.cursor.pos`、`Selection`、`SearchResult`
//! 全部使用**字符下标**。GUI 层不要再用字节长度去推断字符位置。

mod rope;
mod cursor;
mod conflict;
mod diff;
mod merge3;
mod outline;
mod edit;
mod selection;
pub mod search;
mod history;
pub mod grapheme;

pub use rope::Rope;
pub use rope::SearchResult;
pub use cursor::Cursor;
pub use conflict::{ConflictChoice, ConflictHunk, conflict_hunks, resolve_conflicts, resolve_conflicts_with};
pub use diff::{DiffKind, DiffLine, diff_lines};
pub use merge3::{MergeResult, merge3};
pub use outline::{OutlineItem, OutlineKind, outline};
pub use edit::Edit;
pub use selection::Selection;
pub use search::Search;
pub use history::History;

#[derive(Clone)]
pub struct Theme {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub cursor: [u8; 3],
    pub selection: [u8; 3],
    pub line_highlight: [u8; 3],
    pub gutter_bg: [u8; 3],
    pub status_bg: [u8; 3],
    pub status_fg: [u8; 3],
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: [36, 36, 36],
            fg: [220, 220, 220],
            cursor: [255, 255, 255],
            selection: [60, 80, 120],
            line_highlight: [50, 50, 50],
            gutter_bg: [28, 28, 28],
            status_bg: [60, 60, 60],
            status_fg: [200, 200, 200],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Gbk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

pub struct Editor {
    pub rope: Rope,
    pub cursor: Cursor,
    pub selection: Selection,
    pub search: Search,
    pub history: History,
    pub file_path: Option<std::path::PathBuf>,
    pub file_name: String,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub disk_modified: Option<std::time::SystemTime>,
    pub scroll_offset: usize,
    pub is_find_mode: bool,
    pub find_query: String,
    pub find_results: Vec<SearchResult>,
    pub current_find_index: usize,
}

impl Editor {
    pub fn new() -> Self {
        Self {
            rope: Rope::new(),
            cursor: Cursor::new(0),
            selection: Selection::new(),
            search: Search::new(),
            history: History::new(),
            file_path: None,
            file_name: String::from("未命名"),
            encoding: TextEncoding::Utf8,
            line_ending: LineEnding::Lf,
            disk_modified: None,
            scroll_offset: 0,
            is_find_mode: false,
            find_query: String::new(),
            find_results: Vec::new(),
            current_find_index: 0,
        }
    }

    pub fn set_text(&mut self, text: &str) {
        self.rope = Rope::from_str(text);
        self.cursor = Cursor::new(0);
        self.selection = Selection::new();
        self.history.clear();
        self.scroll_offset = 0;
        self.find_results.clear();
        self.current_find_index = 0;
    }

    /// 插入文本（有选区时先替换选区）。撤销单元是构造好的 `Edit`。
    pub fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let cursor_before = self.cursor.pos;
        let (start, removed) = if self.selection.is_empty() {
            (self.cursor.pos, String::new())
        } else {
            let (start, end) = self.selection.get_range();
            (start, self.rope.slice(start, end))
        };
        let inserted = text.to_string();
        let cursor_after = start + inserted.chars().count();
        self.commit_edit(Edit::new(
            start,
            removed,
            inserted,
            cursor_before,
            cursor_after,
        ));
    }

    pub fn delete_backward(&mut self) {
        if !self.selection.is_empty() {
            self.delete_selection();
            return;
        }
        if self.cursor.pos == 0 {
            return;
        }
        let start = self.cursor.pos - 1;
        let removed = self.rope.slice(start, self.cursor.pos);
        let cursor_before = self.cursor.pos;
        self.commit_edit(Edit::new(start, removed, "", cursor_before, start));
    }

    pub fn delete_forward(&mut self) {
        if !self.selection.is_empty() {
            self.delete_selection();
            return;
        }
        if self.cursor.pos >= self.rope.len() {
            return;
        }
        let start = self.cursor.pos;
        let removed = self.rope.slice(start, start + 1);
        let cursor_before = self.cursor.pos;
        self.commit_edit(Edit::new(start, removed, "", cursor_before, start));
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let (start, end) = self.selection.get_range();
        let removed = self.rope.slice(start, end);
        let cursor_before = self.cursor.pos;
        self.commit_edit(Edit::new(start, removed, "", cursor_before, start));
    }

    /// 删除当前整行（含行尾换行；末行则连同上一行的换行一起删）。
    pub fn delete_line(&mut self) {
        let start = self.rope.line_start(self.cursor.pos);
        let end = self.rope.line_end(self.cursor.pos);
        let (range_start, count, cursor_after) = if end < self.rope.len() {
            // 行尾有 '\n'：删 [start, end] 共 end-start+1 个字符
            (start, end - start + 1, start)
        } else if start > 0 {
            // 末行没有 '\n'：连同上一行的 '\n' 一起删
            (start - 1, end - start + 1, start - 1)
        } else {
            (start, end - start, 0)
        };
        let removed = self.rope.slice(range_start, range_start + count);
        let cursor_before = self.cursor.pos;
        let new_len = self.rope.len() - count;
        self.commit_edit(Edit::new(
            range_start,
            removed,
            "",
            cursor_before,
            cursor_after.min(new_len),
        ));
    }

    pub fn indent(&mut self) {
        self.insert_text("    ");
    }

    pub fn move_cursor_to(&mut self, pos: usize) {
        let pos = pos.min(self.rope.len());
        self.cursor.pos = pos;
        self.update_line_col();
        // 不按 Shift 的移动一律折叠选区；否则选区会"粘"在旧位置，
        // 下一次输入会意外替换掉被选中的文本。
        self.selection.start = pos;
        self.selection.end = pos;
    }

    /// Shift+方向键：保留选择锚点（锚点 = 选择起点）。
    pub fn move_cursor_with_selection(&mut self, pos: usize) {
        let pos = pos.min(self.rope.len());
        let anchor = if self.selection.is_empty() {
            self.cursor.pos
        } else {
            self.selection.start
        };
        self.selection.start = anchor;
        self.selection.end = pos;
        self.cursor.pos = pos;
        self.update_line_col();
    }

    pub fn select_all(&mut self) {
        self.selection.start = 0;
        self.selection.end = self.rope.len();
        self.cursor.pos = self.rope.len();
        self.update_line_col();
    }

    pub fn get_selected_text(&self) -> String {
        if self.selection.is_empty() {
            String::new()
        } else {
            let (start, end) = self.selection.get_range();
            self.rope.slice(start, end)
        }
    }

    pub fn current_line_text(&self) -> String {
        let start = self.rope.line_start(self.cursor.pos);
        let end = self.rope.line_end(self.cursor.pos);
        self.rope.slice(start, end)
    }

    pub fn scroll_to_cursor(&mut self) {
        let line = self.cursor.line;
        if line > self.scroll_offset + 20 {
            self.scroll_offset = line - 10;
        } else if line < self.scroll_offset {
            self.scroll_offset = line.saturating_sub(5);
        }
    }

    fn update_line_col(&mut self) {
        self.cursor.line = self.rope.line_at_pos(self.cursor.pos);
        self.cursor.col = self.rope.col_at_pos(self.cursor.pos);
    }

    /// 应用一次已构造好的 Edit，并压进撤销栈。
    /// 所有编辑入口都走这里，保证"构造 Edit → 应用 → 记录"顺序一致。
    fn commit_edit(&mut self, edit: Edit) {
        self.cursor.pos = edit.apply(&mut self.rope).min(self.rope.len());
        self.history.push(edit);
        self.selection.clear();
        self.update_line_col();
    }

    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.history.undo() else {
            return false;
        };
        self.cursor.pos = edit.revert(&mut self.rope).min(self.rope.len());
        self.update_line_col();
        self.selection.clear();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.history.redo() else {
            return false;
        };
        self.cursor.pos = edit.apply(&mut self.rope).min(self.rope.len());
        self.update_line_col();
        self.selection.clear();
        true
    }

    pub fn find(&mut self, query: &str) -> Vec<SearchResult> {
        self.find_with(query, crate::search::SearchOptions::default())
    }

    pub fn find_with(
        &mut self,
        query: &str,
        options: crate::search::SearchOptions,
    ) -> Vec<SearchResult> {
        self.find_query = query.to_string();
        self.find_results = self.search.search_with(self.rope.as_str(), query, options);
        self.current_find_index = 0;
        self.find_results.clone()
    }

    pub fn find_next(&mut self) -> Option<SearchResult> {
        if self.find_results.is_empty() {
            return None;
        }
        self.current_find_index = (self.current_find_index + 1) % self.find_results.len();
        Some(self.find_results[self.current_find_index].clone())
    }

    pub fn find_prev(&mut self) -> Option<SearchResult> {
        if self.find_results.is_empty() {
            return None;
        }
        self.current_find_index = if self.current_find_index == 0 {
            self.find_results.len() - 1
        } else {
            self.current_find_index - 1
        };
        Some(self.find_results[self.current_find_index].clone())
    }

    /// 替换当前选中的那一处命中（只替换 `current_find_index` 指向的一处）。
    /// 返回被替换文本的起始位置，便于调用方继续向后查找。
    pub fn replace_current(&mut self, replacement: &str) -> Option<usize> {
        let result = self.find_results.get(self.current_find_index).cloned()?;
        let start = result.start.min(self.rope.len());
        let end = result.end.min(self.rope.len());
        if end < start {
            return None;
        }
        let removed = self.rope.slice(start, end);
        let cursor_before = self.cursor.pos;
        let cursor_after = start + replacement.chars().count();
        self.commit_edit(Edit::new(
            start,
            removed,
            replacement,
            cursor_before,
            cursor_after,
        ));
        Some(start)
    }

    /// 切换当前行注释：有缩进时保留缩进，已注释则去掉标记。
    pub fn toggle_line_comment(&mut self, marker: &str) -> bool {
        if marker.is_empty() {
            return false;
        }
        let line = self.cursor.line;
        let start = self.rope.line_start_of(line);
        let end = self.rope.line_end_of(line);
        let text = self.rope.slice(start, end);
        let indent: String = text
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect();
        let rest: String = text.chars().skip(indent.chars().count()).collect();
        let new_line = if rest.starts_with(marker) {
            format!(
                "{indent}{}",
                rest.chars().skip(marker.chars().count()).collect::<String>()
            )
        } else {
            format!("{indent}{marker}{rest}")
        };
        let cursor_before = self.cursor.pos;
        let cursor_after = start + indent.chars().count();
        self.commit_edit(Edit::new(
            start,
            text,
            new_line,
            cursor_before,
            cursor_after,
        ));
        true
    }

    pub fn replace(&mut self, query: &str, replacement: &str) -> usize {
        let before = self.rope.to_string();
        let count = self.rope.replace_all(query, replacement);
        if count > 0 {
            let after = self.rope.to_string();
            let cursor_before = self.cursor.pos;
            let cursor_after = self.cursor.pos.min(self.rope.len());
            if let Some(edit) = Edit::from_texts(&before, &after, cursor_before, cursor_after) {
                self.history.push(edit);
            }
        }
        self.cursor.pos = self.cursor.pos.min(self.rope.len());
        self.update_line_col();
        self.selection.clear();
        count
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}
