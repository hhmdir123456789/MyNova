//! mynova-core 行为测试
//!
//! 这些测试锁定的是**可验证的行为**：字符索引、中文/Emoji、行操作、
//! 撤销重做、搜索替换。全部用公开 API，不依赖内部实现细节。

use mynova_core::grapheme::Line;
use mynova_core::{Edit, Editor, History, Rope};

// ── Rope：索引单位 ──────────────────────────────────────────────

#[test]
fn rope_len_counts_chars_not_bytes() {
    let rope = Rope::from_str("你好abc");
    assert_eq!(rope.len(), 5);
    assert_eq!(rope.to_string(), "你好abc");
}

#[test]
fn rope_insert_after_chinese_text() {
    let mut rope = Rope::from_str("你好abc");
    rope.insert(2, "X");
    assert_eq!(rope.to_string(), "你好Xabc");
    assert_eq!(rope.len(), 6);
}

#[test]
fn rope_remove_chars_after_chinese_text() {
    let mut rope = Rope::from_str("你好abc");
    rope.remove(1, 2); // 删掉"好a"
    assert_eq!(rope.to_string(), "你bc");
}

#[test]
fn rope_remove_at_end_is_safe() {
    let mut rope = Rope::from_str("你好");
    rope.remove(1, 100); // 越界应夹到末尾，不 panic
    assert_eq!(rope.to_string(), "你");
}

#[test]
fn rope_slice_uses_char_offsets() {
    let rope = Rope::from_str("你好abc");
    assert_eq!(rope.slice(1, 3), "好a");
    assert_eq!(rope.slice(3, 5), "bc");
    assert_eq!(rope.slice(99, 120), "");
}

#[test]
fn rope_char_at_uses_char_offsets() {
    let rope = Rope::from_str("你好abc");
    assert_eq!(rope.char_at(1), '好');
    assert_eq!(rope.char_at(2), 'a');
    assert_eq!(rope.char_at(99), '\0');
}

// ── Rope：行列计算 ─────────────────────────────────────────────

#[test]
fn rope_line_and_col_with_chinese() {
    let rope = Rope::from_str("你好\n世界\nabc");
    assert_eq!(rope.line_at_pos(3), 1);
    assert_eq!(rope.col_at_pos(3), 0);
    assert_eq!(rope.line_at_pos(7), 2);
    assert_eq!(rope.col_at_pos(7), 1);
}

#[test]
fn rope_line_start_and_end() {
    let rope = Rope::from_str("ab\ncd\nef");
    assert_eq!(rope.line_start(4), 3);
    assert_eq!(rope.line_end(4), 5); // 'c' 所在行行尾，不含 '\n'
    assert_eq!(rope.line_end_with_newline(4), 6);
}

#[test]
fn rope_line_end_on_last_line_without_newline() {
    let rope = Rope::from_str("ab\ncd");
    assert_eq!(rope.line_end(4), 5);
    assert_eq!(rope.line_end_with_newline(4), 5);
}

#[test]
fn rope_line_count_is_never_zero() {
    assert_eq!(Rope::new().line_count(), 1);
    assert_eq!(Rope::from_str("a\nb\nc").line_count(), 3);
    assert_eq!(Rope::from_str("a\n").line_count(), 1);
}

// ── Rope：查找替换 ─────────────────────────────────────────────

#[test]
fn rope_find_all_includes_overlapping_matches() {
    let rope = Rope::from_str("aaa");
    let hits = rope.find_all("aa");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].start, 0);
    assert_eq!(hits[1].start, 1);
}

#[test]
fn rope_find_all_reports_char_offsets_for_chinese() {
    let rope = Rope::from_str("你好你好");
    let hits = rope.find_all("你好");
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].start, hits[0].end), (0, 2));
    assert_eq!((hits[1].start, hits[1].end), (2, 4));
}

#[test]
fn rope_replace_all_is_non_overlapping() {
    let mut rope = Rope::from_str("aaa");
    assert_eq!(rope.replace_all("aa", "b"), 1);
    assert_eq!(rope.to_string(), "ba");
}

