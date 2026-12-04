//! 代码折叠区间（纯逻辑，不碰 GUI/渲染器）。
//!
//! 按缩进识别 Python 块：`def` / `class` / `if` / `for` / `while` / `try` /
//! `with` / `match` 等块头行之后，所有缩进更深的行都属于该块，区间折叠到
//! 最后一个这样的行。空行与注释行是**透明的**：它们既不会成为块尾，也不会
//! 终止块（块尾取最后一个更深代码行）。
//!
//! 约定：
//! - 行号 0-based，`FoldRange` 含首尾行。
//! - 制表符按 **4 列**计（不是跳到 8 的制表位），便于和 4 空格缩进混排。
//! - 行尾的 `\r` 会被剥掉，CRLF 文本与 LF 文本得到相同区间。
//! - 不做 AST：多行表达式（如 `def f(\n    a,\n):`）的续行按"更深即块内"
//!   处理，属于轻量启发式的已知边界。

/// 一个可折叠区间，0-based，**含首尾行**。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldRange {
    pub start_line: usize,
    pub end_line: usize,
}

/// 制表符折算的列宽。与 `Editor::indent()` 插入的 4 空格保持一致。
const TAB_WIDTH: usize = 4;

/// 会开启缩进块的关键字（长词在前，边界判断本身已能防前缀误判）。
const BLOCK_OPENERS: &[&str] = &[
    "async def",
    "async for",
    "async with",
    "class",
    "def",
    "if",
    "elif",
    "else",
    "for",
    "while",
    "try",
    "except",
    "finally",
    "with",
    "match",
    "case",
];

/// 生成 Python 缩进折叠区间，按 `start_line` 升序返回。
///
/// 只有"块头 + 至少一个更深代码行"才产生区间；注释或空行构成的块身不产生区间。
pub fn python_fold_ranges(text: &str) -> Vec<FoldRange> {
    let mut lines: Vec<LineInfo> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let code = line.trim_start();
        if code.is_empty() || code.starts_with('#') {
            // 空行 / 注释行：块内透明。
            lines.push(LineInfo {
                code: None,
                indent: 0,
            });
        } else {
            lines.push(LineInfo {
                code: Some(code),
                indent: indent_width(line),
            });
        }
    }

    let mut ranges = Vec::new();
    for (index, info) in lines.iter().enumerate() {
        let Some(code) = info.code else {
            continue;
        };
        if !is_block_opener(code) {
            continue;
        }
        let header_indent = info.indent;
        let mut end_line = index;
        for (offset, next) in lines.iter().enumerate().skip(index + 1) {
            if next.code.is_none() {
                // 空行/注释行不延长区间，也不终止块。
                continue;
            }
            if next.indent <= header_indent {
                break;
            }
            end_line = offset;
        }
        if end_line > index {
            ranges.push(FoldRange {
                start_line: index,
                end_line,
            });
        }
    }
    ranges
}

/// 每一行的预处理结果。`code == None` 表示空行或纯注释行。
struct LineInfo<'a> {
    code: Option<&'a str>,
    indent: usize,
}

/// 行首缩进宽度：空格 1 列，制表符 [`TAB_WIDTH`] 列。
fn indent_width(line: &str) -> usize {
    let mut width = 0;
    for ch in line.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => width += TAB_WIDTH,
            _ => break,
        }
    }
    width
}

fn is_block_opener(code: &str) -> bool {
    BLOCK_OPENERS
        .iter()
        .any(|keyword| starts_with_keyword(code, keyword))
}

/// 关键字后必须紧跟空白、`:`、`(` 或行尾，避免 `format` 被当成 `for`。
fn starts_with_keyword(code: &str, keyword: &str) -> bool {
    let Some(rest) = code.strip_prefix(keyword) else {
        return false;
    };
    match rest.chars().next() {
        None => true,
        Some(ch) => matches!(ch, ' ' | '\t' | ':' | '('),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_def_block_with_crlf() {
        let text = "def foo():\r\n    a = 1\r\n    b = 2\r\n\r\nx = 3\r\n";
        assert_eq!(
            python_fold_ranges(text),
            vec![FoldRange {
                start_line: 0,
                end_line: 2,
            }]
        );
    }

    #[test]
    fn nested_class_keeps_inner_and_outer_blocks() {
        let text = "class A:\n    class B:\n        def f(self):\n            pass\n\n    x = 1\n";
        assert_eq!(
            python_fold_ranges(text),
            vec![
                FoldRange {
                    start_line: 0,
                    end_line: 5,
                },
                FoldRange {
                    start_line: 1,
                    end_line: 3,
                },
                FoldRange {
                    start_line: 2,
                    end_line: 3,
                },
            ]
        );
    }

    #[test]
    fn if_and_else_are_separate_ranges() {
        let text = "if x:\n    a = 1\nelse:\n    b = 2\n";
        assert_eq!(
            python_fold_ranges(text),
            vec![
                FoldRange {
                    start_line: 0,
                    end_line: 1,
                },
                FoldRange {
                    start_line: 2,
                    end_line: 3,
                },
            ]
        );
    }

    #[test]
    fn trailing_blank_lines_do_not_extend_the_tail() {
        let text = "def f():\n    a = 1\n\n\n";
        assert_eq!(
            python_fold_ranges(text),
            vec![FoldRange {
                start_line: 0,
                end_line: 1,
            }]
        );
    }

    #[test]
    fn tab_counts_as_four_spaces() {
        // 块头 1 个 tab = 4 列；正文 4 个空格 = 4 列，不算更深 —— 所以只有 def 区间。
        let text = "def f():\n\tif x:\n    return 1\n";
        assert_eq!(
            python_fold_ranges(text),
            vec![FoldRange {
                start_line: 0,
                end_line: 2,
            }]
        );
    }

    #[test]
    fn multi_block_file_like_text() {
        let text = concat!(
            "\"\"\"mod\"\"\"\n",
            "import os\n",
            "\n",
            "# helper\n",
            "def a():\n",
            "    return 1\n",
            "\n",
            "class B:\n",
            "    def m(self):\n",
            "        return 2\n",
            "\n",
            "    def n(self):\n",
            "        return 3\n",
            "\n",
            "if __name__ == \"__main__\":\n",
            "    a()\n",
        );
        assert_eq!(
            python_fold_ranges(text),
            vec![
                FoldRange {
                    start_line: 4,
                    end_line: 5,
                },
                FoldRange {
                    start_line: 7,
                    end_line: 12,
                },
                FoldRange {
                    start_line: 8,
                    end_line: 9,
                },
                FoldRange {
                    start_line: 11,
                    end_line: 12,
                },
                FoldRange {
                    start_line: 14,
                    end_line: 15,
                },
            ]
        );
    }
}
