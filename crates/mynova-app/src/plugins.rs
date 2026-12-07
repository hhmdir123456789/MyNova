//! WASM 插件：从 `.mynova/plugins/*.wasm` 发现并运行，仍复用沙箱的燃料/内存/能力边界。

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub path: PathBuf,
    pub permissions: Vec<String>,
}

fn manifest_path(wasm: &Path) -> PathBuf {
    let stem = wasm
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("plugin");
    wasm.with_file_name(format!("{stem}.plugin.json"))
}

fn permissions_for(wasm: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(manifest_path(wasm)) else {
        return vec!["log".to_string()];
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    value["permissions"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub fn plugin_dir(root: &Path) -> PathBuf {
    root.join(".mynova").join("plugins")
}

pub fn scan(root: &Path) -> Vec<Plugin> {
    let mut plugins = Vec::new();
    let Ok(entries) = std::fs::read_dir(plugin_dir(root)) else {
        return plugins;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("wasm") {
            continue;
        }
        if let Some(name) = path.file_stem().and_then(|value| value.to_str()) {
            plugins.push(Plugin {
                name: name.to_string(),
                permissions: permissions_for(&path),
                path,
            });
        }
    }
    plugins.sort_by(|left, right| left.name.cmp(&right.name));
    plugins
}

#[derive(Clone, Debug)]
pub struct PluginRun {
    pub value: i32,
    pub logs: Vec<String>,
    pub fuel_used: u64,
}

/// 依次尝试 `on_load` / `run`；两者都没有时返回明确错误。
pub fn run(path: &Path) -> anyhow::Result<PluginRun> {
    let permissions = permissions_for(path);
    if let Some(bad) = permissions
        .iter()
        .find(|permission| !matches!(permission.as_str(), "log" | "read_file" | "stage_write"))
    {
        anyhow::bail!("插件声明了不允许的权限: {bad}");
    }
    let bytes = std::fs::read(path)
        .map_err(|err| anyhow::anyhow!("读取插件 {} 失败: {err}", path.display()))?;
    if bytes.len() > 8 * 1024 * 1024 {
        anyhow::bail!("插件超过 8 MiB 上限");
    }
    let sandbox = mynova_wasm::Sandbox::new()?;
    let mut last_error = None;
    for function in ["on_load", "run"] {
        match sandbox.run_wasm(&bytes, function, &[]) {
            Ok(outcome) => {
                return Ok(PluginRun {
                    value: outcome.value,
                    logs: outcome.logs,
                    fuel_used: outcome.fuel_used,
                })
            }
            Err(err) => last_error = Some(format!("{function}: {err:#}")),
        }
    }
    anyhow::bail!(
        "插件没有可运行的导出 on_load/run（{}）",
        last_error.unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_wasm_files_only() {
        let root = std::env::temp_dir().join(format!(
            "mynova-plugins-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(plugin_dir(&root)).unwrap();
        std::fs::write(plugin_dir(&root).join("a.wasm"), b"x").unwrap();
        std::fs::write(plugin_dir(&root).join("b.txt"), b"x").unwrap();
        let plugins = scan(&root);
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].name, "a");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn runs_on_load_export() {
        let path = std::env::temp_dir().join(format!(
            "mynova-plugin-ok-{}.wasm",
            std::process::id()
        ));
        let wasm = wat::parse_str(
            r#"(module
                (import "mynova" "log" (func $log (param i32 i32)))
                (memory (export "memory") 1)
                (data (i32.const 0) "hi")
                (func (export "on_load") (result i32)
                    (call $log (i32.const 0) (i32.const 2))
                    (i32.const 42)))"#,
        )
        .unwrap();
        std::fs::write(&path, wasm).unwrap();
        let run = run(&path).unwrap();
        assert_eq!(run.value, 42);
        assert_eq!(run.logs, vec!["hi"]);
        assert!(run.fuel_used > 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_disallowed_permissions() {
        let dir = std::env::temp_dir().join(format!("mynova-plugin-perm-{}", std::process::id()));
        std::fs::create_dir_all(plugin_dir(&dir)).unwrap();
        let wasm = plugin_dir(&dir).join("bad.wasm");
        std::fs::write(&wasm, b"x").unwrap();
        std::fs::write(
            plugin_dir(&dir).join("bad.plugin.json"),
            br#"{"permissions":["network"]}"#,
        )
        .unwrap();
        let error = run(&wasm).unwrap_err().to_string();
        assert!(error.contains("不允许的权限"), "actual: {error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_wasm_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "mynova-plugin-bad-{}.wasm",
            std::process::id()
        ));
        std::fs::write(&path, b"not wasm").unwrap();
        let error = run(&path).unwrap_err().to_string();
        assert!(error.contains("插件没有可运行"), "actual: {error}");
        let _ = std::fs::remove_file(&path);
    }
}
