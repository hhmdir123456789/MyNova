// 终端面板相关方法（由 gui.rs include!，共享同一模块作用域）。

impl GuiApp {
    fn terminal_panel_hovered(&self, x: f32, y: f32) -> bool {
        if !(self.panel.visible && self.terminal.active && self.terminal.pty.is_some()) {
            return false;
        }
        let top = self.content_bottom();
        let bottom = self.renderer.size().height as f32 - STATUS_BAR_HEIGHT;
        y >= top && y < bottom && x >= 0.0
    }

    /// 终端面板内的 (绝对行, 列)。绝对行 = history 起点开始计数。
    fn terminal_cell_at(&mut self, x: f32, y: f32) -> Option<(usize, usize)> {
        if !self.terminal_panel_hovered(x, y) {
            return None;
        }
        let top = self.content_bottom();
        let row = ((y - top - PANEL_TITLE_HEIGHT) / PANEL_LINE_HEIGHT).floor();
        if row < 0.0 {
            return None;
        }
        let row = row as usize;
        let (rows, _, start_abs, _) = self
            .terminal
            .pty
            .as_ref()?
            .snapshot(self.terminal.scroll_back);
        if row >= rows.len() {
            return None;
        }
        let advance = self.renderer.measure_text(" ").max(1.0);
        let col = ((x - 10.0) / advance).floor().max(0.0) as usize;
        Some((start_abs + row, col))
    }

    fn terminal_view_cell(&mut self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (abs_row, col) = self.terminal_cell_at(x, y)?;
        let (_, _, start_abs, _) = self
            .terminal
            .pty
            .as_ref()?
            .snapshot(self.terminal.scroll_back);
        Some((abs_row.saturating_sub(start_abs), col))
    }

    fn copy_terminal_selection(&mut self) {
        let Some(((r0, c0), (r1, c1))) = self.terminal.selection else {
            return;
        };
        let text = self
            .terminal
            .pty
            .as_ref()
            .map(|pty| pty.absolute_text((r0, c0), (r1, c1)))
            .unwrap_or_default();
        if text.is_empty() {
            self.show_status("没有选中文本");
            return;
        }
        self.clipboard = text;
        self.show_status(&format!("已复制 {} 字符", self.clipboard.chars().count()));
    }

    /// 按当前面板尺寸把 PTY 调成对应行列。
    fn resize_terminal(&mut self) {
        let Some(pty) = &self.terminal.pty else {
            return;
        };
        let rows = ((PANEL_HEIGHT - PANEL_TITLE_HEIGHT) / PANEL_LINE_HEIGHT)
            .floor()
            .max(2.0) as usize;
        let advance = self.renderer.measure_text(" ").max(1.0);
        let split = if self.terminal_secondary.is_some() { 2.0 } else { 1.0 };
        let cols = ((self.renderer.size().width as f32 / split - 20.0) / advance)
            .floor()
            .max(20.0) as usize;
        pty.resize(rows, cols);
    }

    pub fn toggle_terminal(&mut self) {
        if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
            eprintln!(
                "TOGGLE before active={} focused={} panel={} pty={}",
                self.terminal.active,
                self.terminal.focused,
                self.panel.visible,
                self.terminal.pty.is_some()
            );
        }
        if self.terminal.active && self.terminal.focused {
            self.terminal.focused = false;
            self.show_status("终端失去焦点");
        } else {
            self.terminal.active = true;
            self.terminal.focused = true;
            self.panel.visible = true;
            self.lsp.show_diagnostics = false;
            if self.terminal.pty.is_none() {
                match crate::pty::PtyTerminal::spawn() {
                    Ok(pty) => {
                        self.show_status(&format!("PTY 终端：{}", pty.shell));
                        self.terminal.pty = Some(pty);
                        self.resize_terminal();
                    }
                    Err(err) => {
                        self.show_status(&format!("PTY 不可用：{err}"));
                    }
                }
            } else {
                self.show_status("终端：输入命令，Enter 执行，Esc 退出");
            }
        }
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    pub fn terminal_new(&mut self) {
        let old = std::mem::replace(&mut self.terminal, TerminalState::new());
        if old.pty.is_some() {
            self.terminal_sessions.push(old);
            self.terminal_active = self.terminal_sessions.len();
        } else {
            self.terminal_sessions.clear();
            self.terminal_active = 0;
        }
        self.terminal.active = true;
        self.terminal.focused = true;
        self.panel.visible = true;
        self.lsp.show_diagnostics = false;
        match crate::pty::PtyTerminal::spawn() {
            Ok(pty) => {
                self.show_status(&format!(
                    "PTY {}（终端 {}/{}）",
                    pty.shell,
                    self.terminal_active + 1,
                    self.terminal_sessions.len() + 1
                ));
                self.terminal.pty = Some(pty);
                self.resize_terminal();
            }
            Err(err) => self.show_status(&format!("PTY 不可用：{err}")),
        }
        self.window.request_redraw();
    }

    pub fn terminal_switch(&mut self, index: usize) {
        let total = self.terminal_sessions.len() + 1;
        if index >= total || index == self.terminal_active {
            return;
        }
        let old = std::mem::replace(&mut self.terminal, TerminalState::new());
        let slot = if index < self.terminal_active {
            index
        } else {
            index - 1
        };
        let next = std::mem::replace(&mut self.terminal_sessions[slot], old);
        self.terminal = next;
        self.terminal_active = index;
        self.terminal.active = true;
        self.terminal.focused = true;
        self.panel.visible = true;
        self.show_status(&format!("终端 {}/{}", index + 1, total));
        self.window.request_redraw();
    }

    pub fn toggle_terminal_split(&mut self) {
        if self.terminal_secondary.is_some() {
            self.terminal_secondary = None;
            self.show_status("已关闭终端分屏");
            self.window.request_redraw();
            return;
        }
        if self.terminal.pty.is_none() {
            if let Ok(pty) = crate::pty::PtyTerminal::spawn() {
                self.terminal.pty = Some(pty);
                self.terminal.active = true;
                self.terminal.focused = true;
                self.panel.visible = true;
            }
        }
        match crate::pty::PtyTerminal::spawn() {
            Ok(pty) => {
                let mut secondary = TerminalState::new();
                secondary.pty = Some(pty);
                secondary.active = true;
                secondary.focused = false;
                self.terminal_secondary = Some(secondary);
                self.resize_terminal();
                self.show_status("左右分屏：Ctrl+Shift+J 切换焦点，再次分屏关闭");
            }
            Err(err) => self.show_status(&format!("PTY 不可用：{err}")),
        }
        self.window.request_redraw();
    }

    pub fn toggle_terminal_focus(&mut self) {
        let Some(secondary) = self.terminal_secondary.take() else {
            self.show_status("当前没有终端分屏");
            return;
        };
        let previous = std::mem::replace(&mut self.terminal, secondary);
        self.terminal.focused = true;
        self.terminal.active = true;
        let mut previous = previous;
        previous.focused = false;
        self.terminal_secondary = Some(previous);
        self.show_status("已切换分屏焦点");
        self.window.request_redraw();
    }

    fn terminal_secondary_view(&mut self) -> Option<TerminalView> {
        let secondary = self.terminal_secondary.take()?;
        let primary = std::mem::replace(&mut self.terminal, secondary);
        let view = self.terminal_view();
        let secondary = std::mem::replace(&mut self.terminal, primary);
        self.terminal_secondary = Some(secondary);
        view
    }

    pub fn terminal_running(&self) -> bool {
        if self.terminal.active && self.terminal.pty.is_some() {
            return true;
        }
        self.terminal.running
    }

}
