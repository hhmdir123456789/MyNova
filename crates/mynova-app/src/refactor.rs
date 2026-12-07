//! Python 提取函数（tree-sitter AST）：自由变量、多个 return、调用点替换。
//! 仍是启发式：不处理闭包/global/async/属性级副作用，也不更新其它调用点。

use std::collections::BTreeSet;

use tree_sitter::{Node, Parser};

const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while",
    "with", "yield",
];

const BUILTINS: &[&str] = &[
    "print", "len", "range", "str", "int", "float", "bool", "list", "dict", "set", "tuple",
    "sum", "min", "max", "open", "enumerate", "zip", "isinstance", "super", "type", "abs",
    "sorted", "reversed", "any", "all", "map", "filter", "round", "self",
];

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (index, ch) in text.char_indices() {
        if ch == '\n' {
            starts.push(index + 1);
        }
    }
    starts
}

fn is_store(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "assignment" | "augmented_assignment" => parent
            .child_by_field_name("left")
            .map(|left| left.id() == node.id() || (left.start_byte() <= node.start_byte() && node.end_byte() <= left.end_byte()))
            .unwrap_or(false),
        "for_statement" => parent
            .child_by_field_name("left")
            .map(|left| left.id() == node.id() || (left.start_byte() <= node.start_byte() && node.end_byte() <= left.end_byte()))
            .unwrap_or(false),
        "function_definition" | "class_definition" => parent
            .child_by_field_name("name")
            .map(|name| name.id() == node.id())
            .unwrap_or(false),
        "parameters" | "lambda_parameters" => true,
        "import_statement" | "import_from_statement" | "aliased_import" => true,
        "with_item" | "as_pattern" => true,
        "named_expression" => parent
            .child_by_field_name("name")
            .map(|name| name.id() == node.id())
            .unwrap_or(false),
        _ => false,
    }
}

