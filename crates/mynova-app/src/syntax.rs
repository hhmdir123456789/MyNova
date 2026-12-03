//! Python 行级词法着色
//!
//! 输入一行文本，输出按类型切分的 token。只做"看得见的着色"，
//! 不构建 AST、不处理跨行三引号（M2 的已知限制）。
//!
//! 不变量：所有 token 的文本按顺序拼起来必须等于输入行。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Builtin,
    String,
    Comment,
    Number,
    Function,
    Decorator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub text: String,
    pub kind: TokenKind,
}

const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
    "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
    "try", "while", "with", "yield", "match", "case",
];

const BUILTINS: &[&str] = &[
    "abs", "all", "any", "bool", "bytes", "callable", "chr", "dict", "dir", "enumerate",
    "eval", "filter", "float", "format", "getattr", "hasattr", "hash", "id", "input", "int",
    "isinstance", "issubclass", "iter", "len", "list", "map", "max", "min", "next", "object",
    "open", "ord", "print", "range", "repr", "reversed", "round", "set", "setattr", "sorted",
    "str", "sum", "super", "tuple", "type", "zip", "self", "Exception", "BaseException",
    "ValueError", "TypeError", "KeyError", "IndexError", "RuntimeError", "StopIteration",
    "NotImplementedError", "OSError", "IOError",
];

pub fn highlight_python(line: &str) -> Vec<Token> {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut tokens: Vec<Token> = Vec::new();
    let mut plain = String::new();
    let mut i = 0;

    while i < len {
        let c = chars[i];

        // 注释：到行尾
        if c == '#' {
            flush_plain(&mut plain, &mut tokens);
            tokens.push(Token {
                text: chars[i..].iter().collect(),
                kind: TokenKind::Comment,
            });
            break;
        }

        // 字符串字面量
        if c == '\'' || c == '"' {
            flush_plain(&mut plain, &mut tokens);
            let (text, next) = scan_string(&chars, i);
            tokens.push(Token {
                text,
                kind: TokenKind::String,
            });
            i = next;
            continue;
        }

        // 装饰器：行首（允许前导空白）的 @ 加标识符
        if c == '@' && chars[..i].iter().all(|ch| ch.is_whitespace()) {
            let mut j = i + 1;
            while j < len
                && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '.')
            {
                j += 1;
            }
            if j > i + 1 {
                flush_plain(&mut plain, &mut tokens);
                tokens.push(Token {
                    text: chars[i..j].iter().collect(),
                    kind: TokenKind::Decorator,
                });
                i = j;
                continue;
            }
        }

        // 数字
        if c.is_ascii_digit() {
            flush_plain(&mut plain, &mut tokens);
            let (text, next) = scan_number(&chars, i);
            tokens.push(Token {
                text,
                kind: TokenKind::Number,
            });
            i = next;
            continue;
        }

        // 标识符 / 关键字 / 内置 / 函数调用 / 字符串前缀
        if c.is_alphabetic() || c == '_' {
            let start = i;
            let mut j = i + 1;
            while j < len && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let word: String = chars[start..j].iter().collect();

            // 字符串前缀：r"..." / f'...' / rb"..." / u"..." 等
            if j < len && (chars[j] == '"' || chars[j] == '\'') && is_string_prefix(&word) {
                flush_plain(&mut plain, &mut tokens);
                let (string, next) = scan_string(&chars, j);
                tokens.push(Token {
                    text: format!("{word}{string}"),
                    kind: TokenKind::String,
                });
                i = next;
                continue;
            }

            flush_plain(&mut plain, &mut tokens);
            let kind = if KEYWORDS.contains(&word.as_str()) {
                TokenKind::Keyword
            } else if BUILTINS.contains(&word.as_str()) {
                TokenKind::Builtin
            } else if is_call(&chars, j) {
                TokenKind::Function
            } else {
                TokenKind::Plain
            };
            tokens.push(Token { text: word, kind });
            i = j;
            continue;
        }

        plain.push(c);
        i += 1;
    }

    flush_plain(&mut plain, &mut tokens);
    tokens
}

fn flush_plain(plain: &mut String, tokens: &mut Vec<Token>) {
    if !plain.is_empty() {
        tokens.push(Token {
            text: std::mem::take(plain),
            kind: TokenKind::Plain,
        });
    }
}

fn is_string_prefix(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    matches!(lower.as_str(), "r" | "b" | "f" | "u" | "rb" | "br" | "fr" | "rf" | "bf")
}

/// 标识符后面（跳过空格）是否紧跟 `(` —— 近似判断函数调用。
fn is_call(chars: &[char], mut j: usize) -> bool {
    while j < chars.len() && chars[j] == ' ' {
        j += 1;
    }
    j < chars.len() && chars[j] == '('
}

fn scan_string(chars: &[char], start: usize) -> (String, usize) {
    let len = chars.len();
    let quote = chars[start];

    let triple = start + 2 < len && chars[start + 1] == quote && chars[start + 2] == quote;
    if triple {
        let mut j = start + 3;
        while j + 2 < len {
            if chars[j] == quote && chars[j + 1] == quote && chars[j + 2] == quote {
                j += 3;
                return (chars[start..j].iter().collect(), j);
            }
            j += 1;
        }
        return (chars[start..len].iter().collect(), len);
    }

    let mut j = start + 1;
    while j < len {
        match chars[j] {
            '\\' => {
                j += 2;
            }
            c if c == quote => {
                j += 1;
                return (chars[start..j.min(len)].iter().collect(), j.min(len));
            }
            _ => {
                j += 1;
            }
        }
    }
    (chars[start..len].iter().collect(), len)
}

