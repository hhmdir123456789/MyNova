//! 基于区间 diff 的撤销单元（尚未接入 History）。
//!
//! `Edit` 记录一次改动的区间与旧/新文本；`apply` 重做，`revert` 撤销。
//! 位置与 `Rope` 一致，是字符下标。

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

    /// 重做：把 inserted 换成 removed 的反向（即应用新文本），返回光标。
    pub fn apply(&self, rope: &mut Rope) -> usize {
        let inserted_len = self.inserted.chars().count();
        rope.remove(self.start, inserted_len);
        rope.insert(self.start, &self.removed);
        self.cursor_before
    }

    /// 撤销：删掉 inserted，恢复 removed，返回光标。
    pub fn revert(&self, rope: &mut Rope) -> usize {
        let inserted_len = self.inserted.chars().count();
        rope.remove(self.start, inserted_len);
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
        let edit = Edit::new(1, "", "XY", 1, 3);
        assert_eq!(edit.apply(&mut r), 3);
        assert_eq!(r.as_str(), "aXYbc");
        assert_eq!(edit.revert(&mut r), 1);
        assert_eq!(r.as_str(), "abc");
    }

    #[test]
    fn delete_edit_roundtrip() {
        let mut r = rope("中文字符");
        let edit = Edit::new(1, "文字", "", 4, 1);
        assert_eq!(edit.apply(&mut r), 4);
        assert_eq!(r.as_str(), "中字符");
        assert_eq!(edit.revert(&mut r), 1);
        assert_eq!(r.as_str(), "中文字符");
    }

    #[test]
    fn equal_length_replace_roundtrip() {
        let mut r = rope("abcdef");
        let edit = Edit::new(2, "cd", "ZZ", 4, 2);
        edit.apply(&mut r);
        assert_eq!(r.as_str(), "abZZef");
        edit.revert(&mut r);
        assert_eq!(r.as_str(), "abcdef");
    }
}
