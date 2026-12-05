//! DAP 响应里的变量 / 调用栈解析（纯函数，方便单测）。

use serde_json::Value;

/// 调用栈的一帧。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugFrame {
    /// DAP 帧 id（`scopes` 请求要用）。
    pub id: i64,
    pub name: String,
    pub path: Option<String>,
    pub line: usize,
}

impl DebugFrame {
    /// `file.py:12`（没有路径时用名字）。
    pub fn location(&self) -> String {
        let file = self
            .path
            .as_deref()
            .and_then(|path| std::path::Path::new(path).file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| self.name.clone());
        format!("{file}:{}", self.line)
    }
}

/// 一个 DAP Variable 对象 → 面板里的一行。
pub fn format_variable(variable: &Value) -> String {
    let name = variable
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let value = variable
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or("");
    match variable.get("type").and_then(Value::as_str) {
        Some(kind) if !kind.is_empty() => format!("{name} = {value}  ({kind})"),
        _ => format!("{name} = {value}"),
    }
}

pub fn format_variables(variables: &[Value]) -> Vec<String> {
    variables.iter().map(format_variable).collect()
}

/// `stackTrace` 响应的 body（`{"stackFrames": [...]}`）→ 帧列表。
pub fn parse_stack_frames(body: &Value) -> Vec<DebugFrame> {
    body.get("stackFrames")
        .and_then(Value::as_array)
        .map(|frames| {
            frames
                .iter()
                .map(|frame| DebugFrame {
                    id: frame.get("id").and_then(Value::as_i64).unwrap_or(0),
                    name: frame
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("?")
                        .to_string(),
                    path: frame
                        .get("source")
                        .and_then(|source| source.get("path"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    line: frame.get("line").and_then(Value::as_u64).unwrap_or(0) as usize,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `variables` 响应的 body（`{"variables": [...]}`）→ 变量对象列表。
pub fn parse_variables(body: &Value) -> Vec<Value> {
    body.get("variables")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// 第一个 `scopes` 的 `variablesReference`（用于拉 Local 变量）。
pub fn first_scope_reference(body: &Value) -> Option<i64> {
    body.get("scopes")
        .and_then(Value::as_array)
        .and_then(|scopes| scopes.first())
        .and_then(|scope| scope.get("variablesReference"))
        .and_then(Value::as_i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn variable_line_includes_name_value_and_type() {
        let variable = json!({"name": "x", "value": "42", "type": "int"});
        assert_eq!(format_variable(&variable), "x = 42  (int)");
        let without_type = json!({"name": "s", "value": "'hi'"});
        assert_eq!(format_variable(&without_type), "s = 'hi'");
        let empty = json!({});
        assert_eq!(format_variable(&empty), "? = ");
    }

    #[test]
    fn stack_frames_parse_path_and_line() {
        let body = json!({
            "stackFrames": [
                {"id": 1, "name": "compute", "source": {"path": "C:/tmp/demo.py", "name": "demo.py"}, "line": 2, "column": 5},
                {"id": 2, "name": "<module>", "source": {"path": "C:/tmp/demo.py"}, "line": 6}
            ]
        });
        let frames = parse_stack_frames(&body);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].id, 1);
        assert_eq!(frames[0].name, "compute");
        assert_eq!(frames[0].line, 2);
        assert_eq!(frames[0].location(), "demo.py:2");
        assert_eq!(frames[1].location(), "demo.py:6");
    }

    #[test]
    fn missing_fields_degrade_gracefully() {
        assert!(parse_stack_frames(&json!({})).is_empty());
        assert!(parse_variables(&json!({})).is_empty());
        assert_eq!(first_scope_reference(&json!({})), None);
        let body = json!({"scopes": [{"name": "Locals", "variablesReference": 7}]});
        assert_eq!(first_scope_reference(&body), Some(7));
    }

    #[test]
    fn variables_parse_and_format_in_order() {
        let body = json!({"variables": [
            {"name": "a", "value": "1", "type": "int"},
            {"name": "b", "value": "2"}
        ]});
        let variables = parse_variables(&body);
        assert_eq!(format_variables(&variables), vec!["a = 1  (int)", "b = 2"]);
    }
}
