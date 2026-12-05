// 项目搜索相关方法（由 gui.rs include!，共享同一模块作用域）。

impl GuiApp {
    pub fn start_project_search(&mut self) {
        if self.sidebar.root.is_none() {
            self.show_status("先打开文件夹（Ctrl+Shift+O）");
            return;
        }
        self.sidebar.search_mode = true;
        self.sidebar.visible = true;
        self.sidebar.search_query.clear();
        self.sidebar.search_hits.clear();
        self.sidebar.search_selected = 0;
        self.show_status("项目搜索：输入后 Enter 打开命中");
        self.window.request_redraw();
    }

    fn update_project_search(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            return;
        };
        let options = explorer::SearchOptions {
            case_sensitive: self.search_case_sensitive,
            whole_word: self.search_whole_word,
            regex: self.search_regex,
        };
        self.sidebar.search_hits = self.search_index.search_with(
            &root,
            &self.sidebar.search_query,
            self.search_max_hits,
            options,
        );
        if let Some(error) = self.search_index.last_error().map(str::to_string) {
            self.show_status(&error);
        }
        self.sidebar.search_selected = 0;
    }

    fn open_search_hit(&mut self, index: usize) {
        let Some(hit) = self.sidebar.search_hits.get(index).cloned() else {
            return;
        };
        if self.open_path(hit.path).is_err() {
            self.show_status("打开文件失败");
            return;
        }
        let line = hit.line.saturating_sub(1);
        let line_start = self.editor.rope.line_start_of(line);
        let line_end = self.editor.rope.line_end_of(line);
        let pos = (line_start + hit.col).min(line_end);
        self.editor.move_cursor_to(pos);
        self.ensure_cursor_visible();
        self.show_status("跳到命中行");
        self.window.request_redraw();
    }

}
