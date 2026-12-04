//! 历史记录 - 基于区间 diff 的撤销/重做栈
//!
//! 栈里存的是 [`Edit`]（起点 + 旧文本 + 新文本），不再存整篇文本快照：
//! - `push` 在编辑**之后**调用，记录这次改动，并清空 redo 栈；
//! - `undo` 弹出最近一次改动、放进 redo 栈，调用方用 `Edit::revert` 回滚；
//! - `redo` 弹出 redo 栈顶、放回 undo 栈，调用方用 `Edit::apply` 重做。
//!
//! 内存预算按"旧文本 + 新文本的字节数"累计；超预算时丢最旧的 Edit。
//! 只要还有一条 Edit 就保留，保证"撤销一次"永远可用。

use crate::edit::Edit;

pub struct History {
    undo_stack: Vec<Edit>,
    redo_stack: Vec<Edit>,
    max_size: usize,
    max_bytes: usize,
    bytes: usize,
}

fn edit_bytes(edit: &Edit) -> usize {
    let parts: usize = edit
        .parts
        .iter()
        .map(|part| part.removed.len() + part.inserted.len())
        .sum();
    edit.removed.len() + edit.inserted.len() + parts
}

impl History {
    pub fn new() -> Self {
        Self::with_capacity(200)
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

    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes.max(1);
        self
    }

    /// 记录一次已经应用的编辑；任何新编辑都会清空 redo 栈。
    /// 同时按"步数 + 内存"双重上限淘汰最旧 Edit。
    pub fn push(&mut self, edit: Edit) {
        if edit.is_empty() {
            return;
        }
        for dropped in self.redo_stack.drain(..) {
            self.bytes = self.bytes.saturating_sub(edit_bytes(&dropped));
        }
        self.bytes = self.bytes.saturating_add(edit_bytes(&edit));
        self.undo_stack.push(edit);
        while self.undo_stack.len() > 1
            && (self.undo_stack.len() > self.max_size || self.bytes > self.max_bytes)
        {
            let removed = self.undo_stack.remove(0);
            self.bytes = self.bytes.saturating_sub(edit_bytes(&removed));
        }
    }

    /// 撤销：弹出最近一次 Edit 并放进 redo 栈；调用方负责 `revert`。
    pub fn undo(&mut self) -> Option<Edit> {
        let edit = self.undo_stack.pop()?;
        self.redo_stack.push(edit.clone());
        Some(edit)
    }

    /// 重做：弹出 redo 栈顶并放回 undo 栈；调用方负责 `apply`。
    pub fn redo(&mut self) -> Option<Edit> {
        let edit = self.redo_stack.pop()?;
        self.undo_stack.push(edit.clone());
        Some(edit)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo_stack.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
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
