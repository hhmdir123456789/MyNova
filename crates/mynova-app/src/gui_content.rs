// Content 面板相关方法（由 gui.rs include!，共享同一模块作用域）。

impl GuiApp {
    fn show_exports_panel(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let dir = root.join(".mynova").join("exports");
        let mut files = Vec::new();
        if let Ok(read_dir) = std::fs::read_dir(&dir) {
            for entry in read_dir.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    files.push(name.to_string());
                }
            }
        }
        files.sort();
        self.export_files = files;
        self.show_exports = true;
        self.panel.visible = true;
        self.show_runs = false;
        self.show_schemes = false;
        self.show_outline = false;
        self.show_conflicts = false;
        self.diff_lines = None;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.show_status(&format!("导出目录：{} 个文件（Esc 关闭）", self.export_files.len()));
        self.window.request_redraw();
    }

    /// 右侧 Content 面板的行：文件信息 / 大纲 / 项目搜索结果。
    fn content_lines(&self) -> Vec<String> {
        match self.content_mode {
            ContentMode::Info => vec![
                format!("文件：{}", self.editor.file_name),
                format!("行数：{}", self.editor.rope.line_count()),
                format!(
                    "编码：{}",
                    crate::fileio::encoding_label(self.editor.encoding)
                ),
                self.lsp_short_status(),
                "◇ 大纲 · ⌕ 项目搜索".to_string(),
            ],
            ContentMode::Outline => {
                if self.outline_items.is_empty() {
                    vec![
                        "（当前文件没有可显示的大纲）".to_string(),
                        "打开 Python 文件后自动生成".to_string(),
                    ]
                } else {
                    self.outline_items
                        .iter()
                        .take(40)
                        .map(|item| {
                            let kind = match item.kind {
                                mynova_core::OutlineKind::Function => "def",
                                mynova_core::OutlineKind::Class => "class",
                            };
                            format!("{kind} {}  :{}", item.name, item.line + 1)
                        })
                        .collect()
                }
            }
            ContentMode::Search => {
                if self.sidebar.search_hits.is_empty() {
                    vec![
                        "（没有项目搜索结果）".to_string(),
                        "Ctrl+Shift+F 打开项目搜索".to_string(),
                    ]
                } else {
                    let mut lines = Vec::new();
                    for hit in self.sidebar.search_hits.iter().take(40) {
                        let file = hit
                            .path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_default();
                        lines.push(format!("{file}:{}  {}", hit.line, hit.text.trim()));
                        if let Some(before) = &hit.before {
                            lines.push(format!("  ↑ {before}"));
                        }
                        if let Some(after) = &hit.after {
                            lines.push(format!("  ↓ {after}"));
                        }
                    }
                    lines
                }
            }
        }
    }

    /// 右侧 Content 面板的行点击：大纲跳转，搜索结果打开命中文件。
    fn activate_content_row(&mut self, index: usize) {
        match self.content_mode {
            ContentMode::Outline => {
                if index < self.outline_items.len() {
                    self.outline_selected = index;
                    self.jump_outline();
                }
            }
            ContentMode::Search => {
                if index < self.sidebar.search_hits.len() {
                    self.open_search_hit(index);
                }
            }
            ContentMode::Info => {}
        }
        self.window.request_redraw();
    }

}