#[test]
fn rope_replace_all_handles_chinese() {
    let mut rope = Rope::from_str("你好你好");
    assert_eq!(rope.replace_all("你好", "hi"), 2);
    assert_eq!(rope.to_string(), "hihi");
}

#[test]
fn rope_replace_empty_query_is_noop() {
    let mut rope = Rope::from_str("abc");
    assert_eq!(rope.replace_all("", "x"), 0);
    assert_eq!(rope.to_string(), "abc");
}

// ── Editor：编辑与光标 ─────────────────────────────────────────

#[test]
fn editor_insert_chinese_then_backspace() {
    let mut editor = Editor::new();
    editor.insert_text("你好");
    assert_eq!(editor.cursor.pos, 2);
    editor.delete_backward();
    assert_eq!(editor.rope.to_string(), "你");
    assert_eq!(editor.cursor.pos, 1);
    assert_eq!(editor.cursor.col, 1);
}

#[test]
fn editor_insert_replaces_selection() {
    let mut editor = Editor::new();
    editor.set_text("你好世界");
    editor.selection.start = 0;
    editor.selection.end = 2;
    editor.cursor.pos = 2;
    editor.insert_text("Hi");
    assert_eq!(editor.rope.to_string(), "Hi世界");
    assert_eq!(editor.cursor.pos, 2);
}

#[test]
fn editor_delete_forward_chinese() {
    let mut editor = Editor::new();
    editor.set_text("你好");
    editor.delete_forward();
    assert_eq!(editor.rope.to_string(), "好");
    assert_eq!(editor.cursor.pos, 0);
}

#[test]
fn editor_cursor_line_col_with_chinese_lines() {
    let mut editor = Editor::new();
    editor.set_text("你好\n世界");
    editor.move_cursor_to(3);
    assert_eq!(editor.cursor.line, 1);
    assert_eq!(editor.cursor.col, 0);
}

#[test]
fn editor_current_line_text_excludes_newline() {
    let mut editor = Editor::new();
    editor.set_text("第一行\n第二行\n第三行");
    editor.move_cursor_to(5);
    assert_eq!(editor.current_line_text(), "第二行");
}

// ── Editor：行操作 ─────────────────────────────────────────────

#[test]
fn editor_delete_middle_line() {
    let mut editor = Editor::new();
    editor.set_text("a\nb\nc");
    editor.move_cursor_to(2); // 'b' 行首
    editor.delete_line();
    assert_eq!(editor.rope.to_string(), "a\nc");
    assert_eq!(editor.cursor.pos, 2);
    assert_eq!(editor.cursor.line, 1);
}

#[test]
fn editor_delete_first_line() {
    let mut editor = Editor::new();
    editor.set_text("a\nb\nc");
    editor.delete_line();
    assert_eq!(editor.rope.to_string(), "b\nc");
    assert_eq!(editor.cursor.pos, 0);
}

#[test]
fn editor_delete_last_line() {
    let mut editor = Editor::new();
    editor.set_text("a\nb\nc");
    editor.move_cursor_to(4); // 'c'
    editor.delete_line();
    assert_eq!(editor.rope.to_string(), "a\nb");
}

#[test]
fn editor_delete_only_line() {
    let mut editor = Editor::new();
    editor.set_text("abc");
    editor.delete_line();
    assert_eq!(editor.rope.to_string(), "");
    assert_eq!(editor.cursor.pos, 0);
}

#[test]
fn editor_indent_inserts_four_spaces() {
    let mut editor = Editor::new();
    editor.set_text("x");
    editor.indent();
    assert_eq!(editor.rope.to_string(), "    x");
    assert_eq!(editor.cursor.pos, 4);
}

// ── Editor：选择 ───────────────────────────────────────────────

#[test]
fn editor_select_all_and_selected_text() {
    let mut editor = Editor::new();
    editor.set_text("你好abc");
    editor.select_all();
    assert_eq!(editor.get_selected_text(), "你好abc");
    assert_eq!(editor.cursor.pos, 5);
}

