//! AI 提案的逐块 diff：行级 LCS，连续变更行归为一个 hunk，可逐块接受/拒绝。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Delete,
    Add,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
    pub hunk: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffHunk {
    pub accepted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineDiff {
    pub lines: Vec<DiffLine>,
    pub hunks: Vec<DiffHunk>,
}

impl LineDiff {
    pub fn changed(&self) -> bool {
        !self.hunks.is_empty()
    }

    /// 按当前 hunk 接受状态重建文件内容。
    pub fn apply(&self) -> String {
        let mut out: Vec<&str> = Vec::new();
        for line in &self.lines {
            match line.kind {
                DiffKind::Same => out.push(&line.text),
                DiffKind::Delete => {
                    let accepted = line
                        .hunk
                        .and_then(|index| self.hunks.get(index))
                        .map(|hunk| hunk.accepted)
                        .unwrap_or(false);
                    if !accepted {
                        out.push(&line.text);
                    }
                }
                DiffKind::Add => {
                    let accepted = line
                        .hunk
                        .and_then(|index| self.hunks.get(index))
                        .map(|hunk| hunk.accepted)
                        .unwrap_or(false);
                    if accepted {
                        out.push(&line.text);
                    }
                }
            }
        }
        out.join("\n")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideRow {
    pub left: String,
    pub right: String,
    pub left_kind: Option<DiffKind>,
    pub right_kind: Option<DiffKind>,
}

/// 把逐行 diff 排成左右两列：同一变更块内 Delete/Add 按顺序配对，
/// 纯插入/删除只占一侧；返回当前 hunk 的滚动位置（带一行上下文）。
pub fn side_rows(lines: &[DiffLine], selected: usize) -> (Vec<SideRow>, usize) {
    fn flush(
        dels: &mut Vec<&DiffLine>,
        adds: &mut Vec<&DiffLine>,
        rows: &mut Vec<SideRow>,
    ) {
        let count = dels.len().max(adds.len());
        for index in 0..count {
            let left = dels.get(index);
            let right = adds.get(index);
            rows.push(SideRow {
                left: left.map(|line| line.text.clone()).unwrap_or_default(),
                right: right.map(|line| line.text.clone()).unwrap_or_default(),
                left_kind: left.map(|line| line.kind),
                right_kind: right.map(|line| line.kind),
            });
        }
        dels.clear();
        adds.clear();
    }

    let mut rows = Vec::new();
    let mut dels: Vec<&DiffLine> = Vec::new();
    let mut adds: Vec<&DiffLine> = Vec::new();
    let mut scroll = 0usize;
    let mut selected_seen = false;
    for line in lines {
        if !selected_seen && line.hunk == Some(selected) {
            scroll = rows.len().saturating_sub(1);
            selected_seen = true;
        }
        match line.kind {
            DiffKind::Same => {
                flush(&mut dels, &mut adds, &mut rows);
                rows.push(SideRow {
                    left: line.text.clone(),
                    right: line.text.clone(),
                    left_kind: Some(DiffKind::Same),
                    right_kind: Some(DiffKind::Same),
                });
            }
            DiffKind::Delete => dels.push(line),
            DiffKind::Add => adds.push(line),
        }
    }
    flush(&mut dels, &mut adds, &mut rows);
    (rows, scroll)
}

fn split_lines(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

/// 行级 diff；文件过大时退化为“公共前后缀 + 单个变更块”，避免 O(n*m) 爆内存。
pub fn diff(old: &str, new: &str) -> LineDiff {
    if old == new {
        return LineDiff::default();
    }
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    if old_lines.len().saturating_mul(new_lines.len()) > 4_000_000 {
        return diff_fallback(&old_lines, &new_lines);
    }
    let mut table = vec![vec![0u16; new_lines.len() + 1]; old_lines.len() + 1];
    for i in (0..old_lines.len()).rev() {
        for j in (0..new_lines.len()).rev() {
            table[i][j] = if old_lines[i] == new_lines[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut lines: Vec<DiffLine> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < old_lines.len() || j < new_lines.len() {
        if i < old_lines.len() && j < new_lines.len() && old_lines[i] == new_lines[j] {
            lines.push(DiffLine {
                kind: DiffKind::Same,
                text: old_lines[i].to_string(),
                hunk: None,
            });
            i += 1;
            j += 1;
        } else if j >= new_lines.len()
            || (i < old_lines.len() && table[i + 1][j] >= table[i][j + 1])
        {
            lines.push(DiffLine {
                kind: DiffKind::Delete,
                text: old_lines[i].to_string(),
                hunk: None,
            });
            i += 1;
        } else {
            lines.push(DiffLine {
                kind: DiffKind::Add,
                text: new_lines[j].to_string(),
                hunk: None,
            });
            j += 1;
        }
    }
    assign_hunks(lines)
}

fn diff_fallback(old_lines: &[&str], new_lines: &[&str]) -> LineDiff {
    let mut prefix = 0;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old_lines.len().saturating_sub(prefix)
        && suffix < new_lines.len().saturating_sub(prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let mut lines = Vec::new();
    for line in &old_lines[..prefix] {
        lines.push(DiffLine {
            kind: DiffKind::Same,
            text: (*line).to_string(),
            hunk: None,
        });
    }
    for line in &old_lines[prefix..old_lines.len() - suffix] {
        lines.push(DiffLine {
            kind: DiffKind::Delete,
            text: (*line).to_string(),
            hunk: None,
        });
    }
    for line in &new_lines[prefix..new_lines.len() - suffix] {
        lines.push(DiffLine {
            kind: DiffKind::Add,
            text: (*line).to_string(),
            hunk: None,
        });
    }
    for line in &old_lines[old_lines.len() - suffix..] {
        lines.push(DiffLine {
            kind: DiffKind::Same,
            text: (*line).to_string(),
            hunk: None,
        });
    }
    assign_hunks(lines)
}

fn assign_hunks(mut lines: Vec<DiffLine>) -> LineDiff {
    let mut hunks: Vec<DiffHunk> = Vec::new();
    let mut current: Option<usize> = None;
    for line in lines.iter_mut() {
        if line.kind == DiffKind::Same {
            current = None;
            continue;
        }
        let index = match current {
            Some(index) => index,
            None => {
                hunks.push(DiffHunk { accepted: true });
                let index = hunks.len() - 1;
                current = Some(index);
                index
            }
        };
        line.hunk = Some(index);
    }
    LineDiff { lines, hunks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_is_one_hunk_and_applies() {
        let old = "a\nb\nc\n";
        let new = "a\nB\nc\n";
        let diff = diff(old, new);
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(diff.apply(), new);
    }

    #[test]
    fn rejecting_one_hunk_keeps_old_lines() {
        let old = "a\nb\nc\nd\n";
        let new = "a\nB\nc\nD\n";
        let mut diff = diff(old, new);
        assert_eq!(diff.hunks.len(), 2);
        diff.hunks[0].accepted = false;
        assert_eq!(diff.apply(), "a\nb\nc\nD\n");
    }

    #[test]
    fn identical_is_empty() {
        assert!(!diff("same\n", "same\n").changed());
    }
}
