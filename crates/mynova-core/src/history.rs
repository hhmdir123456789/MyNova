//! 历史记录 - 用于撤销/重做
//!
//! 语义：`push_state` 在每次编辑**之前**记录旧状态（文本 + 光标）。
//! `undo` 需要调用方把"当前状态"传进来，这样被撤销掉的状态才能进入
//! redo 栈；`redo` 同理。旧实现里 undo 直接把弹出的状态塞进 redo 栈，
//! 导致重做只能回到"撤销前那一刻"，redo 实际是坏的。

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryState {
    pub text: String,
    pub cursor_pos: usize,
}

pub struct History {
    undo_stack: Vec<HistoryState>,
    redo_stack: Vec<HistoryState>,
    max_size: usize,
}

impl History {
    pub fn new() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_size: 200,
        }
    }

    pub fn with_capacity(max_size: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_size: max_size.max(1),
        }
    }

    /// 记录编辑前的状态；任何新编辑都会清空 redo 栈。
    pub fn push_state(&mut self, text: String, cursor_pos: usize) {
        if self.undo_stack.len() >= self.max_size {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(HistoryState { text, cursor_pos });
        self.redo_stack.clear();
    }

    /// 撤销：弹出上一个状态，并把 `current` 存进 redo 栈。
    pub fn undo(&mut self, current: HistoryState) -> Option<HistoryState> {
        let previous = self.undo_stack.pop()?;
        self.redo_stack.push(current);
        Some(previous)
    }

    /// 重做：弹出 redo 状态，并把 `current` 存回 undo 栈。
    pub fn redo(&mut self, current: HistoryState) -> Option<HistoryState> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current);
        Some(next)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}
