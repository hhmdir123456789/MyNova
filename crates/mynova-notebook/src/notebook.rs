//! Jupyter Notebook（nbformat 4）文档模型：解析、校验、回写。
//!
//! 数据契约（按数据工程规则）：只接受 `nbformat == 4`；`cells` 必须是数组；
//! 每个 cell 的 `cell_type` 必须是 code/markdown/raw 之一，否则报出下标，
//! 绝不静默丢弃；`source` 同时支持字符串和行数组（Jupyter 两种都写）。

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

/// 支持的主版本号。
pub const SUPPORTED_NBFORMAT: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Code,
    Markdown,
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub kind: CellKind,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notebook {
    pub cells: Vec<Cell>,
}

impl Notebook {
    /// 解析 `.ipynb` 文本；结构不合法时给出明确错误（含 cell 下标）。
    pub fn parse(text: &str) -> Result<Self> {
        let root: Value = serde_json::from_str(text).context("Notebook 不是合法 JSON")?;
        let major = root.get("nbformat").and_then(Value::as_u64).unwrap_or(0);
        if major != SUPPORTED_NBFORMAT {
            bail!("只支持 nbformat {SUPPORTED_NBFORMAT}，文件是 {major}");
        }
        let cells = root
            .get("cells")
            .and_then(Value::as_array)
            .context("Notebook 缺少 cells 数组")?;
        let mut parsed = Vec::with_capacity(cells.len());
        for (index, cell) in cells.iter().enumerate() {
            let kind = match cell.get("cell_type").and_then(Value::as_str) {
                Some("code") => CellKind::Code,
                Some("markdown") => CellKind::Markdown,
                Some("raw") => CellKind::Raw,
                other => bail!("第 {index} 个 cell 的 cell_type 不支持：{other:?}"),
            };
            let source = match cell.get("source") {
                Some(Value::String(text)) => text.clone(),
                Some(Value::Array(lines)) => lines
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(""),
                Some(_) => bail!("第 {index} 个 cell 的 source 既不是字符串也不是数组"),
                None => String::new(),
            };
            parsed.push(Cell { kind, source });
        }
        Ok(Self { cells: parsed })
    }

    /// 只读代码单元（执行顺序 = 文档顺序）。
    pub fn code_cells(&self) -> impl Iterator<Item = &Cell> {
        self.cells.iter().filter(|cell| cell.kind == CellKind::Code)
    }

    /// 回写成 nbformat 4.5 的最小合法 JSON（用于另存/往返测试）。
    pub fn to_json(&self) -> Result<String> {
        let cells: Vec<Value> = self
            .cells
            .iter()
            .map(|cell| {
                let kind = match cell.kind {
                    CellKind::Code => "code",
                    CellKind::Markdown => "markdown",
                    CellKind::Raw => "raw",
                };
                let mut cell_json = json!({
                    "cell_type": kind,
                    "metadata": {},
                    "source": cell.source,
                });
                if cell.kind == CellKind::Code {
                    cell_json["outputs"] = json!([]);
                    cell_json["execution_count"] = Value::Null;
                }
                cell_json
            })
            .collect();
        let root = json!({
            "nbformat": SUPPORTED_NBFORMAT,
            "nbformat_minor": 5,
            "metadata": {},
            "cells": cells,
        });
        Ok(serde_json::to_string_pretty(&root)?)
    }
}

/// 内置演示 notebook：markdown 标题 + 两个代码单元（第二个依赖第一个的变量）。
pub const DEMO_NOTEBOOK: &str = r##"{
  "nbformat": 4,
  "nbformat_minor": 5,
  "metadata": {},
  "cells": [
    {"cell_type": "markdown", "metadata": {}, "source": "# MyNova Notebook demo"},
    {"cell_type": "code", "metadata": {}, "source": "x = 21", "outputs": [], "execution_count": null},
    {"cell_type": "code", "metadata": {}, "source": "print('hello notebook')\nx * 2", "outputs": [], "execution_count": null}
  ]
}"##;

