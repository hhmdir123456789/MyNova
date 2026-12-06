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
pub mod folding;
mod edit;
mod selection;
pub mod search;
mod history;
pub mod grapheme;

pub use rope::Rope;
pub use rope::SearchResult;
pub use cursor::Cursor;
pub use conflict::{ConflictChoice, ConflictHunk, conflict_hunks, resolve_conflicts, resolve_conflicts_with};
pub use diff::{DiffKind, DiffLine, DiffSegment, apply_segments, diff_lines, diff_segments};
pub use merge3::{MergeResult, merge3};
pub use outline::{OutlineItem, OutlineKind, outline};
pub use folding::{FoldRange, python_fold_ranges};
pub use edit::{Edit, EditPart};
pub use selection::Selection;
pub use search::Search;
pub use history::History;

#[derive(Clone, Copy)]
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
    pub extra_cursors: Vec<Cursor>,
    pub extra_anchors: Vec<Option<usize>>,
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
            extra_cursors: Vec::new(),
            extra_anchors: Vec::new(),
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

    pub fn clear_extra_cursors(&mut self) {
        self.extra_cursors.clear();
        self.extra_anchors.clear();
    }

    pub fn extra_selections(&self) -> Vec<(usize, usize)> {
        self.extra_cursors
            .iter()
            .zip(&self.extra_anchors)
            .filter_map(|(cursor, anchor)| {
                anchor
                    .map(|anchor| (anchor.min(cursor.pos), anchor.max(cursor.pos)))
                    .filter(|(start, end)| start != end)
            })
            .collect()
    }

    /// 拖拽列选择：额外光标移到各自行同一列，并按 anchor_col..target_col 设选区。
    pub fn broadcast_column_selection(&mut self, anchor_col: usize, target_col: usize) {
        for index in 0..self.extra_cursors.len() {
            let line = self.extra_cursors[index].line;
            let start = self.rope.line_start_of(line);
            let len = self.rope.line_end_of(line) - start;
            let a = start + anchor_col.min(len);
            let t = start + target_col.min(len);
            self.extra_cursors[index].pos = t;
            self.extra_cursors[index].col = target_col.min(len);
            self.extra_anchors[index] = if a != t { Some(a) } else { None };
        }
    }

    pub fn extend_extra_horizontal(&mut self, delta: isize) {
        for _ in 0..delta.unsigned_abs() {
            let rope = &self.rope;
            for (cursor, anchor) in self.extra_cursors.iter_mut().zip(self.extra_anchors.iter_mut()) {
                if anchor.is_none() {
                    *anchor = Some(cursor.pos);
                }
                let line_start = rope.line_start(cursor.pos);
                let line_end = rope.line_end(cursor.pos);
                let pos = if delta < 0 {
                    cursor.pos.saturating_sub(1).max(line_start)
                } else {
                    (cursor.pos + 1).min(line_end)
                };
                cursor.pos = pos;
                cursor.line = rope.line_at_pos(pos);
                cursor.col = rope.col_at_pos(pos);
            }
        }
    }

    pub fn extend_extra_vertical(&mut self, delta: isize) {
        for _ in 0..delta.unsigned_abs() {
            let rope = &self.rope;
            let line_count = rope.line_count();
            for (cursor, anchor) in self.extra_cursors.iter_mut().zip(self.extra_anchors.iter_mut()) {
                if anchor.is_none() {
                    *anchor = Some(cursor.pos);
                }
                let target = cursor.line as isize + delta.signum();
                if target < 0 || target >= line_count as isize {
                    continue;
                }
                let line = target as usize;
                let col = cursor.col.min(rope.get_line(line).chars().count());
                let pos = rope.line_start_of(line) + col;
                cursor.pos = pos;
                cursor.line = line;
                cursor.col = col;
            }
        }
    }

    pub fn extra_cursors(&self) -> &[Cursor] {
        &self.extra_cursors
    }

    fn cursor_from_pos(&self, pos: usize) -> Cursor {
        let pos = pos.min(self.rope.len());
        Cursor {
            pos,
            line: self.rope.line_at_pos(pos),
            col: self.rope.col_at_pos(pos),
        }
    }

    fn push_extra_cursor(&mut self, pos: usize) -> bool {
        if pos == self.cursor.pos || self.extra_cursors.iter().any(|cursor| cursor.pos == pos) {
            return false;
        }
        let cursor = self.cursor_from_pos(pos);
        self.extra_cursors.push(cursor);
        self.extra_anchors.push(None);
        true
    }

    /// 在任意文档位置添加额外光标（Alt+点击）。
    pub fn add_extra_cursor_at(&mut self, pos: usize) -> bool {
        self.push_extra_cursor(pos)
    }

    pub fn add_cursor_below(&mut self) -> bool {
        let line = self.cursor.line + 1;
        if line >= self.rope.line_count() {
            return false;
        }
        let col = self
            .cursor
            .col
            .min(self.rope.get_line(line).chars().count());
        self.push_extra_cursor(self.rope.line_start_of(line) + col)
    }

    pub fn add_cursor_above(&mut self) -> bool {
        if self.cursor.line == 0 {
            return false;
        }
        let line = self.cursor.line - 1;
        let col = self
            .cursor
            .col
            .min(self.rope.get_line(line).chars().count());
        self.push_extra_cursor(self.rope.line_start_of(line) + col)
    }

    /// Alt+拖拽的矩形选区：锚点 `(anchor_line, anchor_col)` 到
    /// `(target_line, target_col)`（均为 0-based，列按字符计，越界夹到行尾）。
    ///
    /// 主光标落在锚点行，其余每行一个额外光标 + 选区；整块替换/删除走
    /// `apply_multi_ranges`，因此是**一步撤销**。
    pub fn column_block_select(
        &mut self,
        anchor_line: usize,
        anchor_col: usize,
        target_line: usize,
        target_col: usize,
    ) {
        let total = self.rope.line_count();
        if total == 0 {
            return;
        }
        let anchor_line = anchor_line.min(total - 1);
        let target_line = target_line.min(total - 1);
        let top = anchor_line.min(target_line);
        let bottom = anchor_line.max(target_line);

        let anchor_start = self.rope.line_start_of(anchor_line);
        let anchor_len = self.rope.line_end_of(anchor_line) - anchor_start;
        let a = anchor_col.min(anchor_len);
        let t = target_col.min(anchor_len);
        self.cursor = self.cursor_from_pos(anchor_start + t);
        self.selection.start = anchor_start + a;
        self.selection.end = anchor_start + t;

        self.clear_extra_cursors();
        for line in top..=bottom {
            if line == anchor_line {
                continue;
            }
            let start = self.rope.line_start_of(line);
            let len = self.rope.line_end_of(line) - start;
            let a = start + anchor_col.min(len);
            let t = start + target_col.min(len);
            self.extra_cursors.push(self.cursor_from_pos(t));
            self.extra_anchors.push(if a != t { Some(a) } else { None });
        }
        self.refresh_all_cursors();
    }

    fn refresh_all_cursors(&mut self) {
        self.update_line_col();
        for cursor in &mut self.extra_cursors {
            cursor.line = self.rope.line_at_pos(cursor.pos);
            cursor.col = self.rope.col_at_pos(cursor.pos);
        }
    }

    /// 在所有光标处插入同一段文本，记为**一步**撤销。
    fn apply_multi_ranges(&mut self, mut ranges: Vec<(usize, usize)>, inserted_text: &str) {
        if ranges.is_empty() {
            return;
        }
        ranges.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (start, end) in ranges {
            if let Some(last) = merged.last_mut() {
                if start <= last.1 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            merged.push((start, end));
        }
        let cursor_before = self.cursor.pos;
        let extra_before: Vec<usize> = self.extra_cursors.iter().map(|cursor| cursor.pos).collect();
        let insert_len = inserted_text.chars().count();
        let mut parts: Vec<EditPart> = Vec::new();
        let mut mapped: Vec<(usize, usize, usize)> = Vec::new();
        let mut shift: isize = 0;
        for (start, end) in &merged {
            let new_start = (*start as isize + shift).max(0) as usize;
            let removed_len = end - start;
            let removed = self.rope.slice(new_start, new_start + removed_len);
            parts.push(EditPart {
                start: *start,
                removed,
                inserted: inserted_text.to_string(),
            });
            self.rope.remove(new_start, removed_len);
            self.rope.insert(new_start, inserted_text);
            mapped.push((*start, *end, new_start));
            shift += insert_len as isize - removed_len as isize;
        }
        let map_pos = |pos: usize| -> usize {
            for (start, end, new_start) in &mapped {
                if pos >= *start && pos <= *end {
                    return new_start + insert_len;
                }
            }
            (pos as isize + shift).max(0) as usize
        };
        self.cursor.pos = map_pos(cursor_before).min(self.rope.len());
        for (cursor, original) in self.extra_cursors.iter_mut().zip(extra_before) {
            cursor.pos = map_pos(original).min(self.rope.len());
        }
        self.selection.clear();
        self.extra_anchors.clear();
        self.refresh_all_cursors();
        self.history
            .push(Edit::compound(parts, cursor_before, self.cursor.pos));
    }

    pub fn insert_text_multi(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.extra_cursors.is_empty() {
            self.insert_text(text);
            return;
        }
        let mut ranges = Vec::new();
        if self.selection.is_empty() {
            ranges.push((self.cursor.pos, self.cursor.pos));
        } else {
            ranges.push(self.selection.get_range());
        }
        for (cursor, anchor) in self.extra_cursors.iter().zip(&self.extra_anchors) {
            match anchor {
                Some(anchor) => ranges.push(((*anchor).min(cursor.pos), (*anchor).max(cursor.pos))),
                None => ranges.push((cursor.pos, cursor.pos)),
            }
        }
        self.apply_multi_ranges(ranges, text);
    }

    /// 在所有光标处退格或删除选区，记为**一步**撤销。
    pub fn delete_backward_multi(&mut self) {
        if self.extra_cursors.is_empty() && self.selection.is_empty() {
            self.delete_backward();
            return;
        }
        let mut ranges = Vec::new();
        if !self.selection.is_empty() {
            ranges.push(self.selection.get_range());
        } else if self.cursor.pos > 0 {
            ranges.push((self.cursor.pos - 1, self.cursor.pos));
        }
        for (cursor, anchor) in self.extra_cursors.iter().zip(&self.extra_anchors) {
            match anchor {
                Some(anchor) => ranges.push(((*anchor).min(cursor.pos), (*anchor).max(cursor.pos))),
                None if cursor.pos > 0 => ranges.push((cursor.pos - 1, cursor.pos)),
                None => {}
            }
        }
        if ranges.is_empty() {
            return;
        }
        self.apply_multi_ranges(ranges, "");
    }

    /// 用新全文替换，并记为一步撤销（格式化等批量替换用）。
    pub fn replace_all_undoable(&mut self, text: &str) {
        let before = self.rope.as_str().to_string();
        if before == text {
            return;
        }
        let before_chars = before.chars().count();
        let after_chars = text.chars().count();
        let cursor_before = self.cursor.pos.min(before_chars);
        let cursor_after = cursor_before.min(after_chars);
        if let Some(edit) = Edit::from_texts(&before, text, cursor_before, cursor_after) {
            self.commit_edit(edit);
        }
    }

    /// 所有光标所在行去掉最多 4 个前导空格（Shift+Tab），一步撤销。
    pub fn unindent_multi(&mut self) {
        let mut lines = vec![self.cursor.line];
        lines.extend(self.extra_cursors.iter().map(|cursor| cursor.line));
        lines.sort_unstable();
        lines.dedup();
        let mut ranges = Vec::new();
        for line in lines {
            let start = self.rope.line_start_of(line);
            let text = self.rope.get_line(line);
            let spaces = text.chars().take(4).take_while(|ch| *ch == ' ').count();
            if spaces > 0 {
                ranges.push((start, start + spaces));
            }
        }
        if ranges.is_empty() {
            return;
        }
        self.apply_multi_ranges(ranges, "");
    }

    /// 在所有光标处插入 4 个空格（Tab），记为一步撤销。
    pub fn indent_multi(&mut self) {
        if self.extra_cursors.is_empty() || !self.selection.is_empty() {
            self.indent();
            return;
        }
        let mut ranges = vec![(self.cursor.pos, self.cursor.pos)];
        ranges.extend(self.extra_cursors.iter().map(|cursor| (cursor.pos, cursor.pos)));
        self.apply_multi_ranges(ranges, "    ");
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

    /// Ctrl+Shift+L：把所有匹配 `query` 的位置都加上光标（首个为主选区）。
    /// 返回匹配次数；0 表示没找到。
    pub fn select_all_occurrences(&mut self, query: &str) -> usize {
        if query.is_empty() {
            return 0;
        }
        let text = self.rope.to_string();
        let hay: Vec<char> = text.chars().collect();
        let needle: Vec<char> = query.chars().collect();
        if needle.len() > hay.len() {
            return 0;
        }
        let mut starts = Vec::new();
        let mut i = 0;
        while i + needle.len() <= hay.len() {
            if hay[i..i + needle.len()] == needle[..] {
                starts.push(i);
                i += needle.len();
            } else {
                i += 1;
            }
        }
        if starts.is_empty() {
            return 0;
        }
        self.clear_extra_cursors();
        let first = starts[0];
        self.selection.start = first;
        self.selection.end = first + needle.len();
        self.cursor = self.cursor_from_pos(first + needle.len());
        self.update_line_col();
        for &start in &starts[1..] {
            self.extra_cursors
                .push(self.cursor_from_pos(start + needle.len()));
            self.extra_anchors.push(Some(start));
        }
        starts.len()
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
        self.extra_cursors.clear();
        self.extra_anchors.clear();
        self.update_line_col();
    }

    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.history.undo() else {
            return false;
        };
        self.cursor.pos = edit.revert(&mut self.rope).min(self.rope.len());
        self.extra_cursors.clear();
        self.extra_anchors.clear();
        self.update_line_col();
        self.selection.clear();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.history.redo() else {
            return false;
        };
        self.cursor.pos = edit.apply(&mut self.rope).min(self.rope.len());
        self.extra_cursors.clear();
        self.extra_anchors.clear();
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
