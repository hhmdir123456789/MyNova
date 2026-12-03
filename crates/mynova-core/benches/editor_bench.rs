use criterion::{black_box, criterion_group, criterion_main, Criterion};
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
    let mut editor = make_editor(200);
    c.bench_function("edit/insert-char-200-lines", |b| {
        b.iter(|| {
            editor.insert_text("x");
        })
    });
}

fn bench_undo_snapshot(c: &mut Criterion) {
    let mut editor = make_editor(500);
    c.bench_function("undo/push-snapshot-500-lines", |b| {
        b.iter(|| {
            editor.insert_text("y");
        })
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
    bench_undo_snapshot,
    bench_line_lookup
);
criterion_main!(benches);
