//! 三路行级 merge（diff3 简化版）。
//!
//! 输入 base / ours / theirs，输出合并文本与冲突数。
//! 非重叠改动各自应用；重叠区域两侧结果相同则合并，否则输出冲突标记：
//! `<<<<<<< ours` / `=======` / `>>>>>>> theirs`。
//! 仅适合中小文件（O(n*m) 的 LCS）。

use crate::diff::{diff_lines, DiffKind};

#[derive(Clone, Debug)]
struct Change {
    start: usize,
    end: usize,
    lines: Vec<String>,
}

fn changes(base: &str, side: &str) -> Vec<Change> {
    let base_lines: Vec<&str> = base.lines().collect();
    let mut out = Vec::new();
    let mut base_pos = 0usize;
    let lines = diff_lines(base, side);
    let mut index = 0usize;
    while index < lines.len() {
        if lines[index].kind == DiffKind::Equal {
            base_pos += 1;
            index += 1;
            continue;
        }
        let start = base_pos;
        let mut removed = 0usize;
        let mut inserted = Vec::new();
        while index < lines.len() && lines[index].kind != DiffKind::Equal {
            match lines[index].kind {
                DiffKind::Delete => {
                    removed += 1;
                    index += 1;
                }
                DiffKind::Insert => {
                    inserted.push(lines[index].text.clone());
                    index += 1;
                }
                DiffKind::Equal => unreachable!(),
            }
        }
        let end = (start + removed).min(base_lines.len());
        out.push(Change {
            start,
            end,
            lines: inserted,
        });
    }
    out
}

fn apply_region(base: &[String], start: usize, end: usize, changes: &[&Change]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = start;
    for change in changes {
        if change.start > pos {
            out.extend(base[pos..change.start.min(base.len())].iter().cloned());
        }
        out.extend(change.lines.iter().cloned());
        pos = change.end;
    }
    if pos < end {
        out.extend(base[pos..end.min(base.len())].iter().cloned());
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct MergeResult {
    pub lines: Vec<String>,
    pub conflicts: usize,
}

impl MergeResult {
    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        text
    }
}

pub fn merge3(base: &str, ours: &str, theirs: &str) -> MergeResult {
    if ours == theirs {
        return MergeResult {
            lines: ours.lines().map(str::to_string).collect(),
            conflicts: 0,
        };
    }
    if ours == base {
        return MergeResult {
            lines: theirs.lines().map(str::to_string).collect(),
            conflicts: 0,
        };
    }
    if theirs == base {
        return MergeResult {
            lines: ours.lines().map(str::to_string).collect(),
            conflicts: 0,
        };
    }

    let base_lines: Vec<String> = base.lines().map(str::to_string).collect();
    let ours_changes = changes(base, ours);
    let theirs_changes = changes(base, theirs);

    // 合并两组 change，按 start 排序后把相交（含同点插入）的归为一组。
    #[derive(Clone, Copy)]
    enum Side {
        Ours,
        Theirs,
    }
    let mut all: Vec<(usize, usize, Side, &Change)> = Vec::new();
    for change in &ours_changes {
        all.push((change.start, change.end, Side::Ours, change));
    }
    for change in &theirs_changes {
        all.push((change.start, change.end, Side::Theirs, change));
    }
    all.sort_by_key(|(start, end, _, _)| (*start, *end));

    let mut result = MergeResult {
        lines: Vec::new(),
        conflicts: 0,
    };
    let mut cursor = 0usize;
    let mut group_start = 0usize;
    let mut index = 0usize;
    while index < all.len() {
        let (start, mut end, side, change) = all[index];
        let mut group: Vec<(Side, &Change)> = vec![(side, change)];
        index += 1;
        while index < all.len() && all[index].0 <= end {
            let (_, next_end, next_side, next_change) = all[index];
            end = end.max(next_end);
            group.push((next_side, next_change));
            index += 1;
        }
        group_start = start;
        if group_start > cursor {
            result
                .lines
                .extend(base_lines[cursor..group_start].iter().cloned());
        }
        let ours_group: Vec<&Change> = group
            .iter()
            .filter(|(side, _)| matches!(side, Side::Ours))
            .map(|(_, change)| *change)
            .collect();
        let theirs_group: Vec<&Change> = group
            .iter()
            .filter(|(side, _)| matches!(side, Side::Theirs))
            .map(|(_, change)| *change)
            .collect();
        let ours_text = apply_region(&base_lines, group_start, end, &ours_group);
        let theirs_text = apply_region(&base_lines, group_start, end, &theirs_group);
        if ours_group.is_empty() {
            result.lines.extend(theirs_text);
        } else if theirs_group.is_empty() {
            result.lines.extend(ours_text);
        } else if ours_text == theirs_text {
            result.lines.extend(ours_text);
        } else {
            result.conflicts += 1;
            result.lines.push("<<<<<<< ours".to_string());
            result.lines.extend(ours_text);
            result.lines.push("=======".to_string());
            result.lines.extend(theirs_text);
            result.lines.push(">>>>>>> theirs".to_string());
        }
        cursor = end;
    }
    if cursor < base_lines.len() {
        result.lines.extend(base_lines[cursor..].iter().cloned());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ours_changed() {
        let result = merge3("a\nb\nc\n", "a\nB\nc\n", "a\nb\nc\n");
        assert_eq!(result.conflicts, 0);
        assert_eq!(result.lines.join("\n"), "a\nB\nc");
    }

    #[test]
    fn only_theirs_changed() {
        let result = merge3("a\nb\nc\n", "a\nb\nc\n", "a\nb\nC\n");
        assert_eq!(result.conflicts, 0);
        assert_eq!(result.lines.join("\n"), "a\nb\nC");
    }

    #[test]
    fn same_change_merged_once() {
        let result = merge3("a\nb\n", "a\nB\n", "a\nB\n");
        assert_eq!(result.conflicts, 0);
        assert_eq!(result.lines.join("\n"), "a\nB");
    }

    #[test]
    fn conflicting_edits_marked() {
        let result = merge3("a\nb\nc\n", "a\nX\nc\n", "a\nY\nc\n");
        assert_eq!(result.conflicts, 1);
        assert!(result.lines.contains(&"<<<<<<< ours".to_string()));
        assert!(result.lines.contains(&"X".to_string()));
        assert!(result.lines.contains(&"Y".to_string()));
    }

    #[test]
    fn non_overlapping_both_applied() {
        let result = merge3("a\nb\nc\nd\n", "A\nb\nc\nd\n", "a\nb\nc\nD\n");
        assert_eq!(result.conflicts, 0);
        assert_eq!(result.lines.join("\n"), "A\nb\nc\nD");
    }

    #[test]
    fn chinese_merge() {
        let result = merge3("第一行\n第二行\n", "第一行\n改过\n", "第一行\n第二行\n");
        assert_eq!(result.lines.join("\n"), "第一行\n改过");
    }

    #[test]
    fn same_point_inserts_conflict() {
        let result = merge3("a\nb\n", "a\nX\nb\n", "a\nY\nb\n");
        assert_eq!(result.conflicts, 1);
    }
}