/// 从 `.ipynb` 提取可安全展示的输出文本（白名单 MIME；图片只给占位符，不执行 HTML/JS）。
pub fn safe_outputs(text: &str) -> Vec<String> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    let Some(cells) = root.get("cells").and_then(Value::as_array) else {
        return lines;
    };
    for cell in cells {
        let Some(outputs) = cell.get("outputs").and_then(Value::as_array) else {
            continue;
        };
        for output in outputs {
            match output.get("output_type").and_then(Value::as_str) {
                Some("stream") => {
                    if let Some(text) = value_text(output.get("text")) {
                        lines.push(text.trim_end().to_string());
                    }
                }
                Some("error") => {
                    let ename = output.get("ename").and_then(Value::as_str).unwrap_or("Error");
                    let evalue = output.get("evalue").and_then(Value::as_str).unwrap_or("");
                    lines.push(format!("error: {ename}: {evalue}"));
                }
                Some("execute_result") | Some("display_data") => {
                    let Some(data) = output.get("data") else { continue };
                    if let Some(text) = value_text(data.get("text/plain")) {
                        lines.push(text.trim_end().to_string());
                    } else if let Some(text) = value_text(data.get("text/markdown")) {
                        lines.push(text.trim_end().to_string());
                    } else if let Some(image) = data.get("image/png").and_then(Value::as_str) {
                        lines.push(format!("[image/png: {} bytes]", image.len() * 3 / 4));
                    } else if let Some(html) = value_text(data.get("text/html")) {
                        let stripped = strip_html(&html);
                        if !stripped.is_empty() {
                            lines.push(format!("[html] {}", stripped));
                        }
                    }
                    for key in data.as_object().map(|map| map.keys()).into_iter().flatten() {
                        if key.contains("javascript") {
                            lines.push("[omitted: script output]".to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    lines
}

fn value_text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Array(items) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(""),
        ),
        _ => None,
    }
}

/// 极简 HTML 去标签（不做实体解码之外的任何解释，避免富输出执行）。
fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_outputs_whitelist_and_strips_scripts() {
        let text = r#"{
            "nbformat": 4, "nbformat_minor": 5, "metadata": {},
            "cells": [{
                "cell_type": "code", "metadata": {}, "source": "",
                "outputs": [
                    {"output_type": "execute_result", "data": {"text/plain": "42"}},
                    {"output_type": "display_data", "data": {"image/png": "AAAA"}},
                    {"output_type": "display_data", "data": {"text/html": "<table><tr><td>x</td></tr></table>"}},
                    {"output_type": "display_data", "data": {"application/javascript": "alert(1)"}}
                ]
            }]
        }"#;
        let lines = safe_outputs(text);
        assert!(lines.iter().any(|line| line == "42"));
        assert!(lines.iter().any(|line| line.starts_with("[image/png:")));
        assert!(lines.iter().any(|line| line.starts_with("[html] x")));
        assert!(lines.iter().any(|line| line.contains("script output")));
        assert!(!lines.iter().any(|line| line.contains("alert(1)")));
    }

    #[test]
    fn drops_outputs_and_rich_types_on_import() {
        let text = r#"{
            "nbformat": 4, "nbformat_minor": 5, "metadata": {},
            "cells": [{
                "cell_type": "code", "metadata": {}, "source": "1 + 1", "execution_count": 1,
                "outputs": [
                    {"output_type": "display_data", "data": {"application/javascript": "alert(1)", "text/html": "<script>x</script>"}},
                    {"output_type": "weird-unknown", "payload": "x"}
                ]
            }]
        }"#;
        let notebook = Notebook::parse(text).unwrap();
        assert_eq!(notebook.cells.len(), 1);
        let exported = notebook.to_json().unwrap();
        assert!(!exported.contains("application/javascript"));
        assert!(!exported.contains("<script>"));
        assert!(!exported.contains("weird-unknown"));
    }

    #[test]
    fn to_json_roundtrips_parsed_cells() {
        let notebook = Notebook::parse(DEMO_NOTEBOOK).unwrap();
        let text = notebook.to_json().unwrap();
        let again = Notebook::parse(&text).unwrap();
        assert_eq!(again, notebook);
    }

    #[test]
    fn parses_demo_notebook() {
        let notebook = Notebook::parse(DEMO_NOTEBOOK).unwrap();
        assert_eq!(notebook.cells.len(), 3);
        assert_eq!(notebook.cells[0].kind, CellKind::Markdown);
        assert_eq!(notebook.code_cells().count(), 2);
        let code: Vec<&str> = notebook.code_cells().map(|cell| cell.source.as_str()).collect();
        assert_eq!(code, vec!["x = 21", "print('hello notebook')\nx * 2"]);
    }

    #[test]
    fn parses_array_sources_and_reports_bad_cell_index() {
        let text = r##"{"nbformat": 4, "cells": [
            {"cell_type": "code", "source": ["a = 1\n", "b = 2\n"]}
        ]}"##;
        let notebook = Notebook::parse(text).unwrap();
        assert_eq!(notebook.cells[0].source, "a = 1\nb = 2\n");

        let bad = r##"{"nbformat": 4, "cells": [
            {"cell_type": "code", "source": "x=1"},
            {"cell_type": "widget", "source": "x"}
        ]}"##;
        let error = Notebook::parse(bad).unwrap_err().to_string();
        assert!(error.contains("第 1 个"), "实际错误: {error}");
    }

    #[test]
    fn rejects_wrong_version_and_missing_cells() {
        let wrong = r##"{"nbformat": 3, "cells": []}"##;
        assert!(Notebook::parse(wrong)
            .unwrap_err()
            .to_string()
            .contains("nbformat 4"));
        let missing = r##"{"nbformat": 4}"##;
        assert!(Notebook::parse(missing)
            .unwrap_err()
            .to_string()
            .contains("cells"));
    }

    #[test]
    fn roundtrips_through_to_json() {
        let notebook = Notebook::parse(DEMO_NOTEBOOK).unwrap();
        let json = notebook.to_json().unwrap();
        let again = Notebook::parse(&json).unwrap();
        assert_eq!(notebook, again);
    }
}
