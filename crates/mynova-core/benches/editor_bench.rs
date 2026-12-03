use criterion::{black_box, criterion_group, criterion_main, BatchSize, Criterion};
use mynova_core::Editor;

fn make_editor(lines: usize) -> Editor {
    let mut editor = Editor::new();
    for index in 0..lines {
        editor.insert_text(&format!("line {index:05} foo bar baz\n"));
    }
    editor
}

fn bench_search(c: &mut Criterion) {
    let mut editor = make_editor(2000);
    c.bench_function("search/foo-2000-lines", |b| {
        b.iter(|| black_box(editor.find("foo")))
    });
}

fn bench_insert(c: &mut Criterion) {
    c.bench_function("edit/insert-char-200-lines", |b| {
        b.iter_batched(
            || make_editor(200),
            |mut editor| editor.insert_text("x"),
            BatchSize::SmallInput,
        )
    });
}

fn bench_undo_edit_stack(c: &mut Criterion) {
    // 旧实现每次插入克隆整篇文本进撤销栈；现在只记区间 Edit。
    c.bench_function("undo/push-edit-500-lines", |b| {
        b.iter_batched(
            || make_editor(500),
            |mut editor| editor.insert_text("y"),
            BatchSize::SmallInput,
        )
    });
}

fn bench_undo_redo(c: &mut Criterion) {
    c.bench_function("undo/undo-redo-500-lines", |b| {
        b.iter_batched(
            || {
                let mut editor = make_editor(500);
                editor.insert_text("y");
                editor
            },
            |mut editor| {
                editor.undo();
                editor.redo();
            },
            BatchSize::SmallInput,
        )
    });
}

fn bench_line_lookup(c: &mut Criterion) {
    let editor = make_editor(5000);
    c.bench_function("rope/line-start-5000-lines", |b| {
        b.iter(|| black_box(editor.rope.line_start_of(4000)))
    });
}

criterion_group!(
    benches,
    bench_search,
    bench_insert,
    bench_undo_edit_stack,
    bench_undo_redo,
    bench_line_lookup,
    bench_terminal_rows_clone
);
criterion_main!(benches);

type Row = Vec<(String, [u8; 3], Option<[u8; 3]>)>;

fn rows() -> Vec<Row> {
    (0..9)
        .map(|_| {
            (0..120)
                .map(|col| (format!("{col:02}"), [220, 220, 220], None))
                .collect()
        })
        .collect()
}

fn bench_terminal_rows_clone(c: &mut Criterion) {
    let base = rows();
    c.bench_function("terminal/rows-vec-clone-9x120", |b| {
        b.iter(|| black_box(base.clone()))
    });
    let shared: std::sync::Arc<[Row]> = base.into();
    c.bench_function("terminal/rows-arc-clone-9x120", |b| {
        b.iter(|| black_box(shared.clone()))
    });
}