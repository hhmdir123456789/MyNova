//! Tree-sitter 高亮：Python / JSON（后续可加 TOML/Markdown）。
//!
//! 输出按行、按字符列切分的 token；调用方负责映射颜色。
use crate::syntax::TokenKind;
use tree_sitter::{Node, Parser};

pub fn highlight(text: &str, lang: &str) -> Option<Vec<Vec<(usize, usize, TokenKind)>>> {
    let language = match lang {
        "python" => tree_sitter_python::LANGUAGE.into(),
        "json" => tree_sitter_json::LANGUAGE.into(),
        _ => return None,
    };
    let mut parser = Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(text, None)?;

    let line_count = text.lines().count().max(1);
    let mut line_starts = vec![0usize];
    for (index, ch) in text.char_indices() {
        if ch == '\n' {
            line_starts.push(index + 1);
        }
    }
    let mut out: Vec<Vec<(usize, usize, TokenKind)>> = vec![Vec::new(); line_count];
    walk(tree.root_node(), text, &line_starts, &mut out);
    Some(out)
}

fn walk(
    node: Node,
    text: &str,
    line_starts: &[usize],
    out: &mut [Vec<(usize, usize, TokenKind)>],
) {
    if node.child_count() == 0 {
        if let Some(kind) = token_kind(node, text) {
            let start = node.start_byte();
            let end = node.end_byte();
            for (line, line_start) in line_starts.iter().enumerate() {
                let line_end = line_starts
                    .get(line + 1)
                    .map(|next| next - 1)
                    .unwrap_or(text.len());
                if start >= *line_start && start <= line_end {
                    if let Some(chars) = text.get(*line_start..line_end.min(text.len())) {
                        let col = text
                            .get(*line_start..start)
                            .map(|prefix| prefix.chars().count())
                            .unwrap_or(0);
                        let end_col = text
                            .get(*line_start..end.min(line_end))
                            .map(|prefix| prefix.chars().count())
                            .unwrap_or(col);
                        if col < end_col {
                            out[line].push((col, end_col, kind));
                        }
                    }
                    break;
                }
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, text, line_starts, out);
    }
}

fn token_kind(node: Node, text: &str) -> Option<TokenKind> {
    let kind = node.kind();
    let src = node.utf8_text(text.as_bytes()).unwrap_or("");
    match kind {
        "comment" => Some(TokenKind::Comment),
        "string_content" | "string" => Some(TokenKind::String),
        "integer" | "float" | "number" => Some(TokenKind::Number),
        "decorator" => Some(TokenKind::Decorator),
        "true" | "false" | "null" | "none" | "True" | "False" | "None" => {
            Some(TokenKind::Keyword)
        }
        "identifier" => {
            let parent = node.parent()?;
            let field_name = if parent.kind() == "function_definition" {
                "name"
            } else if parent.kind() == "class_definition" {
                "name"
            } else {
                return None;
            };
            if parent
                .child_by_field_name(field_name)
                .map(|name| name.id() == node.id())
                .unwrap_or(false)
            {
                Some(TokenKind::Function)
            } else {
                None
            }
        }
        _ if matches!(
            src,
            "def"
                | "class"
                | "return"
                | "if"
                | "else"
                | "elif"
                | "for"
                | "while"
                | "import"
                | "from"
                | "as"
                | "in"
                | "is"
                | "not"
                | "and"
                | "or"
                | "with"
                | "try"
                | "except"
                | "finally"
                | "raise"
                | "yield"
                | "lambda"
                | "async"
                | "await"
                | "pass"
                | "break"
                | "continue"
                | "global"
                | "nonlocal"
                | "assert"
                | "del"
        ) =>
        {
            Some(TokenKind::Keyword)
        }
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_marks_def_name_and_number() {
        let spans = highlight("def foo():\n    return 42\n", "python").expect("python grammar");
        assert!(spans[0].iter().any(|(_, _, kind)| *kind == TokenKind::Function));
        assert!(spans[0].iter().any(|(_, _, kind)| *kind == TokenKind::Keyword));
        assert!(spans[1].iter().any(|(_, _, kind)| *kind == TokenKind::Number));
    }

    #[test]
    fn json_marks_string_number_and_bool() {
        let spans = highlight("{\"a\": 1, \"ok\": true}", "json").expect("json grammar");
        let kinds: Vec<TokenKind> = spans[0].iter().map(|(_, _, kind)| *kind).collect();
        assert!(kinds.contains(&TokenKind::String));
        assert!(kinds.contains(&TokenKind::Number));
        assert!(kinds.contains(&TokenKind::Keyword));
    }
}