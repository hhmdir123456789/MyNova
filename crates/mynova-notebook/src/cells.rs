//! 文本 cell 源格式（py:percent）：`# %%` 切分单元格，`# %% [markdown]` 标记 markdown。
//!
//! 这是 MyNova 推荐的 Notebook 源格式：纯文本、可 diff、可直接当脚本运行；
//! `.ipynb` 只作为导入/导出格式。

use crate::notebook::{Cell, CellKind};

/// 解析 py:percent 文本为 cells。第一个 `# %%` 之前的内容（若不为空）视为一个 code cell。
pub fn parse_percent(text: &str) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut current_kind = CellKind::Code;
    let mut current: Vec<&str> = Vec::new();
    let mut started = false;

    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("# %%") {
            if started || !current.is_empty() {
                cells.push(Cell {
                    kind: current_kind,
                    source: current.join("\n").trim_end_matches('\n').to_string(),
                });
                current.clear();
            }
            started = true;
            current_kind = if rest.trim().starts_with("[markdown]") {
                CellKind::Markdown
            } else {
                CellKind::Code
            };
            continue;
        }
        current.push(line);
    }
    if started || !current.is_empty() {
        cells.push(Cell {
            kind: current_kind,
            source: current.join("\n").trim_end_matches('\n').to_string(),
        });
    }
    // 去掉纯空白 cell（常见于文件末尾的 `# %%`）。
    cells.retain(|cell| !cell.source.trim().is_empty());
    cells
}

/// 序列化为 py:percent 文本。
pub fn serialize_percent(cells: &[Cell]) -> String {
    let mut out = String::new();
    for cell in cells {
        if !out.is_empty() {
            out.push('\n');
        }
        match cell.kind {
            CellKind::Code => out.push_str("# %%\n"),
            CellKind::Markdown => out.push_str("# %% [markdown]\n"),
            CellKind::Raw => out.push_str("# %% [raw]\n"),
        }
        out.push_str(cell.source.trim_end_matches('\n'));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_percent_cells_with_markdown() {
        let text = "# %%\nvalue = 42\nvalue\n\n# %% [markdown]\n# demo\n\n# %%\nprint('hi')\n";
        let cells = parse_percent(text);
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[0].kind, CellKind::Code);
        assert!(cells[0].source.contains("value = 42"));
        assert_eq!(cells[1].kind, CellKind::Markdown);
        assert_eq!(cells[1].source, "# demo");
        assert_eq!(cells[2].kind, CellKind::Code);
    }

    #[test]
    fn roundtrips_and_skips_empty_cells() {
        let text = "# %%\na = 1\n\n# %%\n\n# %% [markdown]\n# title\n";
        let cells = parse_percent(text);
        assert_eq!(cells.len(), 2);
        let again = parse_percent(&serialize_percent(&cells));
        assert_eq!(cells, again);
    }

    #[test]
    fn content_before_first_marker_is_a_cell() {
        let cells = parse_percent("import os\n\n# %%\nprint(os.name)\n");
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].source, "import os");
    }
}