#[test]
fn editor_selection_anchor_survives_shift_moves() {
    let mut editor = Editor::new();
    editor.set_text("abcdef");
    editor.move_cursor_to(2);
    editor.move_cursor_with_selection(5);
    assert_eq!(editor.selection.get_range(), (2, 5));
    editor.move_cursor_with_selection(1);
    assert_eq!(editor.selection.get_range(), (1, 2));
    assert_eq!(editor.cursor.pos, 1);
}

#[test]
fn editor_delete_selection_removes_range() {
    let mut editor = Editor::new();
    editor.set_text("你好abc");
    editor.move_cursor_to(2);
    editor.move_cursor_with_selection(5);
    editor.delete_selection();
    assert_eq!(editor.rope.to_string(), "你好");
    assert_eq!(editor.cursor.pos, 2);
}

#[test]
fn editor_plain_move_collapses_selection() {
    let mut editor = Editor::new();
    editor.set_text("abcdef");
    editor.move_cursor_to(2);
    editor.move_cursor_with_selection(4);
    assert_eq!(editor.selection.get_range(), (2, 4));

    // 不按 Shift 的移动必须折叠选区，否则下一次输入会替换旧选区
    editor.move_cursor_to(5);
    assert!(editor.selection.is_empty());
    editor.insert_text("Z");
    assert_eq!(editor.rope.to_string(), "abcdeZf");
}

// ── Editor：撤销 / 重做 ────────────────────────────────────────

#[test]
fn editor_undo_redo_roundtrip() {
    let mut editor = Editor::new();
    editor.set_text("A");
    editor.move_cursor_to(1);
    editor.insert_text("B");
    assert_eq!(editor.rope.to_string(), "AB");

    assert!(editor.undo());
    assert_eq!(editor.rope.to_string(), "A");

    assert!(editor.redo());
    assert_eq!(editor.rope.to_string(), "AB");
}

#[test]
fn editor_undo_multiple_steps() {
    let mut editor = Editor::new();
    editor.set_text("");
    editor.insert_text("a");
    editor.insert_text("b");
    editor.insert_text("c");
    assert_eq!(editor.rope.to_string(), "abc");

    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(editor.rope.to_string(), "a");

    assert!(editor.redo());
    assert!(editor.redo());
    assert_eq!(editor.rope.to_string(), "abc");
}

#[test]
fn editor_undo_without_history_returns_false() {
    let mut editor = Editor::new();
    assert!(!editor.undo());
    assert!(!editor.redo());
}

#[test]
fn editor_new_edit_clears_redo_stack() {
    let mut editor = Editor::new();
    editor.set_text("a");
    editor.move_cursor_to(1);
    editor.insert_text("b"); // "ab"
    editor.undo(); // 回到 "a"，光标恢复到插入前的位置 1
    editor.insert_text("z"); // 在"a"后面插入 → "az"
    assert!(!editor.redo());
    assert_eq!(editor.rope.to_string(), "az");
}

#[test]
fn editor_set_text_resets_history() {
    let mut editor = Editor::new();
    editor.insert_text("abc");
    editor.set_text("new");
    assert!(!editor.undo());
    assert_eq!(editor.rope.to_string(), "new");
}

// ── 撤销 diff：Edit 栈 ─────────────────────────────────────────

#[test]
fn undo_delete_backward_restores_chinese_char_and_cursor() {
    let mut editor = Editor::new();
    editor.insert_text("中文");
    editor.delete_backward();
    assert_eq!(editor.rope.as_str(), "中");
    assert_eq!(editor.cursor.pos, 1);

    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "中文");
    assert_eq!(editor.cursor.pos, 2);

    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "中");
    assert_eq!(editor.cursor.pos, 1);
}

