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
    max_bytes: usize,
    bytes: usize,
}

impl History {
    pub fn new() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_size: 200,
            max_bytes: 64 * 1024 * 1024,
            bytes: 0,
        }
    }

    pub fn with_capacity(max_size: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_size: max_size.max(1),
            max_bytes: 64 * 1024 * 1024,
            bytes: 0,
        }
    }

    /// 记录编辑前的状态；任何新编辑都会清空 redo 栈。
    /// 同时按"步数 + 内存"双重上限淘汰最旧状态。
    pub fn push_state(&mut self, text: String, cursor_pos: usize) {
        self.bytes = self.bytes.saturating_add(text.len());
        self.undo_stack.push(HistoryState { text, cursor_pos });
        self.redo_stack.clear();
        while self.undo_stack.len() > 1
            && (self.undo_stack.len() > self.max_size || self.bytes > self.max_bytes)
        {
            let removed = self.undo_stack.remove(0);
            self.bytes = self.bytes.saturating_sub(removed.text.len());
        }
    }

    /// 撤销：弹出上一个状态，并把 `current` 存进 redo 栈。
    pub fn undo(&mut self, current: HistoryState) -> Option<HistoryState> {
        let previous = self.undo_stack.pop()?;
        self.bytes = self.bytes.saturating_sub(previous.text.len());
        self.redo_stack.push(current);
        Some(previous)
    }

    /// 重做：弹出 redo 状态，并把 `current` 存回 undo 栈。
    pub fn redo(&mut self, current: HistoryState) -> Option<HistoryState> {
        let next = self.redo_stack.pop()?;
        self.bytes = self.bytes.saturating_add(current.text.len());
        self.undo_stack.push(current);
        Some(next)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes.max(1);
        self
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