fn attribute_name(node: Node) -> bool {
    node.parent()
        .map(|parent| {
            parent.kind() == "attribute"
                && parent
                    .child_by_field_name("attribute")
                    .map(|attribute| attribute.id() == node.id())
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

fn collect_with_source(
    node: Node,
    source: &str,
    start: usize,
    end: usize,
    bound: &mut BTreeSet<String>,
    used: &mut BTreeSet<String>,
    returns: &mut usize,
) {
    if node.start_byte() >= start && node.end_byte() <= end {
        if node.kind() == "return_statement" {
            *returns += 1;
        }
        if node.kind() == "identifier" && !attribute_name(node) {
            if let Ok(text) = node.utf8_text(source.as_bytes()) {
                let name = text.to_string();
                if is_store(node) {
                    bound.insert(name);
                } else {
                    used.insert(name);
                }
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_with_source(child, source, start, end, bound, used, returns);
    }
}

fn free_names(node: Node, source: &str, start: usize, end: usize) -> (Vec<String>, usize) {
    let mut bound = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut returns = 0;
    collect_with_source(node, source, start, end, &mut bound, &mut used, &mut returns);
    let mut params: Vec<String> = used
        .into_iter()
        .filter(|name| {
            name.chars()
                .next()
                .map(|ch| ch.is_ascii_alphabetic() || ch == '_')
                .unwrap_or(false)
                && !bound.contains(name)
                && !KEYWORDS.contains(&name.as_str())
                && !BUILTINS.contains(&name.as_str())
        })
        .collect();
    params.sort();
    (params, returns)
}

pub fn extract_function(
    text: &str,
    start_line: usize,
    end_line: usize,
    name: &str,
) -> Option<String> {
    if name.is_empty()
        || !name
            .chars()
            .all(|ch| ch.is_alphanumeric() || ch == '_')
        || name.chars().next().map(|ch| ch.is_ascii_digit()).unwrap_or(true)
    {
        return None;
    }
    let starts = line_starts(text);
    if start_line >= starts.len() || end_line >= starts.len() || start_line > end_line {
        return None;
    }
    let start = starts[start_line];
    let end = starts
        .get(end_line + 1)
        .map(|next| next.saturating_sub(1))
        .unwrap_or(text.len());
    if start > end || text[start..end].trim().is_empty() {
        return None;
    }
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_python::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(text, None)?;
    let (params, _returns) = free_names(tree.root_node(), text, start, end);

    let raw_lines: Vec<&str> = text.split('\n').collect();
    let base = raw_lines[start_line..=end_line]
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let indent = " ".repeat(base);
    let mut function = vec![format!("{indent}def {name}({}):", params.join(", "))];
    for line in &raw_lines[start_line..=end_line] {
        if line.trim().is_empty() {
            function.push(String::new());
        } else {
            let stripped = if line.len() >= base { &line[base..] } else { line };
            function.push(format!("    {stripped}"));
        }
    }
    let call = format!("{indent}{name}({})", params.join(", "));

    let before = &text[..start];
    let after = &text[end..];
    Some(format!("{before}{}\n{call}{after}", function.join("\n")))
}


/// 项目级 AST 调用点重命名：只改 `old(...)` 的 callee，不动定义/属性调用。
pub fn rename_callsites(
    root: &std::path::Path,
    old: &str,
    new: &str,
) -> std::io::Result<(usize, usize)> {
    fn walk(
        dir: &std::path::Path,
        backup_root: &std::path::Path,
        old: &str,
        new: &str,
        files: &mut usize,
        edits: &mut usize,
    ) -> std::io::Result<()> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
            if path.is_dir() {
                if matches!(name, ".git" | "target" | ".mynova" | "node_modules" | ".venv" | "venv") {
                    continue;
                }
                walk(&path, backup_root, old, new, files, edits)?;
            } else if path.extension().and_then(|value| value.to_str()) == Some("py") {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let mut parser = Parser::new();
                if parser
                    .set_language(&tree_sitter_python::LANGUAGE.into())
                    .is_err()
                {
                    continue;
                }
                let Some(tree) = parser.parse(&text, None) else {
                    continue;
                };
                let mut ranges = Vec::new();
                collect_calls(tree.root_node(), &text, old, &mut ranges);
                if ranges.is_empty() {
                    continue;
                }
                let mut updated = text.clone();
                ranges.sort_by(|left, right| right.0.cmp(&left.0));
                for (start, end) in &ranges {
                    if *end <= updated.len() {
                        updated.replace_range(*start..*end, new);
                    }
                }
                backup_file(backup_root, &path)?;
                std::fs::write(&path, updated)?;
                *files += 1;
                *edits += ranges.len();
            }
        }
        Ok(())
    }
    fn collect_calls(node: Node, source: &str, old: &str, out: &mut Vec<(usize, usize)>) {
        if node.kind() == "call" {
            if let Some(function) = node.child_by_field_name("function") {
                if function.kind() == "identifier" {
                    if let Ok(text) = function.utf8_text(source.as_bytes()) {
                        if text == old {
                            out.push((function.start_byte(), function.end_byte()));
                        }
                    }
                }
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect_calls(child, source, old, out);
        }
    }
    let mut files = 0;
    let mut edits = 0;
    walk(root, root, old, new, &mut files, &mut edits)?;
    Ok((files, edits))
}


/// 完整 AST 重命名：定义点、调用 callee、属性名（obj.method）、变量引用都替换。
#[allow(dead_code)] // 无作用域版本保留给脚本/测试
pub fn rename_symbols(
    root: &std::path::Path,
    old: &str,
    new: &str,
) -> std::io::Result<(usize, usize)> {
    fn walk(
        dir: &std::path::Path,
        backup_root: &std::path::Path,
        old: &str,
        new: &str,
        files: &mut usize,
        edits: &mut usize,
    ) -> std::io::Result<()> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
            if path.is_dir() {
                if matches!(name, ".git" | "target" | ".mynova" | "node_modules" | ".venv" | "venv") {
                    continue;
                }
                walk(&path, backup_root, old, new, files, edits)?;
            } else if path.extension().and_then(|value| value.to_str()) == Some("py") {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let mut parser = Parser::new();
                if parser
                    .set_language(&tree_sitter_python::LANGUAGE.into())
                    .is_err()
                {
                    continue;
                }
                let Some(tree) = parser.parse(&text, None) else {
                    continue;
                };
                let mut ranges = Vec::new();
                collect_identifiers(tree.root_node(), &text, old, &mut ranges);
                ranges.sort_unstable();
                ranges.dedup();
                if ranges.is_empty() {
                    continue;
                }
                let mut updated = text.clone();
                ranges.sort_by(|left, right| right.0.cmp(&left.0));
                for (start, end) in &ranges {
                    if *end <= updated.len() {
                        updated.replace_range(*start..*end, new);
                    }
                }
                backup_file(backup_root, &path)?;
                std::fs::write(&path, updated)?;
                *files += 1;
                *edits += ranges.len();
            }
        }
        Ok(())
    }
    fn collect_identifiers(node: Node, source: &str, old: &str, out: &mut Vec<(usize, usize)>) {
        if node.kind() == "identifier" {
            if let Ok(text) = node.utf8_text(source.as_bytes()) {
                if text == old {
                    out.push((node.start_byte(), node.end_byte()));
                }
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect_identifiers(child, source, old, out);
        }
    }
    let mut files = 0;
    let mut edits = 0;
    walk(root, root, old, new, &mut files, &mut edits)?;
    Ok((files, edits))
}


fn definition_name(node: Node) -> bool {
    node.parent()
        .map(|parent| {
            matches!(parent.kind(), "function_definition" | "class_definition")
                && parent
                    .child_by_field_name("name")
                    .map(|name| name.id() == node.id())
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

fn scope_binds(scope: Node, old: &str, source: &str) -> bool {
    let mut cursor = scope.walk();
    for child in scope.children(&mut cursor) {
        if matches!(child.kind(), "function_definition" | "class_definition" | "lambda") {
            continue;
        }
        if child.kind() == "identifier" && is_store(child) {
            if child.utf8_text(source.as_bytes()).ok() == Some(old) {
                return true;
            }
        }
        if scope_binds(child, old, source) {
            return true;
        }
    }
    false
}

fn shadowed(node: Node, old: &str, source: &str) -> bool {
    let mut current = node.parent();
    while let Some(parent) = current {
        if matches!(parent.kind(), "function_definition" | "class_definition" | "lambda")
            && scope_binds(parent, old, source)
        {
            return true;
        }
        current = parent.parent();
    }
    false
}

/// 作用域感知的完整重命名：跳过被函数/类局部变量遮蔽的引用，属性名照常替换。
pub fn rename_symbols_scoped(
    root: &std::path::Path,
    old: &str,
    new: &str,
) -> std::io::Result<(usize, usize)> {
    fn walk(
        dir: &std::path::Path,
        backup_root: &std::path::Path,
        old: &str,
        new: &str,
        files: &mut usize,
        edits: &mut usize,
    ) -> std::io::Result<()> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
            if path.is_dir() {
                if matches!(name, ".git" | "target" | ".mynova" | "node_modules" | ".venv" | "venv") {
                    continue;
                }
                walk(&path, backup_root, old, new, files, edits)?;
            } else if path.extension().and_then(|value| value.to_str()) == Some("py") {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let mut parser = Parser::new();
                if parser
                    .set_language(&tree_sitter_python::LANGUAGE.into())
                    .is_err()
                {
                    continue;
                }
                let Some(tree) = parser.parse(&text, None) else {
                    continue;
                };
                let mut ranges = Vec::new();
                collect_scoped(tree.root_node(), &text, old, &mut ranges);
                ranges.sort_unstable();
                ranges.dedup();
                if ranges.is_empty() {
                    continue;
                }
                let mut updated = text.clone();
                ranges.sort_by(|left, right| right.0.cmp(&left.0));
                for (start, end) in &ranges {
                    if *end <= updated.len() {
                        updated.replace_range(*start..*end, new);
                    }
                }
                backup_file(backup_root, &path)?;
                std::fs::write(&path, updated)?;
                *files += 1;
                *edits += ranges.len();
            }
        }
        Ok(())
    }
    fn collect_scoped(node: Node, source: &str, old: &str, out: &mut Vec<(usize, usize)>) {
        if node.kind() == "identifier" {
            if let Ok(text) = node.utf8_text(source.as_bytes()) {
                if text == old {
                    let keep = definition_name(node)
                        || attribute_name(node)
                        || (!shadowed(node, old, source) && !is_store(node));
                    if keep {
                        out.push((node.start_byte(), node.end_byte()));
                    }
                }
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect_scoped(child, source, old, out);
        }
    }
    let mut files = 0;
    let mut edits = 0;
    walk(root, root, old, new, &mut files, &mut edits)?;
    Ok((files, edits))
}

fn backup_file(root: &std::path::Path, path: &std::path::Path) -> std::io::Result<()> {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let target = root
        .join(".mynova")
        .join("refactor")
        .join(secs.to_string())
        .join(relative);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(path, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_top_level_lines() {
        let text = "a = 1\nprint(a)\n";
        let result = extract_function(text, 0, 1, "show").unwrap();
        assert!(result.contains("def show():"));
        assert!(result.contains("    a = 1"));
        assert!(result.contains("show()\n"));
    }

    #[test]
    fn infers_free_variables() {
        let text = "total = a + 1\nreturn total\n";
        let result = extract_function(text, 0, 1, "add_one").unwrap();
        assert!(result.contains("def add_one(a):"), "result: {result}");
        assert!(result.contains("add_one(a)"));
    }

    #[test]
    fn keeps_multiple_returns_inside_function() {
        let text = "if flag:\n    return 1\nreturn 2\n";
        let result = extract_function(text, 0, 2, "pick").unwrap();
        assert!(result.contains("def pick(flag):"), "result: {result}");
        assert!(result.contains("    return 1"));
        assert!(result.contains("    return 2"));
        assert!(result.contains("pick(flag)"));
    }

    #[test]
    fn writes_extracted_file_headlessly() {
        let dir = std::env::temp_dir().join(format!("mynova-extract-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.py");
        std::fs::write(&path, "x = a + b\nprint(x)\n").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let extracted = extract_function(&text, 0, 1, "calc").unwrap();
        std::fs::write(&path, &extracted).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.starts_with("def calc(a, b):"));
        assert!(written.contains("calc(a, b)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renames_callsites_across_files() {
        let dir = std::env::temp_dir().join(format!("mynova-calls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.py"), "def foo():\n    pass\n").unwrap();
        std::fs::write(dir.join("b.py"), "foo()\nprint(foo())\n").unwrap();
        let (files, edits) = rename_callsites(&dir, "foo", "bar").unwrap();
        assert_eq!((files, edits), (1, 2));
        let a = std::fs::read_to_string(dir.join("a.py")).unwrap();
        assert!(a.contains("def foo"));
        let b = std::fs::read_to_string(dir.join("b.py")).unwrap();
        assert!(b.contains("bar()"));
        assert!(b.contains("print(bar())"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renames_definitions_calls_and_attributes() {
        let dir = std::env::temp_dir().join(format!("mynova-fullrename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.py"), "def foo():\n    pass\n").unwrap();
        std::fs::write(dir.join("b.py"), "foo()\nobj.foo()\nx = foo\n").unwrap();
        let (files, edits) = rename_symbols(&dir, "foo", "bar").unwrap();
        assert_eq!(files, 2);
        assert_eq!(edits, 4);
        let a = std::fs::read_to_string(dir.join("a.py")).unwrap();
        assert!(a.contains("def bar"));
        let b = std::fs::read_to_string(dir.join("b.py")).unwrap();
        assert!(b.contains("bar()"));
        assert!(b.contains("obj.bar()"));
        assert!(b.contains("x = bar"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scoped_rename_skips_shadowed_locals() {
        let dir = std::env::temp_dir().join(format!("mynova-scoped-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.py"), "def foo():\n    pass\n").unwrap();
        std::fs::write(
            dir.join("b.py"),
            "foo()\nobj.foo()\ndef local(foo):\n    return foo\n",
        )
        .unwrap();
        let (files, edits) = rename_symbols_scoped(&dir, "foo", "bar").unwrap();
        assert_eq!(files, 2);
        assert_eq!(edits, 3);
        let b = std::fs::read_to_string(dir.join("b.py")).unwrap();
        assert!(b.contains("bar()"));
        assert!(b.contains("obj.bar()"));
        assert!(b.contains("def local(foo):"));
        assert!(b.contains("return foo"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_name_and_empty_selection() {
        assert!(extract_function("x\n", 0, 0, "1bad").is_none());
        assert!(extract_function("x\n", 0, 0, "").is_none());
        assert!(extract_function("x\n", 5, 6, "f").is_none());
    }
}