#[test]
fn undo_delete_selection_restores_text_and_cursor() {
    let mut editor = Editor::new();
    editor.insert_text("abcdef");
    editor.move_cursor_to(1);
    editor.move_cursor_with_selection(4); // 选中 "bcd"
    editor.delete_selection();
    assert_eq!(editor.rope.as_str(), "aef");
    assert_eq!(editor.cursor.pos, 1);

    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "abcdef");
    assert_eq!(editor.cursor.pos, 4); // 回到删除前光标所在位置

    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "aef");
    assert_eq!(editor.cursor.pos, 1);
}

#[test]
fn undo_delete_line_restores_newline_and_last_line() {
    let mut editor = Editor::new();
    editor.set_text("l1\nl2\nl3");
    editor.move_cursor_to(3); // 第二行行首
    editor.delete_line();
    assert_eq!(editor.rope.as_str(), "l1\nl3");

    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "l1\nl2\nl3");
    assert_eq!(editor.cursor.pos, 3);

    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "l1\nl3");

    // 末行：连同上一行换行一起删，undo 恢复整个文档
    let mut editor = Editor::new();
    editor.set_text("a\nb");
    editor.move_cursor_to(3);
    editor.delete_line();
    assert_eq!(editor.rope.as_str(), "a");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "a\nb");
}

#[test]
fn undo_redo_mixed_edit_chain_keeps_order() {
    let mut editor = Editor::new();
    editor.insert_text("a");
    editor.insert_text("b");
    editor.delete_backward();
    assert_eq!(editor.rope.as_str(), "a");
    assert_eq!(editor.cursor.pos, 1);

    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "ab");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "a");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "");
    assert!(!editor.undo());

    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "a");
    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "ab");
    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "a");
    assert_eq!(editor.cursor.pos, 1);
}

#[test]
fn undo_insert_over_selection_is_single_step() {
    let mut editor = Editor::new();
    editor.insert_text("abcdef");
    editor.move_cursor_to(1);
    editor.move_cursor_with_selection(4); // 选中 "bcd"
    editor.insert_text("X");
    assert_eq!(editor.rope.as_str(), "aXef");
    assert_eq!(editor.cursor.pos, 2);

    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "abcdef");
    assert_eq!(editor.cursor.pos, 4); // 插入前光标在选区末端

    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "aXef");
    assert_eq!(editor.cursor.pos, 2);
}

#[test]
fn undo_replace_all_is_single_step() {
    let mut editor = Editor::new();
    editor.set_text("foo bar foo");
    assert_eq!(editor.replace("foo", "bar"), 2);
    assert_eq!(editor.rope.as_str(), "bar bar bar");

    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "foo bar foo");
    assert!(editor.redo());
    assert_eq!(editor.rope.as_str(), "bar bar bar");

    // 没有命中时不产生空撤销步
    assert_eq!(editor.replace("zzz", "y"), 0);
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "foo bar foo");
}

// ── Editor：查找 ───────────────────────────────────────────────

#[test]
fn editor_find_and_cycle_through_results() {
    let mut editor = Editor::new();
    editor.set_text("a a a");
    let hits = editor.find("a");
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0].start, 0);
    assert_eq!(hits[1].start, 2);
    assert_eq!(hits[2].start, 4);

    assert_eq!(editor.find_next().unwrap().start, 2);
    assert_eq!(editor.find_next().unwrap().start, 4);
    assert_eq!(editor.find_next().unwrap().start, 0); // 回绕
    assert_eq!(editor.find_prev().unwrap().start, 4);
}

#[test]
fn editor_find_handles_chinese_query() {
    let mut editor = Editor::new();
    editor.set_text("你好世界你好");
    let hits = editor.find("你好");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].line, 0);
    assert_eq!(hits[0].col, 0);
}

#[test]
fn editor_replace_reports_count() {
    let mut editor = Editor::new();
    editor.set_text("foo foo");
    assert_eq!(editor.replace("foo", "bar"), 2);
    assert_eq!(editor.rope.to_string(), "bar bar");
}

// ── 字素簇 ─────────────────────────────────────────────────────

