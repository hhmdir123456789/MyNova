//! 逐行 diff / 左右分屏的综合测试文件。
//! 覆盖：替换、纯插入、纯删除、多行变更配对、hunk 接受/拒绝、滚动上下文、边界输入。

use crate::agent_diff::{diff, side_rows, DiffKind};

fn kinds(diff: &crate::agent_diff::LineDiff) -> Vec<DiffKind> {
    diff.lines.iter().map(|line| line.kind).collect()
}

fn texts(lines: &[crate::agent_diff::DiffLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn replacement_pairs_by_change_block() {
    let diff = diff("a\nb\nc\nd\n", "a\nB\nc\nD\n");
    assert_eq!(
        kinds(&diff),
        vec![
            DiffKind::Same,
            DiffKind::Delete,
            DiffKind::Add,
            DiffKind::Same,
            DiffKind::Delete,
            DiffKind::Add,
            DiffKind::Same,
        ]
    );
    let (rows, scroll) = side_rows(&diff.lines, 0);
    assert_eq!(scroll, 0);
    assert_eq!(
        rows.iter()
            .map(|row| (row.left.as_str(), row.right.as_str()))
            .collect::<Vec<_>>(),
        vec![("a", "a"), ("b", "B"), ("c", "c"), ("d", "D"), ("", "")]
    );
    assert_eq!(rows[1].left_kind, Some(DiffKind::Delete));
    assert_eq!(rows[1].right_kind, Some(DiffKind::Add));
    assert_eq!(rows[2].left_kind, Some(DiffKind::Same));
    assert_eq!(rows[2].right_kind, Some(DiffKind::Same));
}

#[test]
fn pure_insert_leaves_left_empty() {
    let diff = diff("a\nb\n", "a\nx\nb\n");
    let (rows, _) = side_rows(&diff.lines, 0);
    assert_eq!(
        rows.iter()
            .map(|row| (row.left.as_str(), row.right.as_str()))
            .collect::<Vec<_>>(),
        vec![("a", "a"), ("", "x"), ("b", "b"), ("", "")]
    );
    assert_eq!(rows[1].left_kind, None);
    assert_eq!(rows[1].right_kind, Some(DiffKind::Add));
}

#[test]
fn pure_delete_leaves_right_empty() {
    let diff = diff("a\nx\nb\n", "a\nb\n");
    let (rows, _) = side_rows(&diff.lines, 0);
    assert_eq!(
        rows.iter()
            .map(|row| (row.left.as_str(), row.right.as_str()))
            .collect::<Vec<_>>(),
        vec![("a", "a"), ("x", ""), ("b", "b"), ("", "")]
    );
    assert_eq!(rows[1].left_kind, Some(DiffKind::Delete));
    assert_eq!(rows[1].right_kind, None);
}

#[test]
fn multiple_deletes_and_adds_pair_in_order() {
    let diff = diff("a\nx1\nx2\nb\n", "a\ny1\nb\n");
    let (rows, _) = side_rows(&diff.lines, 0);
    let changed: Vec<_> = rows
        .iter()
        .filter(|row| row.left_kind == Some(DiffKind::Delete) || row.right_kind == Some(DiffKind::Add))
        .map(|row| (row.left.as_str(), row.right.as_str()))
        .collect();
    assert_eq!(changed, vec![("x1", "y1"), ("x2", "")]);
}

#[test]
fn scrolling_includes_one_line_of_context() {
    let diff = diff("a\nb\nc\nd\n", "a\nB\nc\nD\n");
    assert_eq!(diff.hunks.len(), 2);
    let (rows, scroll) = side_rows(&diff.lines, 1);
    assert_eq!(rows[scroll].left, "c");
    assert_eq!(rows[scroll].right, "c");
}

#[test]
fn apply_accepts_all_hunks() {
    let mut diff = diff("a\nb\nc\nd\n", "a\nB\nc\nD\n");
    for hunk in &mut diff.hunks {
        hunk.accepted = true;
    }
    assert_eq!(diff.apply(), "a\nB\nc\nD\n");
}

#[test]
fn apply_accepts_only_selected_hunk() {
    let mut diff = diff("a\nb\nc\nd\n", "a\nB\nc\nD\n");
    diff.hunks[1].accepted = false;
    assert_eq!(diff.apply(), "a\nB\nc\nd\n");
}

#[test]
fn apply_without_accept_keeps_original() {
    let mut diff = diff("a\nb\nc\nd\n", "a\nB\nc\nD\n");
    for hunk in &mut diff.hunks {
        hunk.accepted = false;
    }
    assert_eq!(diff.apply(), "a\nb\nc\nd\n");
}

#[test]
fn identical_input_has_no_rows_or_hunks() {
    let diff = diff("same\n", "same\n");
    assert!(!diff.changed());
    assert!(diff.hunks.is_empty());
    let (rows, scroll) = side_rows(&diff.lines, 0);
    assert!(rows.is_empty());
    assert_eq!(scroll, 0);
}

#[test]
fn missing_trailing_newline_is_preserved() {
    let diff = diff("a\nb", "a\nc");
    assert_eq!(texts(&diff.lines), vec!["a", "b", "c"]);
    let (rows, _) = side_rows(&diff.lines, 0);
    assert_eq!(
        rows.iter()
            .map(|row| (row.left.as_str(), row.right.as_str()))
            .collect::<Vec<_>>(),
        vec![("a", "a"), ("b", "c")]
    );
}

#[test]
fn selected_hunk_out_of_range_scrolls_to_top() {
    let diff = diff("a\nb\n", "a\nB\n");
    let (_, scroll) = side_rows(&diff.lines, 99);
    assert_eq!(scroll, 0);
}
