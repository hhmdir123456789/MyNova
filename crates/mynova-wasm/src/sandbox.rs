//! WASM 沙箱：Wasmtime 引擎 + 燃料上限 + 默认拒绝的能力边界。
//!
//! 设计边界（按 WebAssembly 工程规则）：
//! - **能力默认拒绝**：不链接 WASI，插件没有文件、网络、环境变量；只暴露
//!   [`host::LOG_MODULE`] 的 `log` 一个宿主函数。
//! - **有界执行**：每次运行消耗固定燃料（[`DEFAULT_FUEL`]），死循环会以 trap 结束。
//! - **边界最小化**：参数只支持 i32、返回值最多一个 i32，不做复杂对象编组。

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use wasmtime::{Caller, Config, Engine, Func, Instance, Module, Store, Val, ValType};

use crate::host::{
    SandboxState, LOG_MODULE, LOG_NAME, MAX_LOG_BYTES, MAX_READ_BYTES, MAX_STAGE_BYTES,
    READ_NAME, STAGE_NAME,
};

/// 每次运行的燃料上限（约数百万条指令；死循环会耗尽并 trap）。
pub const DEFAULT_FUEL: u64 = 1_000_000;
/// 最多支持的参数个数（防止调用方拼出超长参数表）。
pub const MAX_ARGS: usize = 8;

/// 一次运行的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOutcome {
    /// 导出函数的返回值；无返回值时为 0。
    pub value: i32,
    /// 插件通过 `mynova.log` 输出的日志（按写入顺序）。
    pub logs: Vec<String>,
    pub fuel_used: u64,
    pub fuel_limit: u64,
    pub memory_bytes: usize,
    pub staged: Vec<(String, usize)>,
}

impl fmt::Display for RunOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.value)
    }
}

pub struct Sandbox {
    engine: Engine,
}

impl Sandbox {
    /// 建立引擎：开启燃料计量，关闭组件模型（当前只跑 core wasm）。
    pub fn new() -> Result<Self> {
        let mut config = Config::new();
        config.consume_fuel(true);
        config.wasm_component_model(false);
        let engine = Engine::new(&config).context("初始化 Wasmtime 引擎失败")?;
        Ok(Self { engine })
    }

    /// 编译并运行一段 WAT（文本格式），返回导出函数的结果与日志。
    pub fn run_wat(&self, wat: &str, function: &str, args: &[i32]) -> Result<RunOutcome> {
        let module = Module::new(&self.engine, wat).context("WAT 编译失败")?;
        self.run_module(&module, function, args)
    }

    /// 运行一个已加载的模块；每次运行使用独立的 Store 与燃料预算。
    pub fn run_wat_in_root(
        &self,
        wat: &str,
        function: &str,
        args: &[i32],
        root: &std::path::Path,
    ) -> Result<RunOutcome> {
        let module = Module::new(&self.engine, wat)?;
        self.run_module_in_root(&module, function, args, Some(root))
    }

    /// 运行一个预编译的 `.wasm` 字节流（插件加载用）。
    pub fn run_wasm(&self, bytes: &[u8], function: &str, args: &[i32]) -> Result<RunOutcome> {
        let module = Module::new(&self.engine, bytes).context("WASM 编译失败")?;
        self.run_module(&module, function, args)
    }

    pub fn run_module(&self, module: &Module, function: &str, args: &[i32]) -> Result<RunOutcome> {
        self.run_module_in_root(module, function, args, None)
    }

