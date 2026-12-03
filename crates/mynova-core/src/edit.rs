//! 基于区间 diff 的撤销单元。
//!
//! 约定：`start` 是字符下标；`removed` 是改动前的旧文本，`inserted` 是新文本。
//! `apply` = 重做（删旧插新），`revert` = 撤销（删新插旧）。
//! 撤销栈只存这些区间，不再存整篇文本快照（见 `History`）。

use crate::rope::Rope;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub removed: String,
    pub inserted: String,
    pub cursor_before: usize,
    pub cursor_after: usize,
}

impl Edit {
    pub fn new(
        start: usize,
        removed: impl Into<String>,
        inserted: impl Into<String>,
        cursor_before: usize,
        cursor_after: usize,
    ) -> Self {
        Self {
            start,
            removed: removed.into(),
            inserted: inserted.into(),
            cursor_before,
            cursor_after,
        }
    }

    /// 用编辑前后的全文算出最小改动区间（公共前缀/后缀之外的部分）。
    /// 全文相同返回 `None`，调用方据此避免压入空撤销步。
    /// 只在批量操作（如全文替换）里用，热路径应直接用 `new` 构造。
    pub fn from_texts(
        before: &str,
        after: &str,
        cursor_before: usize,
        cursor_after: usize,
    ) -> Option<Self> {
        if before == after {
            return None;
        }
        let before_chars: Vec<char> = before.chars().collect();
        let after_chars: Vec<char> = after.chars().collect();
        let mut prefix = 0;
        while prefix < before_chars.len()
            && prefix < after_chars.len()
            && before_chars[prefix] == after_chars[prefix]
        {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < before_chars.len() - prefix
            && suffix < after_chars.len() - prefix
            && before_chars[before_chars.len() - 1 - suffix]
                == after_chars[after_chars.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let removed: String = before_chars[prefix..before_chars.len() - suffix]
            .iter()
            .collect();
        let inserted: String = after_chars[prefix..after_chars.len() - suffix]
            .iter()
            .collect();
        Some(Self::new(
            prefix,
            removed,
            inserted,
            cursor_before,
            cursor_after,
        ))
    }

    /// 没有实际改动（空插入且空删除）的 Edit 不进撤销栈。
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.inserted.is_empty()
    }

    /// 重做：删掉 removed，写入 inserted；返回光标。
    pub fn apply(&self, rope: &mut Rope) -> usize {
        rope.remove(self.start, self.removed.chars().count());
        rope.insert(self.start, &self.inserted);
        self.cursor_after
    }

    /// 撤销：删掉 inserted，恢复 removed；返回光标。
    pub fn revert(&self, rope: &mut Rope) -> usize {
        rope.remove(self.start, self.inserted.chars().count());
        rope.insert(self.start, &self.removed);
        self.cursor_before
    }
}

#[cfg(test)]
mod tests {
    use super::Edit;
    use crate::rope::Rope;

    fn rope(text: &str) -> Rope {
        let mut rope = Rope::new();
        rope.insert(0, text);
        rope
    }

    #[test]
    fn insert_edit_roundtrip() {
        let mut r = rope("abc");
        // 在 b 前插入 XY
        let edit = Edit::new(1, "", "XY", 1, 3);
        assert_eq!(edit.apply(&mut r), 3);
        assert_eq!(r.as_str(), "aXYbc");
        assert_eq!(edit.revert(&mut r), 1);
        assert_eq!(r.as_str(), "abc");
    }

    #[test]
    fn delete_edit_roundtrip() {
        let mut r = rope("中文字符");
        // 删除"文字"
        let edit = Edit::new(1, "文字", "", 1, 1);
        assert_eq!(edit.apply(&mut r), 1);
        assert_eq!(r.as_str(), "中符");
        assert_eq!(edit.revert(&mut r), 1);
        assert_eq!(r.as_str(), "中文字符");
    }

    #[test]
    fn equal_length_replace_roundtrip() {
        let mut r = rope("abcdef");
        let edit = Edit::new(2, "cd", "ZZ", 2, 4);
        assert_eq!(edit.apply(&mut r), 4);
        assert_eq!(r.as_str(), "abZZef");
        assert_eq!(edit.revert(&mut r), 2);
        assert_eq!(r.as_str(), "abcdef");
    }
}
