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
                        let rows = html_table_rows(&html);
                        if !rows.is_empty() {
                            for row in rows {
                                lines.push(format!("[table] {row}"));
                            }
                        } else {
                            let stripped = strip_html(&html);
                            if !stripped.is_empty() {
                                lines.push(format!("[html] {}", stripped));
                            }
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
/// 把简单 `<table>` 转成对齐行文本（`a | b`）；不是表格返回空。
fn html_table_rows(html: &str) -> Vec<String> {
    let lower = html.to_lowercase();
    if !lower.contains("<table") {
        return Vec::new();
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut rest = html;
    while let Some(tr_start) = rest.to_lowercase().find("<tr") {
        let after = &rest[tr_start..];
        let Some(tr_end) = after.to_lowercase().find("</tr>") else {
            break;
        };
        let row_html = &after[..tr_end];
        let mut cells = Vec::new();
        let mut cell_rest = row_html;
        loop {
            let lower_cell = cell_rest.to_lowercase();
            let Some(cell_start) = lower_cell.find("<td").or_else(|| lower_cell.find("<th")) else {
                break;
            };
            let after_cell = &cell_rest[cell_start..];
            let Some(open_end) = after_cell.find('>') else { break };
            let content = &after_cell[open_end + 1..];
            let lower_content = content.to_lowercase();
            let close = lower_content.find("</td>").or_else(|| lower_content.find("</th>"));
            let Some(close) = close else { break };
            cells.push(strip_html(&content[..close]));
            cell_rest = &content[close + 5..];
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        rest = &after[tr_end + 5..];
    }
    if rows.is_empty() {
        return Vec::new();
    }
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0usize; columns];
    for row in &rows {
        for (index, cell) in row.iter().enumerate() {
            widths[index] = widths[index].max(display_width(cell));
        }
    }
    rows.into_iter()
        .map(|row| {
            let mut line = String::new();
            for (index, cell) in row.iter().enumerate() {
                line.push_str(cell);
                if index + 1 < row.len() {
                    let pad = widths[index].saturating_sub(display_width(cell));
                    line.extend(std::iter::repeat(' ').take(pad));
                    line.push_str(" | ");
                }
            }
            line.trim_end().to_string()
        })
        .collect()
}

/// 终端显示宽度：CJK/全角字符按 2 列计算。
fn display_width(text: &str) -> usize {
    text.chars()
        .map(|ch| if is_wide(ch) { 2 } else { 1 })
        .sum()
}

fn is_wide(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
    )
}

/// 从 ipynb 提取白名单 PNG（base64 解码，单张上限 8MB）。
pub fn safe_images(text: &str) -> Vec<Vec<u8>> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut images = Vec::new();
    let Some(cells) = root.get("cells").and_then(Value::as_array) else {
        return images;
    };
    for cell in cells {
        let Some(outputs) = cell.get("outputs").and_then(Value::as_array) else {
            continue;
        };
        for output in outputs {
            let Some(data) = output.get("data") else { continue };
            if let Some(raw) = data.get("image/png").and_then(Value::as_str) {
                if let Some(bytes) = base64_decode(raw) {
                    if bytes.len() <= 8 * 1024 * 1024 {
                        images.push(bytes);
                    }
                }
            }
        }
    }
    images
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut values = Vec::new();
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        values.push(value);
    }
    if values.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(values.len() * 3 / 4);
    for chunk in values.chunks(4) {
        let mut buffer = 0u32;
        for (index, value) in chunk.iter().enumerate() {
            buffer |= (*value as u32) << (18 - index * 6);
        }
        out.push((buffer >> 16) as u8);
        if chunk.len() > 2 {
            out.push((buffer >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(buffer as u8);
        }
    }
    Some(out)
}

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

/// 把 PNG 解码成字符缩略图（灰度），用于面板内嵌展示小图。最多 `max_w`×`max_h`。
pub fn thumbnail_lines(bytes: &[u8], max_w: usize, max_h: usize) -> Vec<String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let Ok(mut reader) = decoder.read_info() else {
        return vec!["[image: 无法解码 PNG]".to_string()];
    };
    let mut buffer = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let Ok(frame) = reader.next_frame(&mut buffer) else {
        return vec!["[image: 无法解码 PNG]".to_string()];
    };
    let width = frame.width as usize;
    let height = frame.height as usize;
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let channels = match frame.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => 3,
    };
    let cols = max_w.min(width).max(1);
    let rows = max_h.min(height).max(1);
    let ramp = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
    let mut lines = Vec::with_capacity(rows);
    for row in 0..rows {
        let y = row * height / rows;
        let mut line = String::with_capacity(cols);
        for col in 0..cols {
            let x = col * width / cols;
            let offset = (y * width + x) * channels;
            let luminance = if channels >= 3 {
                (buffer[offset] as u32 * 30
                    + buffer[offset + 1] as u32 * 59
                    + buffer[offset + 2] as u32 * 11)
                    / 100
            } else {
                buffer[offset] as u32
            };
            let index = ((luminance as usize * (ramp.len() - 1)) / 255).min(ramp.len() - 1);
            line.push(ramp[index]);
        }
        lines.push(line.trim_end().to_string());
    }
    lines
}