    pub fn run_module_in_root(
        &self,
        module: &Module,
        function: &str,
        args: &[i32],
        root: Option<&std::path::Path>,
    ) -> Result<RunOutcome> {
        if args.len() > MAX_ARGS {
            bail!("最多支持 {MAX_ARGS} 个参数，传了 {}", args.len());
        }
        // 能力边界：除 `mynova.log` 之外的任何 import 一律拒绝（WASI/文件/网络都没有）。
        let mut _needs_log = false;
        let mut needs_read = false;
        let mut needs_stage = false;
        for import in module.imports() {
            if import.module() == LOG_MODULE && import.name() == LOG_NAME {
                _needs_log = true;
            } else if import.module() == LOG_MODULE
                && import.name() == READ_NAME
                && root.is_some()
            {
                needs_read = true;
            } else if import.module() == LOG_MODULE
                && import.name() == STAGE_NAME
                && root.is_some()
            {
                needs_stage = true;
            } else {
                bail!(
                    "链接失败：不支持的 import {}.{}（沙箱只提供 {LOG_MODULE}.{LOG_NAME}，有项目根时额外提供 read_file/stage_write；没有 WASI）",
                    import.module(),
                    import.name()
                );
            }
        }
        let mut state = SandboxState::default();
        state.root = root.map(|path| path.to_path_buf());
        let mut store = Store::new(&self.engine, state);
        store.set_fuel(DEFAULT_FUEL).context("设置燃料失败")?;
        store.limiter(|state| &mut state.limits);

        let log = Func::wrap(
            &mut store,
            |mut caller: Caller<'_, SandboxState>, ptr: i32, len: i32| {
                let Some(memory) = caller
                    .get_export("memory")
                    .and_then(|export| export.into_memory())
                else {
                    return;
                };
                let Ok(start) = usize::try_from(ptr) else {
                    return;
                };
                let Ok(len) = usize::try_from(len) else {
                    return;
                };
                if len > MAX_LOG_BYTES {
                    return;
                }
                let Some(end) = start.checked_add(len) else {
                    return;
                };
                let data = memory.data(&caller);
                if end > data.len() {
                    return;
                }
                let text = String::from_utf8_lossy(&data[start..end]).to_string();
                caller.data_mut().logs.push(text);
            },
        );

        let read = Func::wrap(
            &mut store,
            |mut caller: Caller<'_, SandboxState>, path_ptr: i32, path_len: i32, buf: i32, cap: i32| -> i32 {
                let Some(root) = caller.data().root.clone() else {
                    return -1;
                };
                let Some(path) = guest_string(&mut caller, path_ptr, path_len) else {
                    return -1;
                };
                let Some(target) = read_target(&root, &path) else {
                    return -1;
                };
                let Ok(data) = std::fs::read(&target) else {
                    return -1;
                };
                if data.len() > cap as usize || data.len() > MAX_READ_BYTES {
                    return -1;
                }
                let Some(memory) = caller
                    .get_export("memory")
                    .and_then(|export| export.into_memory())
                else {
                    return -1;
                };
                if memory.write(&mut caller, buf as usize, &data).is_err() {
                    return -1;
                }
                data.len() as i32
            },
        );
        let stage = Func::wrap(
            &mut store,
            |mut caller: Caller<'_, SandboxState>, path_ptr: i32, path_len: i32, data_ptr: i32, data_len: i32| -> i32 {
                let Some(root) = caller.data().root.clone() else {
                    return -1;
                };
                let Some(path) = guest_string(&mut caller, path_ptr, path_len) else {
                    return -1;
                };
                let Some(data) = guest_bytes(&mut caller, data_ptr, data_len) else {
                    return -1;
                };
                if data.len() > MAX_STAGE_BYTES {
                    return -1;
                }
                let Some(target) = stage_target(&root, &path) else {
                    return -1;
                };
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::write(&target, &data).is_err() {
                    return -1;
                }
                caller.data_mut().staged.push((path, data.len()));
                1
            },
        );

        let mut imports: Vec<wasmtime::Extern> = Vec::new();
        for import in module.imports() {
            let export = if import.module() == LOG_MODULE && import.name() == LOG_NAME {
                log.into()
            } else if import.module() == LOG_MODULE && import.name() == READ_NAME && needs_read {
                read.into()
            } else if import.module() == LOG_MODULE && import.name() == STAGE_NAME && needs_stage {
                stage.into()
            } else {
                bail!("链接失败：不支持的 import {}.{}", import.module(), import.name());
            };
            imports.push(export);
        }
        let instance = Instance::new(&mut store, module, &imports)
            .context("链接失败：沙箱只提供 mynova.log，没有 WASI（文件/网络/环境变量一律拒绝）")?;
        let func = instance
            .get_func(&mut store, function)
            .ok_or_else(|| anyhow!("模块没有导出函数 {function}"))?;
        let ty = func.ty(&store);
        if !ty.params().all(|kind| matches!(kind, ValType::I32)) {
            bail!("只支持 i32 参数（边界最小化）");
        }
        if !ty.results().all(|kind| matches!(kind, ValType::I32)) || ty.results().len() > 1 {
            bail!("只支持 0 或 1 个 i32 返回值（边界最小化）");
        }
        let params: Vec<Val> = args.iter().map(|value| Val::I32(*value)).collect();
        if params.len() != ty.params().len() {
            bail!(
                "{function} 需要 {} 个参数，传了 {}",
                ty.params().len(),
                params.len()
            );
        }
        let mut results = vec![Val::I32(0); ty.results().len()];
        func.call(&mut store, &params, &mut results)
            .context("WAT 执行失败（死循环会耗尽燃料并 trap）")?;
        let value = match results.first() {
            Some(Val::I32(value)) => *value,
            Some(_) => bail!("返回值不是 i32"),
            None => 0,
        };
        let remaining = store.get_fuel().unwrap_or(0);
        let memory_bytes = instance
            .get_memory(&mut store, "memory")
            .map(|memory| memory.data_size(&store))
            .unwrap_or(0);
        Ok(RunOutcome {
            value,
            logs: store.data().logs.clone(),
            fuel_used: DEFAULT_FUEL.saturating_sub(remaining),
            fuel_limit: DEFAULT_FUEL,
            memory_bytes,
            staged: store.data().staged.clone(),
        })
    }
}

