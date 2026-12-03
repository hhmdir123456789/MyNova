//! 编辑器视图 —— `mynova_core::Editor` 的薄封装
//!
//! 这一层只负责"文件 + 编辑器状态"的组合，不重复实现编辑逻辑。
//! 真正的字符索引、撤销重做、查找替换都在 `mynova-core` 里，
//! 由 `crates/mynova-core/tests/core_tests.rs` 覆盖。

use std::path::PathBuf;

use mynova_core::{Editor, SearchResult};

pub struct EditorView {
    pub editor: Editor,
}

impl EditorView {
    pub fn new() -> Self {
        Self {
            editor: Editor::new(),
        }
    }

    pub fn from_text(text: &str) -> Self {
        let mut view = Self::new();
        view.editor.set_text(text);
        view
    }

    pub fn from_file(path: PathBuf, content: &str) -> Self {
        let mut view = Self::from_text(content);
        view.editor.file_name = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名".to_string());
        view.editor.file_path = Some(path);
        view
    }

    pub fn text(&self) -> String {
        self.editor.rope.to_string()
    }

    pub fn file_name(&self) -> &str {
        &self.editor.file_name
    }

    pub fn line_count(&self) -> usize {
        self.editor.rope.line_count()
    }

    pub fn cursor_pos(&self) -> usize {
        self.editor.cursor.pos
    }

    pub fn insert_text(&mut self, text: &str) {
        self.editor.insert_text(text);
    }

    pub fn delete_backward(&mut self) {
        self.editor.delete_backward();
    }

    pub fn delete_forward(&mut self) {
        self.editor.delete_forward();
    }

    pub fn delete_line(&mut self) {
        self.editor.delete_line();
    }

    pub fn undo(&mut self) -> bool {
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.editor.redo()
    }

    pub fn select_all(&mut self) {
        self.editor.select_all();
    }

    pub fn selected_text(&self) -> String {
        self.editor.get_selected_text()
    }

    pub fn find(&mut self, query: &str) -> Vec<SearchResult> {
        self.editor.find(query)
    }

    pub fn find_next(&mut self) -> Option<SearchResult> {
        self.editor.find_next()
    }

    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        self.editor.replace(query, replacement)
    }
}

impl Default for EditorView {
    fn default() -> Self {
        Self::new()
    }
}
