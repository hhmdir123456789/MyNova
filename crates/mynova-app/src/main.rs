#![recursion_limit = "256"]
//! MyNova 应用入口

mod agent_diff;

#[cfg(test)]
mod diff_tests;
mod backup;
mod envdetect;
mod feedback;
mod update;
mod plugins;
mod llm;
mod appgen;
mod explorer;
mod fileio;
#[allow(dead_code)] // 进程层已测试；UI 接入在下一批
mod git;
mod gui;
mod refactor;
mod redact;
mod runner;
mod run;
mod scheme;
mod settings;
mod syntax;
mod treesitter_hl;

// LSP / 终端已迁到独立 crate；用 crate 根别名保持 `crate::lsp::*` / `crate::pty::*` 路径不变。
pub use mynova_lsp as lsp;
pub use mynova_terminal::{ansi, pty};

use std::sync::Arc;

use anyhow::{Context, Result};
use gui::GuiApp;
use mynova_gpu::{save_png, Frame, Renderer};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

fn snapshot_ui_path() -> Option<std::path::PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--snapshot-ui") {
        args.get(2).map(std::path::PathBuf::from)
    } else {
        None
    }
}

struct MyApp {
    app: Option<GuiApp>,
    selfcheck: Option<(bool, String)>,
    session: Option<settings::Session>,
}

impl MyApp {
    fn create(event_loop: &ActiveEventLoop) -> Result<GuiApp> {
        let snapshot_ui = snapshot_ui_path();
        let session = settings::load();
        let size = if snapshot_ui.is_some() {
            LogicalSize::new(1200.0, 800.0)
        } else {
            session
                .window_size()
                .map(|(width, height)| LogicalSize::new(width, height))
                .unwrap_or_else(|| preferred_window_size(event_loop))
        };
        let attributes = Window::default_attributes()
            .with_title("MyNova 编辑器")
            .with_inner_size(size)
            .with_visible(snapshot_ui.is_none())
            .with_position(
                session
                    .window_position()
                    .map(|(x, y)| LogicalPosition::new(x, y))
                    .unwrap_or(LogicalPosition::new(60.0, 30.0)),
            )
            .with_min_inner_size(LogicalSize::new(640.0, 400.0));

        let step = std::time::Instant::now();
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .context("创建窗口失败")?,
        );
        let renderer = if snapshot_ui.is_some() {
            pollster::block_on(Renderer::new_headless(1200, 800))?
        } else {
            pollster::block_on(Renderer::new(window.clone()))?
        };
        if std::env::var_os("MYNOVA_DEBUG_START").is_some() {
            eprintln!("BOOT renderer ready +{:?}", step.elapsed());
        }
        let app = GuiApp::new(window, renderer);
        if std::env::var_os("MYNOVA_DEBUG_START").is_some() {
            eprintln!("BOOT gui app ready +{:?}", step.elapsed());
        }
        app.update_title();
        Ok(app)
    }

    fn open_cli_file(app: &mut GuiApp) {
        for path in std::env::args_os().skip(1) {
            let path = std::path::PathBuf::from(path);
            if path.is_dir() {
                app.open_folder(path);
            } else if let Err(err) = app.open_path(path) {
                eprintln!("打开文件失败: {err:#}");
            }
        }
    }
}