/// GUI 里「WASM 沙箱」命令运行的示例模块：先 log 一段文本，再 `add(40, 2)`。
fn guest_bytes(caller: &mut Caller<'_, SandboxState>, ptr: i32, len: i32) -> Option<Vec<u8>> {
    let memory = caller
        .get_export("memory")
        .and_then(|export| export.into_memory())?;
    let start = usize::try_from(ptr).ok()?;
    let len = usize::try_from(len).ok()?;
    let end = start.checked_add(len)?;
    let data = memory.data(caller);
    if end > data.len() {
        return None;
    }
    Some(data[start..end].to_vec())
}

fn guest_string(caller: &mut Caller<'_, SandboxState>, ptr: i32, len: i32) -> Option<String> {
    let bytes = guest_bytes(caller, ptr, len)?;
    String::from_utf8(bytes).ok()
}

fn safe_relative(path: &str) -> bool {
    use std::path::Component;
    if path.trim().is_empty() {
        return false;
    }
    if path.contains(':') {
        return false;
    }
    let path = Path::new(path);
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

fn read_target(root: &Path, relative: &str) -> Option<PathBuf> {
    if !safe_relative(relative) {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let target = root.join(relative).canonicalize().ok()?;
    if target.starts_with(&root) {
        Some(target)
    } else {
        None
    }
}

fn stage_target(root: &Path, relative: &str) -> Option<PathBuf> {
    if !safe_relative(relative) {
        return None;
    }
    let name = relative.replace(['/', '\\'], "__");
    Some(root.join(".mynova").join("agent").join("staging").join(name))
}

/// GUI 里「WASM 沙箱」命令运行的示例模块：先 log 一段文本，再 `add(40, 2)`。
pub const DEMO_WAT: &str = r#"
(module
  (import "mynova" "log" (func $log (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "hello from wasm")
  (func $add (export "add") (param i32 i32) (result i32)
    local.get 0
    local.get 1
    i32.add)
  (func (export "demo") (result i32)
    i32.const 0
    i32.const 15
    call $log
    i32.const 40
    i32.const 2
    call $add))
"#;

/// 沙箱自带的边界测试模块：只有 import 没有实现时链接必须失败。
pub const WASI_IMPORT_WAT: &str = r#"
(module
  (import "wasi_snapshot_preview1" "fd_write"
    (func (param i32 i32 i32 i32) (result i32))))
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox() -> Sandbox {
        Sandbox::new().expect("创建沙箱")
    }

    #[test]
    fn runs_simple_add() {
        let wat = r#"
            (module
              (func (export "add") (param i32 i32) (result i32)
                local.get 0
                local.get 1
                i32.add))
        "#;
        let outcome = sandbox().run_wat(wat, "add", &[40, 2]).unwrap();
        assert_eq!(outcome.value, 42);
        assert!(outcome.logs.is_empty());
    }

    #[test]
    fn captures_host_log_and_return_value() {
        let outcome = sandbox().run_wat(DEMO_WAT, "demo", &[]).unwrap();
        assert_eq!(outcome.value, 42);
        assert_eq!(outcome.logs, vec!["hello from wasm"]);
    }

    #[test]
    fn infinite_loop_runs_out_of_fuel() {
        let wat = r#"
            (module
              (func (export "spin") (loop br 0)))
        "#;
        let error = sandbox().run_wat(wat, "spin", &[]).unwrap_err().to_string();
        assert!(error.contains("WAT 执行失败"), "实际错误: {error}");
    }

    #[test]
    fn missing_export_is_a_clear_error() {
        let wat = "(module (func (export \"add\") (param i32 i32) (result i32) local.get 0))";
        let error = sandbox()
            .run_wat(wat, "missing", &[1, 2])
            .unwrap_err()
            .to_string();
        assert!(error.contains("没有导出函数 missing"), "实际错误: {error}");
    }

    #[test]
    fn wasi_imports_are_refused() {
        let error = sandbox()
            .run_wat(WASI_IMPORT_WAT, "fd_write", &[0, 0, 0, 0])
            .unwrap_err()
            .to_string();
        assert!(error.contains("链接失败"), "实际错误: {error}");
    }

    #[test]
    fn wasm_trap_is_reported() {
        let wat = "(module (func (export \"boom\") unreachable))";
        let error = sandbox().run_wat(wat, "boom", &[]).unwrap_err().to_string();
        assert!(error.contains("WAT 执行失败"), "实际错误: {error}");
    }

    #[test]
    fn oversized_log_is_dropped_without_panic() {
        let wat = r#"
            (module
              (import "mynova" "log" (func $log (param i32 i32)))
              (memory (export "memory") 1)
              (func (export "run") (result i32)
                i32.const 0
                i32.const 999999
                call $log
                i32.const 1))
        "#;
        let outcome = sandbox().run_wat(wat, "run", &[]).unwrap();
        assert_eq!(outcome.value, 1);
        assert!(outcome.logs.is_empty());
    }

    #[test]
    fn reports_fuel_and_memory_usage() {
        let wat = r#"
            (module
              (memory (export "memory") 1)
              (func (export "add") (param i32 i32) (result i32)
                local.get 0
                local.get 1
                i32.add))
        "#;
        let outcome = sandbox().run_wat(wat, "add", &[40, 2]).unwrap();
        assert!(outcome.fuel_used > 0);
        assert_eq!(outcome.fuel_limit, DEFAULT_FUEL);
        assert!(outcome.memory_bytes >= 65536);
    }

    #[test]
    fn memory_growth_is_limited() {
        let wat = r#"
            (module
              (memory (export "memory") 1)
              (func (export "grow") (result i32)
                i32.const 4096
                memory.grow))
        "#;
        let outcome = sandbox().run_wat(wat, "grow", &[]).unwrap();
        assert_eq!(outcome.value, -1);
    }

    fn temp_root() -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mynova-wasm-fs-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stage_write_only_touches_staging() {
        let root = temp_root();
        let wat = r#"
            (module
              (import "mynova" "stage_write" (func $stage (param i32 i32 i32 i32) (result i32)))
              (memory (export "memory") 1)
              (data (i32.const 0) "out.txt")
              (data (i32.const 16) "hello")
              (func (export "run") (result i32)
                (call $stage (i32.const 0) (i32.const 7) (i32.const 16) (i32.const 5))))
        "#;
        let outcome = sandbox()
            .run_wat_in_root(wat, "run", &[], &root)
            .unwrap();
        assert_eq!(outcome.value, 1);
        assert_eq!(outcome.staged, vec![("out.txt".to_string(), 5)]);
        assert!(!root.join("out.txt").exists());
        assert_eq!(
            std::fs::read_to_string(root.join(".mynova/agent/staging/out.txt")).unwrap(),
            "hello"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_file_is_jailed_to_root() {
        let root = temp_root();
        std::fs::write(root.join("a.txt"), "hello").unwrap();
        let wat = r#"
            (module
              (import "mynova" "read_file" (func $read (param i32 i32 i32 i32) (result i32)))
              (memory (export "memory") 1)
              (data (i32.const 0) "a.txt")
              (func (export "run") (result i32)
                (call $read (i32.const 0) (i32.const 5) (i32.const 64) (i32.const 100))))
        "#;
        let outcome = sandbox()
            .run_wat_in_root(wat, "run", &[], &root)
            .unwrap();
        assert_eq!(outcome.value, 5);

        let escape = r#"
            (module
              (import "mynova" "read_file" (func $read (param i32 i32 i32 i32) (result i32)))
              (memory (export "memory") 1)
              (data (i32.const 0) "../a.txt")
              (func (export "run") (result i32)
                (call $read (i32.const 0) (i32.const 8) (i32.const 64) (i32.const 100))))
        "#;
        let outcome = sandbox()
            .run_wat_in_root(escape, "run", &[], &root)
            .unwrap();
        assert_eq!(outcome.value, -1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
