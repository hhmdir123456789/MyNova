//! mynova-editor 行为测试：验证视图层确实把编辑操作委托给了 core。

use std::path::PathBuf;

use mynova_editor::EditorView;

#[test]
fn view_from_text_sets_content_and_line_count() {
    let view = EditorView::from_text("第一行\n第二行");
    assert_eq!(view.text(), "第一行\n第二行");
    assert_eq!(view.line_count(), 2);
    assert_eq!(view.cursor_pos(), 0);
}

#[test]
fn view_from_file_sets_display_name() {
    let view = EditorView::from_file(PathBuf::from("demo/readme.md"), "# 标题");
    assert_eq!(view.file_name(), "readme.md");
    assert_eq!(view.text(), "# 标题");
}

#[test]
fn view_insert_and_undo_roundtrip() {
    let mut view = EditorView::from_text("A");
    view.editor.move_cursor_to(1);
    view.insert_text("B");
    assert_eq!(view.text(), "AB");
    assert!(view.undo());
    assert_eq!(view.text(), "A");
    assert!(view.redo());
    assert_eq!(view.text(), "AB");
}

#[test]
fn view_delete_backward_handles_chinese() {
    let mut view = EditorView::from_text("你好");
    view.editor.move_cursor_to(2);
    view.delete_backward();
    assert_eq!(view.text(), "你");
    assert_eq!(view.cursor_pos(), 1);
}

#[test]
fn view_delete_line_removes_one_line() {
    let mut view = EditorView::from_text("a\nb\nc");
    view.editor.move_cursor_to(2);
    view.delete_line();
    assert_eq!(view.text(), "a\nc");
}

#[test]
fn view_select_all_returns_full_text() {
    let mut view = EditorView::from_text("你好abc");
    view.select_all();
    assert_eq!(view.selected_text(), "你好abc");
}

#[test]
fn view_find_returns_char_offsets() {
    let mut view = EditorView::from_text("你好世界你好");
    let hits = view.find("你好");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].start, 0);
    assert_eq!(hits[1].start, 4);
}

#[test]
fn view_replace_all_uses_core_implementation() {
    let mut view = EditorView::from_text("foo foo foo");
    assert_eq!(view.replace_all("foo", "bar"), 3);
    assert_eq!(view.text(), "bar bar bar");
}

#[test]
fn view_find_next_cycles() {
    let mut view = EditorView::from_text("x x");
    assert_eq!(view.find("x").len(), 2);
    assert_eq!(view.find_next().unwrap().start, 2);
    assert_eq!(view.find_next().unwrap().start, 0);
}
