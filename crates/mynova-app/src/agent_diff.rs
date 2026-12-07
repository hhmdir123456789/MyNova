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
