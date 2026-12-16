// 模态框组装（由 gui.rs include!，共享同一模块作用域）。

impl GuiApp {
    fn modal_view(&self) -> Option<ModalView> {
            if self.git_commit_modal {
                Some(ModalView {
                    title: "Git 提交".to_string(),
                    message: format!("提交信息：{}_", self.git_commit_message),
                    buttons: vec!["提交".to_string(), "取消".to_string()],
                    selected: 0,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.settings_modal {
                Some(ModalView {
                    title: "设置".to_string(),
                    message: format!(
                        "主题：{} 格式化保存：{} 侧栏：{}  ↑↓选择 Enter切换 Esc关闭",
                        if self.is_dark() { "深色" } else { "浅色" },
                        if self.format_on_save { "开" } else { "关" },
                        if self.sidebar_right { "右" } else { "左" }
                    ),
                    buttons: vec![
                        "切换主题".to_string(),
                        "格式化保存".to_string(),
                        "侧栏位置".to_string(),
                        "关闭".to_string(),
                    ],
                    selected: self.settings_selected.min(3),
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.clear_backup_confirm {
                Some(ModalView {
                    title: "清空崩溃备份".to_string(),
                    message: "删除所有自动备份文件？此操作不可撤销。".to_string(),
                    buttons: vec!["清空".to_string(), "取消".to_string()],
                    selected: 0,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if let Some(entries) = &self.restore_prompt {
                Some(ModalView {
                    title: format!("发现 {} 个未保存备份", entries.len()),
                    message: format!(
                        "最近：{}（{}）",
                        entries[0].name,
                        entries[0]
                            .original
                            .as_ref()
                            .map(|path| path.display().to_string())
                            .unwrap_or_else(|| "无路径".to_string())
                    ),
                    buttons: vec!["恢复最近".to_string(), "忽略".to_string()],
                    selected: 0,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.shortcuts_modal {
                Some(ModalView {
                    title: "键盘快捷键".to_string(),
                    message: "F9 断点 · Ctrl+S 保存 · Ctrl+F 查找 · Ctrl+Shift+F 项目搜索 · Ctrl+Shift+P 命令面板 · Alt+点击 多光标 · Tab snippet 跳转".to_string(),
                    buttons: vec!["确定".to_string()],
                    selected: 0,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.about_modal {
                Some(ModalView {
                    title: "关于 MyNova".to_string(),
                    message: "MyNova 0.6.0 · Rust 单文件编辑器原型".to_string(),
                    buttons: vec!["确定".to_string()],
                    selected: 0,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.delete_target.is_some() {
                Some(ModalView {
                    title: "确认删除".to_string(),
                    message: self
                        .delete_target
                        .as_ref()
                        .map(|path| format!("确定删除 {} ？", path.display()))
                        .unwrap_or_default(),
                    buttons: vec!["删除".to_string(), "取消".to_string()],
                    selected: 0,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.conflict_modal {
                Some(ModalView {
                    title: "文件已被外部修改".to_string(),
                    message: "覆盖会丢弃磁盘内容，重载会丢弃本地修改。".to_string(),
                    buttons: vec!["覆盖".to_string(), "重载".to_string(), "取消".to_string()],
                    selected: self.conflict_selected,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.close_confirm {
                Some(ModalView {
                    title: "退出 MyNova".to_string(),
                    message: format!(
                        "有 {} 个文件未保存，如何处理？",
                        self.modified_tab_count()
                    ),
                    buttons: vec![
                        "保存并退出".to_string(),
                        "不保存".to_string(),
                        "取消".to_string(),
                    ],
                    selected: self.close_selected,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else if self.replace_confirm {
                Some(ModalView {
                    title: "全部替换".to_string(),
                    message: format!(
                        "确认将 {} 处 \"{}\" 替换为 \"{}\" ？",
                        self.editor.find_results.len(),
                        self.editor.find_query,
                        self.replace_query
                    ),
                    buttons: vec!["确认".to_string(), "取消".to_string()],
                    selected: self.confirm_selected,
                    bg: self.theme.gutter_bg,
                    fg: self.theme.fg,
                    selected_bg: self.theme.selection,
                })
            } else {
                None
            }
    }
}