#[test]
fn grapheme_index_counts_zwj_family_as_one_cluster() {
    let family = "👨‍👩‍👧‍👦";
    let mut line = Line::from_str(&format!("a{}b", family));

    assert_eq!(line.byte_to_grapheme_index(0), 0);
    assert_eq!(line.byte_to_grapheme_index(1), 1);
    // 家庭表情内部任意字节都落在同一个字素簇里
    assert_eq!(line.byte_to_grapheme_index(5), 1);
    // 'b' 的起始字节
    let b_byte = 1 + family.len();
    assert_eq!(line.byte_to_grapheme_index(b_byte), 2);
}

#[test]
fn grapheme_index_handles_combining_marks() {
    // e + U+0301 组合成一个字素簇
    let mut line = Line::from_str("e\u{0301}x");
    assert_eq!(line.byte_to_grapheme_index(0), 0);
    assert_eq!(line.byte_to_grapheme_index(3), 1); // 'x'
}

// ── History 上限 ───────────────────────────────────────────────

#[test]
fn history_respects_capacity() {
    let mut history = History::with_capacity(2);
    history.push(Edit::new(0, "", "a", 0, 1));
    history.push(Edit::new(1, "", "b", 1, 2));
    history.push(Edit::new(2, "", "c", 2, 3));
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.bytes(), 2);
    assert!(history.can_undo());
}

// ── 中文输入法上屏后的光标 ──────────────────────────────────────

#[test]
fn editor_ime_commit_advances_char_cursor() {
    // 模拟 IME 上屏："中文" 走 insert_text 后光标应前进 2 个字符
    let mut editor = Editor::new();
    editor.insert_text("中文");
    editor.insert_text("输入");
    assert_eq!(editor.cursor.pos, 4);
    assert_eq!(editor.cursor.col, 4);
    assert_eq!(editor.rope.to_string(), "中文输入");
}

#[test]
fn replace_current_replaces_only_active_match() {
    let mut editor = Editor::new();
    editor.insert_text("foo bar foo");
    editor.find("foo");
    assert!(editor.replace_current("X").is_some());
    assert_eq!(editor.rope.as_str(), "X bar foo");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "foo bar foo");
}

#[test]
fn regex_search_finds_pattern() {
    use mynova_core::search::SearchOptions;
    let mut editor = Editor::new();
    editor.insert_text("a1 bb22");
    let options = SearchOptions {
        case_sensitive: true,
        whole_word: false,
        regex: true,
    };
    assert_eq!(editor.find_with(r"\d+", options).len(), 2);
    assert_eq!(editor.find_with("[", options).len(), 0);
}

#[test]
fn search_options_case_and_whole_word() {
    let mut editor = Editor::new();
    editor.insert_text("Foo foo food");
    use mynova_core::search::SearchOptions;
    let insensitive = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        regex: false,
    };
    assert_eq!(editor.find_with("foo", insensitive).len(), 3);
    let whole = SearchOptions {
        case_sensitive: false,
        whole_word: true,
        regex: false,
    };
    assert_eq!(editor.find_with("foo", whole).len(), 2);
    let sensitive = SearchOptions {
        case_sensitive: true,
        whole_word: false,
        regex: false,
    };
    assert_eq!(editor.find_with("foo", sensitive).len(), 2);
}

#[test]
fn comment_toggle_keeps_indent_and_is_undoable() {
    let mut editor = Editor::new();
    editor.insert_text("    value = 1");
    assert!(editor.toggle_line_comment("# "));
    assert_eq!(editor.rope.as_str(), "    # value = 1");
    assert!(editor.toggle_line_comment("# "));
    assert_eq!(editor.rope.as_str(), "    value = 1");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "    # value = 1");
}

#[test]
fn undo_memory_budget_evicts_oldest() {
    let mut history = History::new().with_max_bytes(10);
    history.push(Edit::new(0, "", "aaaaaaaaaa", 0, 10));
    history.push(Edit::new(0, "", "bbbbbbbbbb", 0, 10));
    history.push(Edit::new(0, "", "cccccccccc", 0, 10));
    // 10 字节预算只能留最近一次 Edit
    assert_eq!(history.len(), 1);
    assert_eq!(history.bytes(), 10);
}
#[test]
fn multi_cursor_insert_is_one_undo_step() {
    let mut editor = Editor::new();
    editor.set_text("ab\ncd");
    editor.move_cursor_to(0);
    assert!(editor.add_cursor_below());
    assert_eq!(editor.extra_cursors().len(), 1);
    editor.insert_text_multi("X");
    assert_eq!(editor.rope.as_str(), "Xab\nXcd");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "ab\ncd");
}

