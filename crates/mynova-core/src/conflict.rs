//! 冲突块解析与解决：把 `<<<<<<< ours / ======= / >>>>>>> theirs` 文本
//! 切成 hunk，按选择重写。UI 只负责展示与选择，算法在这里。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    Ours,
    Theirs,
    Both,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConflictHunk {
    /// 起始行（0-based，指向 `<<<<<<< ours` 行）。
    pub start: usize,
    /// 结束行（0-based，指向 `>>>>>>> theirs` 行）。
    pub end: usize,
    pub ours: Vec<String>,
    pub theirs: Vec<String>,
}

pub fn conflict_hunks(text: &str) -> Vec<ConflictHunk> {
    let lines: Vec<&str> = text.lines().collect();
    let mut hunks = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        if !lines[index].starts_with("<<<<<<<") {
            index += 1;
            continue;
        }
        let start = index;
        let mut ours = Vec::new();
        index += 1;
        while index < lines.len() && !lines[index].starts_with("=======") {
            ours.push(lines[index].to_string());
            index += 1;
        }
        // 跳过 =======
        index += 1;
        let mut theirs = Vec::new();
        while index < lines.len() && !lines[index].starts_with(">>>>>>>") {
            theirs.push(lines[index].to_string());
            index += 1;
        }
        let end = index;
        hunks.push(ConflictHunk {
            start,
            end,
            ours,
            theirs,
        });
        index += 1;
    }
    hunks
}

/// 按顺序解决冲突；缺失的选择保留原冲突标记。
pub fn resolve_conflicts(text: &str, choices: &[ConflictChoice]) -> String {
    let optional: Vec<Option<ConflictChoice>> = choices.iter().map(|choice| Some(*choice)).collect();
    resolve_conflicts_with(text, &optional)
}

/// 支持“只解决其中几个”：`None` 保留该冲突的原标记。
pub fn resolve_conflicts_with(text: &str, choices: &[Option<ConflictChoice>]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut index = 0usize;
    let mut conflict_index = 0usize;
    while index < lines.len() {
        if !lines[index].starts_with("<<<<<<<") {
            out.push(lines[index].to_string());
            index += 1;
            continue;
        }
        let start = index;
        let mut ours = Vec::new();
        index += 1;
        while index < lines.len() && !lines[index].starts_with("=======") {
            ours.push(lines[index].to_string());
            index += 1;
        }
        index += 1;
        let mut theirs = Vec::new();
        while index < lines.len() && !lines[index].starts_with(">>>>>>>") {
            theirs.push(lines[index].to_string());
            index += 1;
        }
        let end = index;
        match choices.get(conflict_index).copied().flatten() {
            Some(ConflictChoice::Ours) => out.extend(ours),
            Some(ConflictChoice::Theirs) => out.extend(theirs),
            Some(ConflictChoice::Both) => {
                out.extend(ours);
                out.extend(theirs);
            }
            None => {
                for line in &lines[start..=end.min(lines.len() - 1)] {
                    out.push((*line).to_string());
                }
            }
        }
        conflict_index += 1;
        index += 1;
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const MERGED: &str = "a\n<<<<<<< ours\nX\n=======\nY\n>>>>>>> theirs\nb\n";

    #[test]
    fn parses_single_conflict() {
        let hunks = conflict_hunks(MERGED);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].start, 1);
        assert_eq!(hunks[0].end, 5);
        assert_eq!(hunks[0].ours, vec!["X".to_string()]);
        assert_eq!(hunks[0].theirs, vec!["Y".to_string()]);
    }

    #[test]
    fn resolves_ours() {
        let text = resolve_conflicts(MERGED, &[ConflictChoice::Ours]);
        assert_eq!(text, "a\nX\nb\n");
    }

    #[test]
    fn resolves_theirs() {
        let text = resolve_conflicts(MERGED, &[ConflictChoice::Theirs]);
        assert_eq!(text, "a\nY\nb\n");
    }

    #[test]
    fn resolves_both() {
        let text = resolve_conflicts(MERGED, &[ConflictChoice::Both]);
        assert_eq!(text, "a\nX\nY\nb\n");
    }

    #[test]
    fn keeps_unresolved_marker() {
        let text = resolve_conflicts(MERGED, &[]);
        assert!(text.contains("<<<<<<< ours"));
        assert!(text.contains(">>>>>>> theirs"));
    }

    #[test]
    fn no_conflict_unchanged() {
        assert_eq!(resolve_conflicts("a\nb\n", &[]), "a\nb\n");
        assert!(conflict_hunks("a\nb\n").is_empty());
    }

    #[test]
    fn two_conflicts_choices_apply_in_order() {
        let merged = "<<<<<<< ours\nA\n=======\nB\n>>>>>>> theirs\nmid\n<<<<<<< ours\nC\n=======\nD\n>>>>>>> theirs\n";
        let hunks = conflict_hunks(merged);
        assert_eq!(hunks.len(), 2);
        let text = resolve_conflicts(merged, &[ConflictChoice::Theirs, ConflictChoice::Ours]);
        assert_eq!(text, "B\nmid\nC\n");
    }

#[test]
fn partial_choices_keep_unresolved_marker() {
    let merged = "a\n<<<<<<< ours\nX\n=======\nY\n>>>>>>> theirs\nmid\n<<<<<<< ours\nP\n=======\nQ\n>>>>>>> theirs\n";
    let text = resolve_conflicts_with(
        merged,
        &[Some(ConflictChoice::Ours), None],
    );
    assert!(text.contains("X"));
    assert!(text.contains("mid"));
    assert_eq!(text.matches("<<<<<<< ours").count(), 1);
    assert!(text.contains("P") && text.contains("Q"));
}}
