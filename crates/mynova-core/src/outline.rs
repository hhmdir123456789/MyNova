//! 轻量大纲：从源码行提取 Python `def` / `class` / `async def`。
//! 不做完整 AST，只用于大纲面板与跳转；注释/字符串里的同名文本会被误判，
//! 但按"行首缩进 + 关键字"过滤后误报很少。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineKind {
    Function,
    Class,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub kind: OutlineKind,
    pub name: String,
    /// 0-based 行号
    pub line: usize,
    /// 0-based 字符列（关键字前面的缩进）
    pub col: usize,
}

pub fn outline(text: &str) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    for (line_index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        let (kind, rest) = if let Some(rest) = trimmed.strip_prefix("async def ") {
            (OutlineKind::Function, rest)
        } else if let Some(rest) = trimmed.strip_prefix("def ") {
            (OutlineKind::Function, rest)
        } else if let Some(rest) = trimmed.strip_prefix("class ") {
            (OutlineKind::Class, rest)
        } else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '.')
            .collect();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let col = line.chars().count() - trimmed.chars().count();
        items.push(OutlineItem {
            kind,
            name,
            line: line_index,
            col,
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_def_and_class() {
        let items = outline("class A:\n    def foo(self):\n        pass\n\ndef bar():\n    pass\n");
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].kind, OutlineKind::Class);
        assert_eq!(items[0].name, "A");
        assert_eq!(items[1].kind, OutlineKind::Function);
        assert_eq!(items[1].name, "foo");
        assert_eq!(items[1].line, 1);
        assert_eq!(items[1].col, 4);
        assert_eq!(items[2].name, "bar");
    }

    #[test]
    fn async_def_is_function() {
        let items = outline("async def fetch():\n    pass\n");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, OutlineKind::Function);
        assert_eq!(items[0].name, "fetch");
    }

    #[test]
    fn ignores_comments_and_plain_lines() {
        let items = outline("# def fake():\nx = 1\nprint('def nope()')\n");
        assert!(items.is_empty());
    }

    #[test]
    fn unicode_names_and_dots() {
        let items = outline("class 中文类:\n    def 方法(self):\n        pass\n");
        assert_eq!(items[0].name, "中文类");
        assert_eq!(items[1].name, "方法");
        let dotted = outline("class a.b:\n");
        assert_eq!(dotted[0].name, "a.b");
    }

    #[test]
    fn empty_text() {
        assert!(outline("").is_empty());
    }
}