impl ApplicationHandler for MyApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_some() {
            return;
        }
        match Self::create(event_loop) {
            Ok(mut app) => {
                if let Some(path) = snapshot_ui_path() {
                    let fixture = std::env::current_dir()
                        .unwrap_or_default()
                        .join("tools/e2e/fixtures/debug_demo.py");
                    let _ = app.open_path(fixture);
                    match app.snapshot_to(&path) {
                        Ok(()) => eprintln!("snapshot-ui written: {}", path.display()),
                        Err(err) => eprintln!("snapshot-ui failed: {err:#}"),
                    }
                    event_loop.exit();
                    return;
                }
                if let Some((ok, distro)) = &self.selfcheck {
                    app.set_selfcheck(*ok, distro);
                }
                if let Some(session) = &self.session {
                    app.apply_session(session);
                    if std::env::args_os().len() == 1 {
                        for path in session.tabs.clone() {
                            if path.exists() {
                                let _ = app.open_path(path);
                            }
                        }
                    }
                }
                let backups = backup::list();
                if !backups.is_empty() {
                    eprintln!("发现 {} 个崩溃备份，可在 {} 手动恢复", backups.len(), backup::dir().display());
                }
                Self::open_cli_file(&mut app);
                if backup::crashed() {
                    app.prompt_restore();
                }
                backup::begin_session();
                app.request_redraw();
                self.app = Some(app);
            }
            Err(err) => {
                eprintln!("启动失败: {err:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(app) = self.app.as_mut() else {
            return;
        };

        match event {
            WindowEvent::DroppedFile(path) => {
                if app.open_dropped_file(path) {
                    app.request_redraw();
                }
            }
            WindowEvent::CloseRequested => {
                if app.request_close() {
                    backup::end_session();
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                app.on_window_resized(size);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                app.on_scale_changed();
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                app.set_modifiers(modifiers.state());
            }
            WindowEvent::Ime(ime) => {
                if app.on_ime(ime) {
                    app.ensure_cursor_visible();
                    app.request_redraw();
                }
                app.refresh_modified_state();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && app.handle_key_event(event) {
                    app.ensure_cursor_visible();
                    app.request_redraw();
                }
                // 编辑/撤销后按"保存时的文本"重算 `*`。
                app.refresh_modified_state();
                if app.take_exit_request() {
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32, position.y as f32);
                app.cursor_pos = (x, y);
                app.on_mouse_move(x, y);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = app.cursor_pos;
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) => {
                        if app.on_mouse_down(x, y) {
                            app.request_redraw();
                        }
                    }
                    (MouseButton::Left, ElementState::Released) => {
                        app.on_mouse_up();
                    }
                    (MouseButton::Right, ElementState::Pressed) => {
                        if app.on_mouse_right_down(x, y) {
                            app.request_redraw();
                        }
                    }
                    _ => {}
                }
                // 菜单/右键菜单里的剪切、粘贴也走鼠标路径。
                app.refresh_modified_state();
                if app.take_exit_request() {
                    event_loop.exit();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
                    eprintln!("WHEEL {:?}", delta);
                }
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                };
                app.on_mouse_wheel(lines);
            }
            WindowEvent::RedrawRequested => {
                if let Err(err) = app.render() {
                    eprintln!("渲染错误: {err:#}");
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        // 调试会话：只用 WaitUntil 周期唤醒并主动 poll，**不能**每轮 request_redraw，
        // 否则事件循环会以帧率空转（实测一秒刷 40+ 帧 STATE）。
        let debug_waiting = app.debug_waiting();
        if debug_waiting {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(160),
            ));
            app.poll_debug_events();
        }
        if app.panel_running()
            || app.lsp_awaiting()
            || app.lsp_starting()
            || app.completion_pending()
            || app.completion_auto_pending()
            || app.terminal_running()
            || app.find_pending()
            || app.notebook_watching()
            || app.preview_pending()
        {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(160),
            ));
            app.window.request_redraw();
        } else if !debug_waiting {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(app) = &mut self.app {
            if let Some(client) = &app.lsp.client {
                client.shutdown();
            }
            app.stop_notebook_ipc();
            app.save_session();
        }
    }
}

fn preferred_window_size(event_loop: &ActiveEventLoop) -> LogicalSize<f32> {
    // 调试/自动化时可用 MYNOVA_WINDOW=900x600 指定逻辑尺寸。
    if let Ok(value) = std::env::var("MYNOVA_WINDOW") {
        let mut parts = value.split('x');
        if let (Some(w), Some(h)) = (parts.next(), parts.next()) {
            if let (Ok(w), Ok(h)) = (w.trim().parse::<f32>(), h.trim().parse::<f32>()) {
                if w > 200.0 && h > 150.0 {
                    return LogicalSize::new(w, h);
                }
            }
        }
    }
    // 高分屏上 1200×800 逻辑像素会被放大到超出屏幕；按显示器逻辑尺寸取 90%/85%。
    if let Some(monitor) = event_loop.primary_monitor() {
        let logical = monitor.size().to_logical::<f32>(monitor.scale_factor());
        let width = (logical.width * 0.85).clamp(800.0, 1400.0);
        let height = (logical.height * 0.72).clamp(520.0, 800.0);
        return LogicalSize::new(width, height);
    }
    LogicalSize::new(1200.0, 800.0)
}

