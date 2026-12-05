//! 断点存储：按文件（绝对路径）保存行号集合与可选条件表达式。

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
pub struct Breakpoints {
    by_file: HashMap<PathBuf, BTreeSet<usize>>,
    conditions: HashMap<(PathBuf, usize), String>,
}

impl Breakpoints {
    pub fn new() -> Self {
        Self::default()
    }

    /// 切换某文件某行（1-based）的断点，返回切换后是否处于断点状态。
    pub fn toggle(&mut self, path: &Path, line: usize) -> bool {
        if line == 0 {
            return false;
        }
        let entry = self.by_file.entry(path.to_path_buf()).or_default();
        if entry.remove(&line) {
            self.conditions.remove(&(path.to_path_buf(), line));
            if entry.is_empty() {
                self.by_file.remove(path);
            }
            false
        } else {
            entry.insert(line);
            true
        }
    }

    /// 该文件所有断点行（1-based，升序）。
    pub fn lines_for(&self, path: &Path) -> Vec<usize> {
        self.by_file
            .get(path)
            .map(|lines| lines.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn is_set(&self, path: &Path, line: usize) -> bool {
        self.by_file
            .get(path)
            .map(|lines| lines.contains(&line))
            .unwrap_or(false)
    }

    /// 给断点设置条件（空字符串表示去掉条件）。
    pub fn set_condition(&mut self, path: &Path, line: usize, condition: &str) {
        let key = (path.to_path_buf(), line);
        if condition.trim().is_empty() {
            self.conditions.remove(&key);
        } else {
            self.conditions.insert(key, condition.trim().to_string());
        }
    }

    pub fn condition_for(&self, path: &Path, line: usize) -> Option<String> {
        self.conditions
            .get(&(path.to_path_buf(), line))
            .cloned()
    }

    pub fn clear_file(&mut self, path: &Path) {
        self.by_file.remove(path);
        self.conditions.retain(|(file, _), _| file != path);
    }

    pub fn total(&self) -> usize {
        self.by_file.values().map(|lines| lines.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_adds_then_removes_and_keeps_sorted() {
        let mut store = Breakpoints::new();
        let path = Path::new("C:/tmp/demo.py");
        assert!(store.toggle(path, 5));
        assert!(store.toggle(path, 2));
        assert!(store.toggle(path, 9));
        assert_eq!(store.lines_for(path), vec![2, 5, 9]);
        assert!(store.is_set(path, 5));
        assert!(!store.toggle(path, 5));
        assert!(!store.is_set(path, 5));
        assert_eq!(store.total(), 2);
    }

    #[test]
    fn conditions_attach_to_breakpoints_and_clear_on_remove() {
        let mut store = Breakpoints::new();
        let path = Path::new("a.py");
        store.toggle(path, 3);
        store.set_condition(path, 3, "x > 2");
        assert_eq!(store.condition_for(path, 3).as_deref(), Some("x > 2"));
        store.set_condition(path, 3, "  ");
        assert_eq!(store.condition_for(path, 3), None);
        store.set_condition(path, 3, "x == 1");
        store.toggle(path, 3);
        assert_eq!(store.condition_for(path, 3), None);
        assert_eq!(store.total(), 0);
    }

    #[test]
    fn files_are_independent() {
        let mut store = Breakpoints::new();
        store.toggle(Path::new("a.py"), 1);
        store.toggle(Path::new("b.py"), 1);
        assert_eq!(store.lines_for(Path::new("a.py")), vec![1]);
        store.clear_file(Path::new("a.py"));
        assert!(store.lines_for(Path::new("a.py")).is_empty());
        assert_eq!(store.lines_for(Path::new("b.py")), vec![1]);
    }
}
