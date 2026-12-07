//! 最小 Python 提取函数：把选中行搬进新函数，原位替换为调用。
//! 启发式分析自由变量与 return；不做完整 AST/作用域分析。

use std::collections::BTreeSet;

const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while",
    "with", "yield", "self",
];

const BUILTINS: &[&str] = &[
    "print", "len", "range", "str", "int", "float", "bool", "list", "dict", "set", "tuple",
    "sum", "min", "max", "open", "enumerate", "zip", "isinstance", "super", "type", "abs",
    "sorted", "reversed", "any", "all", "map", "filter", "round",
];

fn names(line: &str) -> Vec<String> {
    let code = line.split('#').next().unwrap_or("");
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in code.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch);
        } else {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn assigned(line: &str) -> Vec<String> {
    let code = line.split('#').next().unwrap_or("");
    let mut out = Vec::new();
    if code.trim_start().starts_with("import ") || code.trim_start().starts_with("from ") {
        out.extend(names(code));
        return out;
    }
    if let Some(eq) = code.find('=') {
        let left = &code[..eq];
        if !left.trim_end().ends_with(['=', '!', '<', '>']) {
            out.extend(names(left));
        }
    }
    if let Some(rest) = code.trim_start().strip_prefix("for ") {
        if let Some(in_pos) = rest.find(" in ") {
            out.extend(names(&rest[..in_pos]));
        }
    }
    if let Some(rest) = code.trim_start().strip_prefix("with ") {
        if let Some(as_pos) = rest.rfind(" as ") {
            out.extend(names(&rest[as_pos + 4..]));
        }
    }
    out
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
    let mut lines: Vec<String> = text.split('\n').map(|line| line.to_string()).collect();
    if start_line >= lines.len() || end_line >= lines.len() || start_line > end_line {
        return None;
    }
    let selected: Vec<String> = (start_line..=end_line)
        .map(|index| lines[index].clone())
        .collect();
    if selected.iter().all(|line| line.trim().is_empty()) {
        return None;
    }
    let base = selected
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let indent = " ".repeat(base);

    let mut return_expr: Option<String> = None;
    let mut body_lines = selected.clone();
    if let Some(last) = body_lines.iter().rfind(|line| !line.trim().is_empty()) {
        if let Some(expr) = last.trim().strip_prefix("return ") {
            return_expr = Some(expr.trim().to_string());
            let index = body_lines.iter().position(|line| line == last).unwrap_or(0);
            body_lines.remove(index);
        }
    }

    let mut assigned_names: BTreeSet<String> = BTreeSet::new();
    let mut used_names: BTreeSet<String> = BTreeSet::new();
    for line in &body_lines {
        assigned_names.extend(assigned(line));
        used_names.extend(names(line));
    }
    let mut params: Vec<String> = used_names
        .into_iter()
        .filter(|name| {
            name.chars().next().map(|ch| ch.is_ascii_alphabetic() || ch == '_').unwrap_or(false)
                && !assigned_names.contains(name)
                && !KEYWORDS.contains(&name.as_str())
                && !BUILTINS.contains(&name.as_str())
        })
        .collect();
    params.sort();

    let mut function = Vec::new();
    function.push(format!("{indent}def {name}({}):", params.join(", ")));
    for line in &body_lines {
        if line.trim().is_empty() {
            function.push(String::new());
        } else {
            let stripped = if line.len() >= base { &line[base..] } else { line };
            function.push(format!("    {stripped}"));
        }
    }
    if let Some(expr) = &return_expr {
        function.push(format!("    return {expr}"));
    }
    let call = format!("{indent}{name}({})", params.join(", "));

    let mut tail = lines.split_off(end_line + 1);
    lines.truncate(start_line);
    let mut out = lines;
    out.extend(function);
    out.push(call);
    out.append(&mut tail);
    Some(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_top_level_lines() {
        let text = "a = 1\nprint(a)\n";
        let result = extract_function(text, 0, 1, "show").unwrap();
        eprintln!("RESULT={result:?}");
        assert!(result.contains("def show():"));
        assert!(result.contains("    a = 1"));
        assert!(result.contains("    print(a)"));
        assert!(result.contains("show()\n"));
    }

    #[test]
    fn infers_free_variables_and_return() {
        let text = "total = a + 1\nreturn total\n";
        let result = extract_function(text, 0, 1, "add_one").unwrap();
        eprintln!("RESULT2={result:?}");
        assert!(result.contains("def add_one(a):"));
        assert!(result.contains("    total = a + 1"));
        assert!(result.contains("    return total"));
        assert!(result.contains("add_one(a)"));
    }

    #[test]
    fn writes_extracted_file_headlessly() {
        let dir = std::env::temp_dir().join(format!(
            "mynova-extract-{}",
            std::process::id()
        ));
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
    fn rejects_invalid_name_and_empty_selection() {
        assert!(extract_function("x\n", 0, 0, "1bad").is_none());
        assert!(extract_function("x\n", 0, 0, "").is_none());
        assert!(extract_function("x\n", 5, 6, "f").is_none());
    }
}