/// 启动自检：WSL 发行版是否可用（top 依赖它）。最多等 300ms，超时按不可用处理，避免拖慢首帧。
fn check_wsl_top() -> (bool, String) {
    let distro = std::env::var("MYNOVA_WSL_DISTRO").unwrap_or_else(|_| "Alpine".to_string());
    let mut child = match std::process::Command::new("wsl")
        .args(["-d", &distro, "--", "true"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return (false, distro),
    };
    for _ in 0..3 {
        match child.try_wait() {
            Ok(Some(status)) => return (status.success(), distro),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    (false, distro)
}

fn snapshot_frame() -> Frame {
    use mynova_gpu::{LineItem, PanelLine, PanelView, SidebarRow, SidebarView, Span};
    let mut lines = Vec::new();
    let code = [
        ("def greet(name):", vec![("def ", [200, 120, 255]), ("greet", [120, 200, 255]), ("(name):", [220, 220, 220])]),
        ("    message = f\"hello {name}\"", vec![("    message = ", [220, 220, 220]), ("f\"hello {name}\"", [150, 220, 140])]),
        ("    return message", vec![("    return ", [200, 120, 255]), ("message", [220, 220, 220])]),
        ("", vec![]),
        ("print(greet(\"MyNova\"))", vec![("print", [120, 200, 255]), ("(greet(\"MyNova\"))", [220, 220, 220])]),
    ];
    for (index, (_, spans)) in code.iter().enumerate() {
        lines.push(LineItem {
            number: index + 1,
            start_char: 0,
            spans: spans.iter().map(|(text, color)| Span::new(*text, *color)).collect(),
            hint: None,
        });
    }
    Frame {
        bg: [18, 20, 24],
        fg: [220, 222, 228],
        gutter_bg: [24, 27, 33],
        selection_bg: [45, 60, 80],
        line_highlight: [30, 35, 44],
        cursor_color: [240, 200, 100],
        status_bg: [30, 34, 42],
        status_fg: [200, 205, 215],
        top_bar_bg: [34, 38, 46],
        top_bar_fg: [220, 222, 228],
        top_bar: "MyNova headless snapshot".to_string(),
        tabs: vec!["demo.py".to_string(), "README.md".to_string()],
        breadcrumbs: vec!["demo.py".to_string(), "def greet".to_string()],
        active_tab: Some(0),
        tab_active_bg: [45, 52, 64],
        sidebar: Some(SidebarView {
            title: "项目".to_string(),
            rows: vec![
                SidebarRow { label: "demo.py".to_string(), depth: 0, color: [120, 200, 255] },
                SidebarRow { label: "README.md".to_string(), depth: 0, color: [200, 200, 200] },
                SidebarRow { label: ".mynova".to_string(), depth: 0, color: [180, 160, 120] },
            ],
            selected: Some(0),
            bg: [24, 27, 33],
            fg: [220, 222, 228],
            selected_bg: [45, 60, 80],
        }),
        sidebar_width: 220.0,
        panel: Some(PanelView {
            title: "输出 · MyNova".to_string(),
            lines: vec![
                PanelLine { text: "启动: 无窗口离屏快照".to_string(), color: [150, 200, 160] },
                PanelLine { text: "wgpu: headless adapter".to_string(), color: [200, 200, 200] },
            ],
            bg: [22, 25, 31],
            title_fg: [200, 205, 215],
        }),
        status: "demo.py  (Python · UTF-8 · LF)   |   行 5，列 22   |   0 字符   |   LSP mock".to_string(),
        total_lines: 5,
        lines,
        cursor: Some(0),
        ..Default::default()
    }
}

fn run_snapshot_from_args() -> Option<Result<()>> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--snapshot") {
        return None;
    }
    let Some(path) = args.get(2).map(std::path::PathBuf::from) else {
        return Some(Err(anyhow::anyhow!("用法: mynova-app --snapshot out.png")));
    };
    let result = (|| -> Result<()> {
        let width = 1200u32;
        let height = 800u32;
        let mut renderer = pollster::block_on(Renderer::new_headless(width, height))?;
        renderer.wait_for_cjk(std::time::Duration::from_secs(2));
        let frame = snapshot_frame();
        let pixels = renderer.render_offscreen(&frame, width, height)?;
        save_png(&path, &pixels, width, height)?;
        eprintln!("snapshot written: {} ({}x{})", path.display(), width, height);
        Ok(())
    })();
    Some(result)
}

fn run_verify_from_args() -> Option<Result<()>> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--verify-sha256") {
        return None;
    }
    let (Some(path), Some(expected)) = (args.get(2), args.get(3)) else {
        return Some(Err(anyhow::anyhow!(
            "用法: mynova-app --verify-sha256 <file> <sha256>"
        )));
    };
    Some(
        crate::update::verify_sha256(std::path::Path::new(path), expected)
            .map(|()| println!("SHA-256 OK: {path}"))
            .map_err(anyhow::Error::msg),
    )
}