fn scan_number(chars: &[char], start: usize) -> (String, usize) {
    let len = chars.len();
    let mut j = start;

    // 0x / 0o / 0b
    if chars[j] == '0' && j + 1 < len && matches!(chars[j + 1], 'x' | 'X' | 'o' | 'O' | 'b' | 'B')
    {
        j += 2;
        while j < len && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
            j += 1;
        }
        return (chars[start..j].iter().collect(), j);
    }

    while j < len && (chars[j].is_ascii_digit() || chars[j] == '_') {
        j += 1;
    }
    if j + 1 < len && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
        j += 1;
        while j < len && (chars[j].is_ascii_digit() || chars[j] == '_') {
            j += 1;
        }
    }
    if j < len && (chars[j] == 'e' || chars[j] == 'E') {
        j += 1;
        if j < len && (chars[j] == '+' || chars[j] == '-') {
            j += 1;
        }
        while j < len && chars[j].is_ascii_digit() {
            j += 1;
        }
    }
    if j < len && (chars[j] == 'j' || chars[j] == 'J') {
        j += 1;
    }
    (chars[start..j].iter().collect(), j)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(String, TokenKind)> {
        highlight_python(line)
            .into_iter()
            .map(|t| (t.text, t.kind))
            .collect()
    }

    fn kinds_of(line: &str) -> Vec<TokenKind> {
        highlight_python(line).into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn tokens_concatenate_back_to_input() {
        let samples = [
            "",
            "def foo(a, b=1):",
            "    # 注释 with 'quotes'",
            r#"s = "a\"b" + 'c'"#,
            "x = 0x1F_FF + 3.14e-2j",
            "@decorator(arg=1)",
            "print(f\"{name}\", r'\\d+')",
            "中文变量 = 42  # 中文注释",
        ];
        for line in samples {
            let joined: String = highlight_python(line).into_iter().map(|t| t.text).collect();
            assert_eq!(joined, line, "token 拼接不等于原文: {line:?}");
        }
    }

    #[test]
    fn highlights_def_keyword_and_function_name() {
        let tokens = kinds("def foo(a, b):");
        assert_eq!(tokens[0], ("def".to_string(), TokenKind::Keyword));
        assert_eq!(tokens[1], (" ".to_string(), TokenKind::Plain));
        assert_eq!(tokens[2], ("foo".to_string(), TokenKind::Function));
    }

    #[test]
    fn builtin_is_not_function() {
        let tokens = kinds("print(1)");
        assert_eq!(tokens[0], ("print".to_string(), TokenKind::Builtin));
    }

    #[test]
    fn comment_runs_to_end_of_line() {
        let tokens = kinds("# 这是注释");
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].1, TokenKind::Comment);
    }

    #[test]
    fn hash_inside_string_is_not_comment() {
        let tokens = kinds(r#"s = "a # b""#);
        assert!(tokens.iter().all(|(_, kind)| *kind != TokenKind::Comment));
        assert!(tokens.iter().any(|(text, kind)| *kind == TokenKind::String
            && text.contains('#')));
    }

    #[test]
    fn escapes_do_not_end_string_early() {
        let tokens = kinds(r#"s = "a\"b""#);
        let strings: Vec<_> = tokens
            .iter()
            .filter(|(_, kind)| *kind == TokenKind::String)
            .collect();
        assert_eq!(strings.len(), 1);
        assert_eq!(strings[0].0, r#""a\"b""#);
    }

    #[test]
    fn string_prefix_is_colored_as_string() {
        let tokens = kinds("x = f\"{name}\"");
        assert!(tokens
            .iter()
            .any(|(text, kind)| *kind == TokenKind::String && text.starts_with("f\"")));
    }

    #[test]
    fn numbers_cover_hex_float_and_complex() {
        let kinds = kinds_of("a = 0x1F + 3.14e-2j");
        assert!(kinds.contains(&TokenKind::Number));
        let numbers: Vec<String> = highlight_python("a = 0x1F + 3.14e-2j")
            .into_iter()
            .filter(|t| t.kind == TokenKind::Number)
            .map(|t| t.text)
            .collect();
        assert_eq!(numbers, vec!["0x1F", "3.14e-2j"]);
    }

    #[test]
    fn decorator_is_highlighted() {
        let tokens = kinds("@app.route(\"/\")");
        assert_eq!(tokens[0].0, "@app.route");
        assert_eq!(tokens[0].1, TokenKind::Decorator);
    }

    #[test]
    fn method_call_is_function_like() {
        let tokens = kinds("obj.method(1)");
        assert!(tokens
            .iter()
            .any(|(text, kind)| text == "method" && *kind == TokenKind::Function));
    }

    #[test]
    fn chinese_identifier_does_not_panic_and_stays_plain() {
        let tokens = kinds("变量 = 1");
        assert_eq!(tokens[0].0, "变量");
        assert_eq!(tokens[0].1, TokenKind::Plain);
    }
}