/// 把 PNG 解码成最大 `max_w`×`max_h` 的 RGB 像素（用于面板内嵌预览）。
pub fn inline_image(bytes: &[u8], max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let frame = reader.next_frame(&mut buffer).ok()?;
    let width = frame.width as usize;
    let height = frame.height as usize;
    if width == 0 || height == 0 {
        return None;
    }
    let channels = match frame.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => 3,
    };
    let out_w = max_w.max(1).min(width as u32);
    let out_h = max_h.max(1).min(height as u32);
    let mut pixels = Vec::with_capacity((out_w * out_h) as usize);
    for row in 0..out_h as usize {
        let y0 = row * height / out_h as usize;
        let y1 = (((row + 1) * height + out_h as usize - 1) / out_h as usize)
            .max(y0 + 1)
            .min(height);
        for col in 0..out_w as usize {
            let x0 = col * width / out_w as usize;
            let x1 = (((col + 1) * width + out_w as usize - 1) / out_w as usize)
                .max(x0 + 1)
                .min(width);
            let mut sum = [0u32; 3];
            let mut count = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let offset = (y * width + x) * channels;
                    if channels >= 3 {
                        sum[0] += buffer[offset] as u32;
                        sum[1] += buffer[offset + 1] as u32;
                        sum[2] += buffer[offset + 2] as u32;
                    } else {
                        let value = buffer[offset] as u32;
                        sum[0] += value;
                        sum[1] += value;
                        sum[2] += value;
                    }
                    count += 1;
                }
            }
            let count = count.max(1);
            pixels.push([
                (sum[0] / count) as u8,
                (sum[1] / count) as u8,
                (sum[2] / count) as u8,
            ]);
        }
    }
    Some((out_w, out_h, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_pads_cjk_display_width() {
        let text = r#"{
            "nbformat": 4, "nbformat_minor": 5, "metadata": {},
            "cells": [{"cell_type": "code", "metadata": {}, "source": "",
                "outputs": [{"output_type": "display_data", "data": {
                    "text/html": "<table><tr><td>中文</td><td>b</td></tr><tr><td>x</td><td>yy</td></tr></table>"
                }}]}]
        }"#;
        let lines = safe_outputs(text);
        assert!(lines.iter().any(|line| line == "[table] 中文 | b"), "{lines:?}");
        assert!(lines.iter().any(|line| line == "[table] x    | yy"), "{lines:?}");
    }

    #[test]
    fn thumbnail_decodes_png() {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(std::io::Cursor::new(&mut bytes), 4, 2);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&[0, 64, 128, 255, 255, 128, 64, 0])
                .unwrap();
        }
        let lines = thumbnail_lines(&bytes, 4, 2);
        assert_eq!(lines.len(), 2);
        assert!(!lines[0].is_empty() && !lines[1].is_empty());
        let (width, height, pixels) = inline_image(&bytes, 4, 2).unwrap();
        assert_eq!((width, height), (4, 2));
        assert_eq!(pixels.len(), 8);
        assert_eq!(pixels[0], [0, 0, 0]);
        assert_eq!(pixels[3], [255, 255, 255]);
        // 2×1 平均降采样：左上块 (0+64+255+128)/4 ≈ 112。
        let (width, height, avg) = inline_image(&bytes, 2, 1).unwrap();
        assert_eq!((width, height), (2, 1));
        assert!(avg[0][0].abs_diff(112) <= 1, "{avg:?}");
    }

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
        assert!(lines.iter().any(|line| line == "[table] x"));
        assert_eq!(safe_images(text), vec![vec![0u8, 0, 0]]);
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
