//! 最小 Python 提取函数：把选中行搬进新函数，原位替换为调用。
//! 不做参数/返回值推断；只保证缩进和调用顺序正确。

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
    let selected: Vec<&str> = (start_line..=end_line)
        .map(|index| lines[index].as_str())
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
    let mut function = Vec::new();
    function.push(format!("{indent}def {name}():"));
    for line in &selected {
        if line.trim().is_empty() {
            function.push(String::new());
        } else {
            function.push(format!("    {line}"));
        }
    }
    function.push(String::new());
    let call = format!("{indent}{name}()");
    let mut out = Vec::new();
    let function_len = function.len();
    out.extend(lines.drain(..start_line));
    out.extend(function);
    out.extend(lines.drain(..(end_line - start_line + 1)));
    out.insert(start_line + function_len.saturating_sub(1), call);
    Some(out.join("\n"))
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
        assert!(result.contains("    print(a)"));
        assert!(result.contains("show()\n"));
    }

    #[test]
    fn rejects_invalid_name_and_empty_selection() {
        assert!(extract_function("x\n", 0, 0, "1bad").is_none());
        assert!(extract_function("x\n", 0, 0, "").is_none());
        assert!(extract_function("x\n", 5, 6, "f").is_none());
    }
}