#[test]
fn column_block_select_replaces_every_line_in_one_undo_step() {
    let mut editor = Editor::new();
    editor.set_text("abc\ndef\nghi");
    editor.column_block_select(0, 1, 2, 2);
    assert_eq!(editor.extra_cursors().len(), 2);
    assert_eq!(editor.extra_selections().len(), 2);
    // 锚点行是主光标行：选区 1..2。
    assert_eq!(editor.selection.get_range(), (1, 2));
    editor.insert_text_multi("Z");
    assert_eq!(editor.rope.as_str(), "aZc\ndZf\ngZi");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "abc\ndef\nghi");
}

#[test]
fn column_block_select_clamps_columns_and_handles_reverse_drag() {
    let mut editor = Editor::new();
    editor.set_text("abcd\nxy\nz");
    // 从第 3 行（只有 1 个字符）往左上拖到第 1 行第 9 列：全部夹到行尾。
    editor.column_block_select(2, 9, 0, 9);
    assert_eq!(editor.extra_cursors().len(), 2);
    // 锚点行 "z" 只有 1 个字符：列 9 夹到行尾，选区退化为空（9..9）。
    assert_eq!(editor.selection.get_range(), (9, 9));
    assert!(editor.extra_selections().is_empty());
    // 反向拖拽（锚点在下、目标在上）也覆盖 0..=2 行。
    assert_eq!(editor.extra_cursors()[0].line, 0);
    assert_eq!(editor.extra_cursors()[1].line, 1);
}

#[test]
fn multi_cursor_backspace_is_one_undo_step() {
    let mut editor = Editor::new();
    editor.set_text("ab\ncd");
    editor.move_cursor_to(1);
    assert!(editor.add_cursor_below());
    editor.delete_backward_multi();
    assert_eq!(editor.rope.as_str(), "b\nd");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "ab\ncd");
}
#[test]
fn replace_all_undoable_is_single_step() {
    let mut editor = Editor::new();
    editor.set_text("def  f( a,b ):\n    return a+b\n");
    editor.replace_all_undoable("def f(a, b):\n    return a + b\n");
    assert_eq!(editor.rope.as_str(), "def f(a, b):\n    return a + b\n");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "def  f( a,b ):\n    return a+b\n");
}
#[test]
fn diff_segments_apply_per_hunk() {
    use mynova_core::{apply_segments, diff_segments};
    let old = "a\nb\nc\n";
    let new = "a\nB\nc\nD\n";
    let segments = diff_segments(old, new);
    assert_eq!(apply_segments(&segments, &[false, false]), old);
    assert_eq!(apply_segments(&segments, &[true, true]), new);
    let mixed = apply_segments(&segments, &[true, false]);
    assert_eq!(mixed, "a\nB\nc\n");
}

#[test]
fn diff_segments_chinese() {
    use mynova_core::{apply_segments, diff_segments};
    let old = "第一行\n第二行\n";
    let new = "第一行\n改过\n第二行\n";
    let segments = diff_segments(old, new);
    assert_eq!(apply_segments(&segments, &[true]), new);
    assert_eq!(apply_segments(&segments, &[false]), old);
}
#[test]
fn multi_cursor_selection_extends_with_anchor() {
    let mut editor = Editor::new();
    editor.set_text("abc\ndef");
    editor.move_cursor_to(0);
    assert!(editor.add_cursor_below());
    assert!(editor.extra_selections().is_empty());
    editor.extend_extra_horizontal(2);
    assert_eq!(editor.extra_selections(), vec![(4, 6)]);
    editor.extend_extra_vertical(0);
    assert_eq!(editor.extra_selections(), vec![(4, 6)]);
}