fn run_manifest_from_args() -> Option<Result<()>> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--verify-manifest") => Some((|| -> Result<()> {
            let (Some(path), Some(sig_path)) = (args.get(2), args.get(3)) else {
                anyhow::bail!("用法: mynova-app --verify-manifest <manifest> <signature.hex>");
            };
            let payload = std::fs::read(path)?;
            let sig = std::fs::read_to_string(sig_path)?;
            crate::update::verify_manifest(&payload, sig.trim()).map_err(anyhow::Error::msg)?;
            println!("manifest signature OK: {path}");
            Ok(())
        })()),
        Some("--sign-manifest") => Some((|| -> Result<()> {
            let (Some(path), Some(private)) = (args.get(2), args.get(3)) else {
                anyhow::bail!("用法: mynova-app --sign-manifest <manifest> <private-key-hex>");
            };
            let payload = std::fs::read(path)?;
            let sig = crate::update::sign_manifest(&payload, private).map_err(anyhow::Error::msg)?;
            println!("{sig}");
            Ok(())
        })()),
        _ => None,
    }
}

fn install_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        let dir = std::env::current_dir()
            .unwrap_or_default()
            .join(".mynova");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("crash.log"))
        {
            use std::io::Write;
            let _ = writeln!(
                file,
                "[{}] {}\nbacktrace: {}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_secs())
                    .unwrap_or(0),
                info,
                std::backtrace::Backtrace::force_capture()
            );
        }
        eprintln!("MyNova panic: {info}");
    }));
}

fn main() -> Result<()> {
    install_crash_hook();
    if let Some(result) = run_manifest_from_args() {
        return result;
    }
    if let Some(result) = run_verify_from_args() {
        return result;
    }
    if let Some(result) = run_snapshot_from_args() {
        return result;
    }
    let boot = std::time::Instant::now();
    let debug_start = std::env::var_os("MYNOVA_DEBUG_START").is_some();
    if debug_start {
        eprintln!("BOOT main start");
    }
    println!("🚀 MyNova 编辑器启动...");
    let skip_selfcheck = std::env::var_os("MYNOVA_SKIP_SELFCHECK").is_some();
    let (wsl_ok, wsl_distro) = if skip_selfcheck {
        eprintln!("🧪 自检: 已跳过 (MYNOVA_SKIP_SELFCHECK)");
        (false, std::env::var("MYNOVA_WSL_DISTRO").unwrap_or_else(|_| "Alpine".to_string()))
    } else {
        check_wsl_top()
    };
    if wsl_ok {
        eprintln!("🧪 自检: WSL {wsl_distro} 可用（终端里可用 wsl -d {wsl_distro} -- top）");
    } else {
        eprintln!(
            "🧪 自检: WSL {wsl_distro} 不可用（top 需要先运行 scripts/import-wsl-alpine.ps1）"
        );
    }
    println!("💡 快捷键:");
    println!("  Ctrl+N 新建  Ctrl+O 打开  Ctrl+S 保存");
    println!("  Ctrl+Z 撤销  Ctrl+Shift+Z / Ctrl+Y 重做");
    println!("  Ctrl+C 复制  Ctrl+V 粘贴  Ctrl+X 剪切  Ctrl+A 全选");
    println!("  Ctrl+F 查找  Ctrl+G 下一个  Ctrl+D 删除行  Ctrl+T 主题");
    println!("  Ctrl+H 查找替换（Tab 切字段，Ctrl+Enter 确认全部）");

    if debug_start {
        eprintln!("BOOT selfcheck done +{:?}", boot.elapsed());
    }
    let event_loop = EventLoop::new().context("创建事件循环失败")?;
    if debug_start {
        eprintln!("BOOT event_loop created +{:?}", boot.elapsed());
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        std::env::set_var("MYNOVA_BOOT_MS", epoch.to_string());
    }
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = MyApp {
        app: None,
        selfcheck: Some((wsl_ok, wsl_distro.clone())),
        session: Some(settings::load()),
    };
    event_loop.run_app(&mut app).context("事件循环异常退出")?;
    Ok(())
}