#[test]
fn multi_cursor_selection_cleared_on_edit() {
    let mut editor = Editor::new();
    editor.set_text("abc\ndef");
    editor.move_cursor_to(0);
    assert!(editor.add_cursor_below());
    editor.extend_extra_horizontal(2);
    editor.insert_text_multi("X");
    assert!(editor.extra_selections().is_empty());
    assert_eq!(editor.rope.as_str(), "Xabc\nXf");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "abc\ndef");
}
#[test]
fn multi_cursor_newline_is_one_undo_step() {
    let mut editor = Editor::new();
    editor.set_text("ab\ncd");
    editor.move_cursor_to(2);
    assert!(editor.add_cursor_below());
    editor.insert_text_multi("\n  ");
    assert_eq!(editor.rope.as_str(), "ab\n  \ncd\n  ");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "ab\ncd");
}
#[test]
fn multi_cursor_tab_indents_all_cursors() {
    let mut editor = Editor::new();
    editor.set_text("ab\ncd");
    editor.move_cursor_to(0);
    assert!(editor.add_cursor_below());
    editor.indent_multi();
    assert_eq!(editor.rope.as_str(), "    ab\n    cd");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "ab\ncd");
}
#[test]
fn multi_cursor_shift_tab_unindents_all_cursors() {
    let mut editor = Editor::new();
    editor.set_text("    ab\n    cd");
    editor.move_cursor_to(4);
    assert!(editor.add_cursor_below());
    editor.unindent_multi();
    assert_eq!(editor.rope.as_str(), "ab\ncd");
    assert!(editor.undo());
    assert_eq!(editor.rope.as_str(), "    ab\n    cd");
}
#[test]
fn history_reports_undo_redo_availability() {
    let mut editor = Editor::new();
    assert!(!editor.history.can_undo());
    assert!(!editor.history.can_redo());
    editor.insert_text("a");
    assert!(editor.history.can_undo());
    assert!(editor.undo());
    assert!(editor.history.can_redo());
    assert!(!editor.history.can_undo());
    assert!(editor.redo());
    assert!(editor.history.can_undo());
    assert!(!editor.history.can_redo());
}
#[test]
fn alt_click_adds_extra_cursor_at_position() {
    let mut editor = Editor::new();
    editor.set_text("abcdef");
    assert!(editor.add_extra_cursor_at(4));
    assert_eq!(editor.extra_cursors().len(), 1);
    assert_eq!(editor.extra_cursors()[0].pos, 4);
    assert!(!editor.add_extra_cursor_at(4));
    assert!(!editor.add_extra_cursor_at(editor.cursor.pos));
    editor.clear_extra_cursors();
    assert!(editor.extra_cursors().is_empty());
}
#[test]
fn broadcast_column_selection_marks_each_extra_line() {
    let mut editor = Editor::new();
    editor.set_text("abc\nabcdef\nxy");
    editor.move_cursor_to(1);
    let line1 = editor.rope.line_start_of(1);
    let line2 = editor.rope.line_start_of(2);
    assert!(editor.add_extra_cursor_at(line1 + 1));
    assert!(editor.add_extra_cursor_at(line2 + 1));
    editor.broadcast_column_selection(1, 2);
    let extras = editor.extra_cursors();
    assert_eq!(extras.len(), 2);
    assert_eq!(extras[0].pos, line1 + 2);
    assert_eq!(extras[1].pos, line2 + 2);
}
#[test]
fn select_all_occurrences_adds_cursors_and_selection() {
    let mut editor = Editor::new();
    editor.set_text("foo bar foo\nbaz foo");
    let n = editor.select_all_occurrences("foo");
    assert_eq!(n, 3);
    assert_eq!(editor.extra_cursors().len(), 2);
    assert_eq!(editor.get_selected_text(), "foo");
    let selections = editor.extra_selections();
    assert_eq!(selections.len(), 2);
    for (start, end) in selections {
        assert_eq!(editor.rope.slice(start, end), "foo");
    }
}