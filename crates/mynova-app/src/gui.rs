//! GUI 应用主模块 —— 编辑器窗口与按键处理

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use mynova_core::{Editor, Theme};
use mynova_gpu::{menu_label_rects,
    modal_geometry, CompletionView, ContextMenuView, Frame, HScrollbar, LineItem, ModalView,
    ActivityBarView, RightPanelView, RightRailView, MenuBarView, RIGHT_PANEL_WIDTH, RIGHT_RAIL_WIDTH, RIGHT_PANEL_LINES_TOP, RIGHT_PANEL_LINE_H, PanelLine, ACTIVITY_BAR_WIDTH, PanelView, Renderer, SidebarRow, SidebarView, Span, TerminalView, PANEL_HEIGHT, PANEL_LINE_HEIGHT,
    PANEL_TITLE_HEIGHT, SIDEBAR_ROWS_TOP,
    STATUS_BAR_HEIGHT, TAB_START_X, TAB_WIDTH, TOP_BAR_HEIGHT, EDITOR_TOP, TREE_ROW_HEIGHT,
};
use rfd::FileDialog;

use crate::explorer::{self, SearchHit, TreeEntry};
use crate::lsp::{self, LspClient};
use crate::runner::{self, LineKind, OutputLine};
use crate::syntax::{self, TokenKind};
use winit::{
    event::{ElementState, Ime, KeyEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::Window,
};

const TEXT_FILTERS: &[&str] = &[
    "txt", "rs", "py", "js", "html", "css", "json", "toml", "md",
];

const CONTEXT_ITEMS: [&str; 4] = ["复制", "剪切", "粘贴", "全选"];
const SIDEBAR_MENU_ITEMS: [&str; 5] = ["新建文件", "新建文件夹", "重命名", "删除", "刷新"];

/// 非活动标签的快照。
///
/// 不变量：`tabs[active].editor` 为 `None`（活动文档的 Editor 在 `GuiApp.editor` 里），
/// 其余标签必须持有 `Some(editor)`。切换标签时整体搬移 Editor，
/// 因此撤销历史、光标、滚动位置都随文档保留。
pub struct TabState {
    pub name: String,
    pub path: Option<std::path::PathBuf>,
    pub editor: Option<Editor>,
    pub modified: bool,
    /// 该标签"上次保存/打开时"的文本快照，用于把 `*` 精确回退到保存点。
    pub saved: Option<String>,
    pub pinned: bool,
}

pub struct Sidebar {
    pub root: Option<PathBuf>,
    pub expanded: HashSet<PathBuf>,
    pub entries: Vec<TreeEntry>,
    pub selected: Option<usize>,
    pub visible: bool,
    pub search_mode: bool,
    pub search_query: String,
    pub search_hits: Vec<SearchHit>,
    pub search_selected: usize,
}

impl Sidebar {
    fn new() -> Self {
        Self {
            root: None,
            expanded: HashSet::new(),
            entries: Vec::new(),
            selected: None,
            visible: false,
            search_mode: false,
            search_query: String::new(),
            search_hits: Vec::new(),
            search_selected: 0,
        }
    }
}

pub struct BottomPanel {
    pub visible: bool,
    pub title: String,
    pub output: Arc<Mutex<Vec<OutputLine>>>,
    pub done: Arc<AtomicBool>,
    pub running: bool,
}

impl BottomPanel {
    fn new() -> Self {
        Self {
            visible: false,
            title: String::from("输出"),
            output: Arc::new(Mutex::new(Vec::new())),
            done: Arc::new(AtomicBool::new(true)),
            running: false,
        }
    }
}

pub struct CompletionState {
    pub items: Vec<lsp::CompletionItem>,
    pub selected: usize,
}

pub struct LspState {
    pub status: String,
    pub client: Option<Arc<LspClient>>,
    pub receiver: Option<Receiver<Result<Arc<LspClient>, String>>>,
    pub last_opened: Option<PathBuf>,
    pub last_synced: String,
    pub show_diagnostics: bool,
    pub last_diag_version: i64,
    pub awaiting_diagnostics: bool,
    pub root: Option<PathBuf>,
}

impl LspState {
    fn new() -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let python = crate::envdetect::active(&root);
        Self {
            status: "LSP 启动中…".to_string(),
            client: None,
            receiver: Some(lsp::start_default_with_python(root.clone(), python)),
            last_opened: None,
            last_synced: String::new(),
            show_diagnostics: false,
            last_diag_version: 0,
            awaiting_diagnostics: false,
            root: Some(root),
        }
    }
}

pub struct TerminalState {
    pub active: bool,
    pub focused: bool,
    pub input: String,
    pub history: Arc<Mutex<Vec<OutputLine>>>,
    pub done: Arc<AtomicBool>,
    pub running: bool,
    pub pty: Option<crate::pty::PtyTerminal>,
    pub scroll_back: usize,
    pub sel_anchor: Option<(usize, usize)>,
    pub selection: Option<((usize, usize), (usize, usize))>,
    pub dragging: bool,
    pub mouse_button: u8,
}

impl TerminalState {
    fn new() -> Self {
        Self {
            active: false,
            focused: false,
            input: String::new(),
            history: Arc::new(Mutex::new(Vec::new())),
            done: Arc::new(AtomicBool::new(true)),
            running: false,
            pty: None,
            scroll_back: 0,
            sel_anchor: None,
            selection: None,
            dragging: false,
            mouse_button: 0,
        }
    }
}

pub struct AgentDiffView {
    pub proposal_id: String,
    pub path: String,
    pub diff: crate::agent_diff::LineDiff,
    pub selected: usize,
    pub base_sha256: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn diff_lock_owner(root: &std::path::Path, relative: &str) -> Option<String> {
    let text = std::fs::read_to_string(
        root.join(".mynova").join("agent").join("locks.json"),
    )
    .ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    value["locks"].as_array()?.iter().find_map(|item| {
        let path = item["path"].as_str()?;
        let expires = item["expires_at"].as_u64().unwrap_or(0);
        if path == relative && expires > now {
            item["owner"].as_str().map(str::to_string)
        } else {
            None
        }
    })
}

fn backup_diff_file(root: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    let relative = target.strip_prefix(root).unwrap_or(target);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let backup = root
        .join(".mynova")
        .join("diff")
        .join(secs.to_string())
        .join(relative);
    if let Some(parent) = backup.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(target, backup)?;
    Ok(())
}

fn audit_diff_apply(root: &std::path::Path, path: &str, accepted: usize, total: usize) {
    let dir = root.join(".mynova");
    let _ = std::fs::create_dir_all(&dir);
    let line = serde_json::json!({
        "event": "agent_diff_apply",
        "path": path,
        "accepted": accepted,
        "total": total,
        "at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    });
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.log"))
    {
        use std::io::Write;
        let _ = writeln!(file, "{line}");
    }
}

pub struct AgentProposal {
    pub id: String,
    pub path: String,
    pub content: String,
    pub reason: String,
    pub base_sha256: String,
}

pub struct ContextMenuState {
    pub x: f32,
    pub y: f32,
    pub selected: usize,
}

pub struct TermCache {
    version: u64,
    offset: usize,
    rows: std::sync::Arc<[Vec<(String, [u8; 3], Option<[u8; 3]>)>]>,
    caret: Option<(usize, usize)>,
    start_abs: usize,
    bg: [u8; 3],
}

pub enum AcceptanceEvent {
    Line(runner::LineKind, String),
    Finished { scheme_id: String, outcomes: Vec<(String, i32)> },
}

pub struct PaletteState {
    pub query: String,
    pub selected: usize,
}

/// 调试会话的 UI 状态（DAP）。
#[derive(Clone, Debug)]
pub struct DebugSnapshot {
    pub seq: usize,
    pub line: usize,
    pub file: String,
    pub variables: Vec<String>,
    pub exception: bool,
    pub status: String,
}
pub struct DebugUi {
    pub client: Option<mynova_debug::DapClient>,
    pub breakpoints: mynova_debug::Breakpoints,
    pub active: bool,
    pub status: String,
    pub frames: Vec<mynova_debug::DebugFrame>,
    pub variables: Vec<String>,
    pub output: Vec<String>,
    /// 调试线程（DAP threads 请求）。
    pub threads: Vec<(i64, String)>,
    /// 当前选中的线程 id 与列表下标。
    pub thread_id: Option<i64>,
    pub thread_selected: usize,
    pub snapshots: Vec<DebugSnapshot>,
    pub timeline: bool,
    pub snapshot_selected: usize,
}

impl DebugUi {
    fn new() -> Self {
        Self {
            client: None,
            breakpoints: mynova_debug::Breakpoints::new(),
            active: false,
            status: "调试未启动".to_string(),
            frames: Vec::new(),
            variables: Vec::new(),
            output: Vec::new(),
            threads: Vec::new(),
            thread_id: None,
            thread_selected: 0,
            snapshots: Vec::new(),
            timeline: false,
            snapshot_selected: 0,
        }
    }
}

/// 右侧 Content 工具窗当前展示的内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentMode {
    Info,
    Outline,
    Search,
}

impl ContentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ContentMode::Info => "info",
            ContentMode::Outline => "outline",
            ContentMode::Search => "search",
        }
    }
}

pub struct GuiApp {
    pub window: Arc<Window>,
    pub renderer: Renderer,
    pub editor: Editor,
    pub theme: Theme,
    custom_theme_loaded: bool,
    custom_syntax: [Option<[u8; 3]>; 7],
    inlay_hints: bool,
    pub is_modified: bool,
    /// 当前编辑器"上次保存/打开时"的文本；用于撤销回保存点时清掉 `*`。
    pub saved_text: Option<String>,
    pub status_message: String,
    pub status_timer: u32,
    pub clipboard: String,
    pub modifiers: ModifiersState,
    pub tabs: Vec<TabState>,
    ts_spans: Vec<Vec<(usize, usize, TokenKind)>>,
    ts_text: String,
    pub active: usize,
    pub cursor_pos: (f32, f32),
    pub sidebar: Sidebar,
    /// 项目搜索的内容缓存（跨查询复用，mtime 失效）。
    pub search_index: explorer::SearchIndex,
    pub panel: BottomPanel,
    pub problems_panel: bool,
    pub agent_panel: bool,
    pub agent_proposals: Vec<AgentProposal>,
    pub agent_diff: Option<AgentDiffView>,
    pub agent_diff_side: bool,
    pub agent_registry: Vec<(String, String, String, String)>,
    pub python_envs: Vec<crate::envdetect::PythonEnv>,
    pub python_env_index: usize,
    pub update_latest: Option<String>,
    pub update_rx: Option<std::sync::mpsc::Receiver<Option<String>>>,
    pub agent_selected: usize,
    pub lsp: LspState,
    pub debug: DebugUi,
    /// WASM 沙箱面板内容（`None` 表示没跑过）。
    pub wasm_lines: Option<Vec<String>>,
    pub wasm_value: Option<i32>,
    pub wasm_logs: Vec<String>,
    pub plugin_rx: Option<Receiver<Result<crate::plugins::PluginRun, String>>>,
    pub plugin_name: String,
    pub llm_rx: Option<Receiver<Result<String, String>>>,
    /// Notebook 面板内容（`None` 表示没跑过）。
    pub notebook_lines: Option<Vec<String>>,
    pub notebook_cells: usize,
    pub notebook_outputs: Vec<String>,
    pub notebook_output_collapsed: bool,
    /// 最近一次 Notebook 源文本（用于另存为 .py / 导出 .ipynb）。
    pub notebook_source: Option<String>,
    /// 最近一次打开的 Notebook 源文件路径（用于输出 sidecar）。
    pub notebook_doc: Option<std::path::PathBuf>,
    /// 解析后的 cell 列表（cell UI 用）。
    pub notebook_cell_list: Option<Vec<mynova_notebook::Cell>>,
    /// 当前选中的 cell 下标。
    pub notebook_selected: usize,
    /// 单 cell 执行用的持久内核。
    pub notebook_kernel: Option<mynova_notebook::Kernel>,
    /// 最近一次已知的源文件 mtime（轮询外部修改，如 MCP 编辑）。
    pub notebook_doc_modified: Option<std::time::SystemTime>,
    /// 上次轮询时间（节流）。
    pub notebook_poll_at: Option<std::time::Instant>,
    /// 正在编辑器里编辑的 cell：`(源文件, cell 下标)`。
    pub notebook_edit_target: Option<(std::path::PathBuf, usize)>,
    /// 面板内嵌图片（RGB 逐像素矩形）。
    pub notebook_image: Option<mynova_gpu::PanelImage>,
    /// 首帧成功渲染后打印一次 `MYNOVA_READY`（E2E 就绪探针用）。
    pub ready_emitted: bool,
    /// sidecar 输出最近读取时间（MCP run 写回后 GUI 载入）。
    pub notebook_sidecar_at: Option<std::time::SystemTime>,
    /// 本地内核服务（MCP 可连进来复用 GUI 的持久内核）。
    pub notebook_ipc: Option<std::net::TcpListener>,
    pub notebook_ipc_port: u16,
    /// 一次性握手 token：只有拿到它的 MCP 客户端能跑 cell。
    pub notebook_ipc_token: String,
    /// SSH 面板内容（`None` 表示没跑过）。
    pub remote_lines: Option<Vec<String>>,
    pub remote_target: String,
    pub remote_connected: bool,
    pub remote_stdout: String,
    pub completion: Option<CompletionState>,
    pub hover: Option<(Vec<String>, f32, f32)>,
    quick_fixes: Option<Vec<lsp::CodeActionItem>>,
    quick_fix_selected: usize,
    hover_track: Option<(usize, std::time::Instant)>,
    hover_tried: Option<usize>,
    pub completion_rx: Option<Receiver<Vec<lsp::CompletionItem>>>,
    /// 自动补全的防抖截止时间（输入 2+ 个标识符字符后 250ms 触发）。
    pub completion_deadline: Option<std::time::Instant>,
    /// snippet 占位符区间（绝对字符位置），Tab 依次跳转。
    pub snippet_nav: Vec<(usize, usize)>,
    pub snippet_index: usize,
    pub terminal: TerminalState,
    pub terminal_sessions: Vec<TerminalState>,
    pub terminal_secondary: Option<TerminalState>,
    pub terminal_active: usize,
    pub mouse_anchor: Option<usize>,
    pub mouse_dragging: bool,
    pub drag_anchor_col: usize,
    /// Alt+拖拽的锚点 `(line, col)`；鼠标移动时按矩形选区广播到各行。
    pub alt_drag: Option<(usize, usize)>,
    pub scroll_x: f32,
    pub context_menu: Option<ContextMenuState>,
    /// 右键菜单的条目与来源（0=编辑器，1=侧栏）。
    pub context_items: Vec<String>,
    pub context_kind: u8,
    pub context_tab: Option<usize>,
    pub tab_scroll: usize,
    /// 正在拖拽的标签下标（标签拖拽重排）。
    pub tab_drag: Option<usize>,
    /// 条件断点输入：(行号, 已输入文本)。
    pub condition_input: Option<(usize, String)>,
    /// 调试求值输入与最近一次结果。
    pub eval_input: Option<String>,
    pub eval_result: Option<String>,
    /// 是否启用异常过滤器（raised）。
    pub exception_filters: bool,
    pub last_click: Option<(std::time::Instant, f32, f32)>,
    pub click_count: u8,
    pub sidebar_width: f32,
    /// 文件树侧栏是否放在右侧（false = 默认左侧）；在设置页切换并写入 settings.json。
    pub sidebar_right: bool,
    pub search_case_sensitive: bool,
    pub search_whole_word: bool,
    pub search_regex: bool,
    pub search_max_hits: usize,
    pub sidebar_drag: bool,
    pub h_scroll_drag: Option<f32>,
    pub replace_query: String,
    pub replace_focus: bool,
    pub replace_active: bool,
    pub replace_confirm: bool,
    pub confirm_selected: usize,
    pub status_suffix: String,
    pub close_confirm: bool,
    pub close_selected: usize,
    pub exit_requested: bool,
    pub preedit: String,
    pub goto_line: Option<String>,
    pub rename_symbol_input: Option<String>,
    pub extract_input: Option<String>,
    pub generate_input: Option<String>,
    pub generate_rx: Option<Receiver<Result<String, String>>>,
    pub generate_offline: bool,
    pub generate_followup: bool,
    pub last_generated_html: Option<String>,
    pub preview_rx: Option<Receiver<Result<String, String>>>,
    pub extract_range: Option<(usize, usize)>,
    pub rename_calls_old: Option<String>,
    pub rename_full: bool,
    pub pending_refactor: Option<(String, String, bool)>,
    pub rename_calls_input: Option<String>,
    pub scheme_title_input: Option<String>,
    pub scheme_goal_input: Option<String>,
    pub scheme_acceptance_input: Option<String>,
    pub find_case_sensitive: bool,
    pub find_whole_word: bool,
    pub find_regex: bool,
    pub find_pending: Option<std::time::Instant>,
    pub last_find_key: Option<(String, bool, bool, bool)>,
    pub last_find_len: usize,
    pub last_watch: std::time::Instant,
    pub external_note: String,
    pub conflict_modal: bool,
    pub conflict_selected: usize,
    pub rename_target: Option<(PathBuf, String)>,
    pub delete_target: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub format_on_save: bool,
    pub palette: Option<PaletteState>,
    pub about_modal: bool,
    pub shortcuts_modal: bool,
    pub clear_backup_confirm: bool,
    pub last_backup: std::time::Instant,
    pub bracket_cache: Option<(usize, usize, Option<(usize, usize)>)>,
    pub term_cache: Option<TermCache>,
    pub restore_prompt: Option<Vec<crate::backup::BackupEntry>>,
    pub schemes: Vec<crate::scheme::Scheme>,
    pub scheme_selected: usize,
    pub scheme_detail: bool,
    pub acceptance_rx: Option<std::sync::mpsc::Receiver<AcceptanceEvent>>,
    pub acceptance_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub acceptance_running: bool,
    pub menu_open: Option<usize>,
    pub menu_item: usize,
    pub menu_sub: bool,
    pub menu_sub_item: usize,
    pub menu_hover: Option<(usize, usize, bool)>,
    pub settings_modal: bool,
    pub settings_selected: usize,
    pub activity_active: usize,
    pub right_panel_visible: bool,
    /// 右侧 Content 工具窗当前页（文件信息 / 大纲 / 搜索结果）。
    pub content_mode: ContentMode,
    pub git_summary: Option<String>,
    pub git_commit_modal: bool,
    pub git_commit_message: String,
    pub fold_ranges: Vec<mynova_core::folding::FoldRange>,
    pub folded: std::collections::HashSet<usize>,
    pub fold_text_len: usize,
    pub show_schemes: bool,
    pub diff_lines: Option<Vec<PanelLine>>,
    pub diff_disk: Option<String>,
    pub runs: Vec<crate::run::RunRecord>,
    pub run_selected: usize,
    pub show_runs: bool,
    pub show_exports: bool,
    pub export_files: Vec<String>,
    pub run_detail: bool,
    pub hunk_segments: Option<Vec<mynova_core::DiffSegment>>,
    pub hunk_choices: Vec<bool>,
    pub hunk_index: usize,
    pub hunk_disk: Option<String>,
    pub conflict_source: Option<String>,
    pub conflict_hunks: Vec<mynova_core::ConflictHunk>,
    pub conflict_index: usize,
    pub conflict_choices: Vec<Option<mynova_core::ConflictChoice>>,
    pub show_conflicts: bool,
    pub outline_items: Vec<mynova_core::OutlineItem>,
    pub outline_selected: usize,
    pub show_outline: bool,
}

impl GuiApp {
    pub fn new(window: Arc<Window>, renderer: Renderer) -> Self {
        // 默认开启 IME（中文输入必需）；`MYNOVA_IME=0` 可关闭，
        // 便于自动化测试直接收到字符按键事件。
        let ime_disabled = std::env::var("MYNOVA_IME").map(|v| v == "0").unwrap_or(false);
        window.set_ime_allowed(!ime_disabled);

        Self {
            window,
            renderer,
            editor: Editor::new(),
            theme: Theme::default(),
            custom_theme_loaded: false,
            custom_syntax: [None; 7],
            inlay_hints: true,
            is_modified: false,
            saved_text: Some(String::new()),
            status_message: String::from("欢迎使用 MyNova 编辑器"),
            status_timer: 0,
            clipboard: String::new(),
            modifiers: ModifiersState::empty(),
            tabs: vec![TabState {
                name: String::from("未命名"),
                path: None,
                editor: None,
                modified: false,
                saved: Some(String::new()),
                pinned: false,
            }],
            active: 0,
            ts_spans: Vec::new(),
            ts_text: String::new(),
            cursor_pos: (0.0, 0.0),
            sidebar: Sidebar::new(),
            search_index: explorer::SearchIndex::new(),
            panel: BottomPanel::new(),
            problems_panel: false,
            agent_panel: false,
            agent_proposals: Vec::new(),
            agent_diff: None,
            agent_diff_side: false,
            agent_registry: Vec::new(),
            python_envs: crate::envdetect::detect(
                &std::env::current_dir().unwrap_or_default(),
            ),
            python_env_index: 0,
            update_latest: None,
            update_rx: {
                let (sender, receiver) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(crate::update::fetch_latest());
                });
                Some(receiver)
            },
            agent_selected: 0,
            lsp: LspState::new(),
            debug: DebugUi::new(),
            wasm_lines: None,
            wasm_value: None,
            wasm_logs: Vec::new(),
            plugin_rx: None,
            plugin_name: String::new(),
            llm_rx: None,
            notebook_lines: None,
            notebook_cells: 0,
            notebook_outputs: Vec::new(),
            notebook_output_collapsed: false,
            notebook_source: None,
            notebook_doc: None,
            notebook_cell_list: None,
            notebook_selected: 0,
            notebook_kernel: None,
            notebook_doc_modified: None,
            notebook_poll_at: None,
            notebook_edit_target: None,
            notebook_image: None,
            ready_emitted: false,
            notebook_sidecar_at: None,
            notebook_ipc: None,
            notebook_ipc_port: 0,
            notebook_ipc_token: String::new(),
            remote_lines: None,
            remote_target: String::new(),
            remote_connected: false,
            remote_stdout: String::new(),
            completion: None,
            hover: None,
            quick_fixes: None,
            quick_fix_selected: 0,
            hover_track: None,
            hover_tried: None,
            completion_rx: None,
            completion_deadline: None,
            snippet_nav: Vec::new(),
            snippet_index: 0,
            terminal: TerminalState::new(),
            terminal_sessions: Vec::new(),
            terminal_secondary: None,
            terminal_active: 0,
            mouse_anchor: None,
            mouse_dragging: false,
            drag_anchor_col: 0,
            alt_drag: None,
            scroll_x: 0.0,
            context_menu: None,
            context_items: Vec::new(),
            context_kind: 0,
            context_tab: None,
            tab_scroll: 0,
            tab_drag: None,
            condition_input: None,
            eval_input: None,
            eval_result: None,
            exception_filters: false,
            last_click: None,
            click_count: 0,
            sidebar_width: 230.0,
            sidebar_right: false,
            search_case_sensitive: false,
            search_whole_word: false,
            search_regex: false,
            search_max_hits: 200,
            sidebar_drag: false,
            h_scroll_drag: None,
            replace_query: String::new(),
            replace_focus: false,
            replace_active: false,
            replace_confirm: false,
            confirm_selected: 0,
            status_suffix: String::new(),
            close_confirm: false,
            close_selected: 0,
            exit_requested: false,
            preedit: String::new(),
            goto_line: None,
            rename_symbol_input: None,
            extract_input: None,
            generate_input: None,
            generate_rx: None,
            generate_offline: false,
            generate_followup: false,
            last_generated_html: None,
            preview_rx: None,
            extract_range: None,
            rename_calls_old: None,
            rename_full: false,
            pending_refactor: None,
            rename_calls_input: None,
            scheme_title_input: None,
            scheme_goal_input: None,
            scheme_acceptance_input: None,
            find_case_sensitive: true,
            find_whole_word: false,
            find_regex: false,
            find_pending: None,
            last_find_key: None,
            last_find_len: 0,
            last_watch: std::time::Instant::now(),
            external_note: String::new(),
            conflict_modal: false,
            conflict_selected: 0,
            rename_target: None,
            delete_target: None,
            recent: Vec::new(),
            format_on_save: false,
            palette: None,
            about_modal: false,
            shortcuts_modal: false,
            clear_backup_confirm: false,
            last_backup: std::time::Instant::now(),
            bracket_cache: None,
            term_cache: None,
            restore_prompt: None,
            schemes: Vec::new(),
            scheme_selected: 0,
            scheme_detail: false,
            acceptance_rx: None,
            acceptance_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            acceptance_running: false,
            menu_open: None,
            menu_item: 0,
            menu_sub: false,
            menu_sub_item: 0,
            menu_hover: None,
            settings_modal: false,
            settings_selected: 0,
            activity_active: 0,
            right_panel_visible: true,
            content_mode: ContentMode::Info,
            git_summary: None,
            git_commit_modal: false,
            git_commit_message: String::new(),
            fold_ranges: Vec::new(),
            folded: std::collections::HashSet::new(),
            fold_text_len: usize::MAX,
            show_schemes: false,
            diff_lines: None,
            diff_disk: None,
            runs: Vec::new(),
            run_selected: 0,
            show_runs: false,
            show_exports: false,
            export_files: Vec::new(),
            run_detail: false,
            hunk_segments: None,
            hunk_choices: Vec::new(),
            hunk_index: 0,
            hunk_disk: None,
            conflict_source: None,
            conflict_hunks: Vec::new(),
            conflict_index: 0,
            conflict_choices: Vec::new(),
            show_conflicts: false,
            outline_items: Vec::new(),
            outline_selected: 0,
            show_outline: false,
        }
    }

    fn refresh_schemes(&mut self) {
        self.schemes = self
            .sidebar
            .root
            .as_ref()
            .map(|root| crate::scheme::load_all(root))
            .unwrap_or_default();
        if self.scheme_selected >= self.schemes.len() {
            self.scheme_selected = self.schemes.len().saturating_sub(1);
        }
    }

    fn toggle_schemes(&mut self) {
        if self.show_schemes && self.panel.visible {
            self.show_schemes = false;
            self.panel.visible = false;
            self.window.request_redraw();
            return;
        }
        if self.sidebar.root.is_none() {
            self.show_status("先打开一个文件夹");
            return;
        }
        self.refresh_schemes();
        self.show_schemes = true;
        self.panel.visible = true;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.window.request_redraw();
    }

    fn create_scheme(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let mut scheme = crate::scheme::Scheme::new(
            format!("scheme-{}", crate::scheme::unix_now()),
            "未命名方案",
        );
        scheme.goal = "（待填写目标）".to_string();
        scheme.acceptance = vec!["cargo test --workspace".to_string()];
        match crate::scheme::save(&root, &scheme) {
            Ok(_) => {
                self.refresh_schemes();
                self.scheme_selected = 0;
                self.show_schemes = true;
                self.panel.visible = true;
                self.lsp.show_diagnostics = false;
                self.terminal.active = false;
                self.show_status("已新建方案（draft）");
                self.window.request_redraw();
            }
            Err(err) => self.show_status(&format!("保存方案失败: {err}")),
        }
    }

    fn accept_disk_version(&mut self) {
        let Some(disk) = self.diff_disk.take() else {
            return;
        };
        self.editor.set_text(&disk);
        self.is_modified = false;
        self.saved_text = Some(self.editor.rope.to_string());
        self.diff_lines = None;
        self.panel.visible = false;
        self.update_title();
        self.show_status("已接受磁盘版本（未写盘）");
        self.window.request_redraw();
    }

    fn open_outline(&mut self) {
        let items = mynova_core::outline(self.editor.rope.as_str());
        if items.is_empty() {
            self.show_status("没有可显示的大纲（def/class）");
            return;
        }
        self.outline_items = items;
        self.outline_selected = 0;
        self.show_outline = true;
        self.panel.visible = true;
        self.show_schemes = false;
        self.show_runs = false;
        self.show_conflicts = false;
        self.diff_lines = None;
        self.diff_disk = None;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.show_status("大纲：↑↓ 选择 Enter 跳转 Esc 关闭");
        self.window.request_redraw();
    }

    fn jump_outline(&mut self) {
        let Some(item) = self.outline_items.get(self.outline_selected).cloned() else {
            return;
        };
        let last_line = self.editor.rope.line_count().saturating_sub(1);
        let line = item.line.min(last_line);
        let start = self.editor.rope.line_start_of(line);
        self.editor.move_cursor_to(start + item.col);
        self.show_outline = false;
        self.panel.visible = false;
        self.ensure_cursor_visible();
        let kind = match item.kind {
            mynova_core::OutlineKind::Function => "def",
            mynova_core::OutlineKind::Class => "class",
        };
        self.show_status(&format!("跳到 {kind} {}", item.name));
        self.window.request_redraw();
    }

    fn open_conflicts(&mut self) {
        let text = self.editor.rope.as_str().to_string();
        let hunks = mynova_core::conflict_hunks(&text);
        if hunks.is_empty() {
            self.show_status("当前缓冲区没有冲突标记");
            return;
        }
        let count = hunks.len();
        self.conflict_source = Some(text);
        self.conflict_hunks = hunks;
        self.conflict_choices = vec![None; count];
        self.conflict_index = 0;
        self.show_conflicts = true;
        self.panel.visible = true;
        self.show_schemes = false;
        self.show_runs = false;
        self.diff_lines = None;
        self.diff_disk = None;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.show_status(&format!("发现 {count} 个冲突：o=ours t=theirs b=both"));
        self.window.request_redraw();
    }

    fn choose_conflict(&mut self, choice: mynova_core::ConflictChoice) {
        let Some(source) = self.conflict_source.clone() else {
            return;
        };
        if self.conflict_index >= self.conflict_choices.len() {
            return;
        }
        self.conflict_choices[self.conflict_index] = Some(choice);
        let text = mynova_core::resolve_conflicts_with(&source, &self.conflict_choices);
        self.editor.set_text(&text);
        self.is_modified = true;
        let remaining = self
            .conflict_choices
            .iter()
            .filter(|choice| choice.is_none())
            .count();
        if let Some(next) = self
            .conflict_choices
            .iter()
            .position(|choice| choice.is_none())
        {
            self.conflict_index = next;
            self.show_status(&format!("剩余 {remaining} 个冲突"));
        } else {
            self.show_conflicts = false;
            self.panel.visible = false;
            self.show_status("所有冲突已解决（未保存）");
        }
        self.window.request_redraw();
    }

    fn three_way_merge(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件还没有路径");
            return;
        };
        let base = std::fs::read_to_string(&path).ok();
        let Some(base) = base else {
            self.show_status("读取磁盘失败");
            return;
        };
        // 自动化测试/脚本可用环境变量绕过文件选择框（GUI 里仍走 FileDialog）。
        let theirs_path = match std::env::var("MYNOVA_MERGE_THEIRS") {
            Ok(custom) if !custom.trim().is_empty() => Some(PathBuf::from(custom)),
            _ => FileDialog::new().set_title("选择 theirs 文件").pick_file(),
        };
        let Some(theirs_path) = theirs_path else {
            return;
        };
        let Ok(theirs) = std::fs::read_to_string(&theirs_path) else {
            self.show_status("读取 theirs 失败");
            return;
        };
        let result = mynova_core::merge3(&base, self.editor.rope.as_str(), &theirs);
        let mut editor = Editor::new();
        editor.set_text(&result.text());
        editor.file_name = format!("{}.merged", self.editor.file_name);
        editor.file_path = None;
        self.add_tab(editor, true);
        self.show_status(&format!("三路合并完成：{} 个冲突", result.conflicts));
        self.window.request_redraw();
    }

    fn toggle_runs(&mut self) {
        if self.show_runs && self.panel.visible {
            self.show_runs = false;
            self.panel.visible = false;
            self.window.request_redraw();
            return;
        }
        if self.sidebar.root.is_none() {
            self.show_status("先打开一个文件夹");
            return;
        }
        self.runs = self
            .sidebar
            .root
            .as_ref()
            .map(|root| crate::run::load_all(root))
            .unwrap_or_default();
        eprintln!("RUNS root={:?} len={}", self.sidebar.root, self.runs.len());
        if self.run_selected >= self.runs.len() {
            self.run_selected = self.runs.len().saturating_sub(1);
        }
        self.show_runs = true;
        self.panel.visible = true;
        self.show_schemes = false;
        self.diff_lines = None;
        self.diff_disk = None;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.window.request_redraw();
    }

    /// 按指定编码重新读取当前文件（手动纠正乱码）。
    fn reload_with_encoding(&mut self, encoding: mynova_core::TextEncoding) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法切换编码");
            return;
        };
        match crate::fileio::read_file_as(&path, encoding) {
            Ok(loaded) => {
                self.editor.set_text(&loaded.text);
                self.editor.encoding = encoding;
                self.editor.line_ending = loaded.line_ending;
                self.editor.disk_modified = loaded.modified;
                self.is_modified = false;
                self.saved_text = Some(self.editor.rope.to_string());
                self.update_title();
                self.show_status(&format!(
                    "已按 {} 重新打开",
                    crate::fileio::encoding_label(encoding)
                ));
            }
            Err(err) => self.show_status(&format!("按指定编码打开失败：{err:#}")),
        }
        self.window.request_redraw();
    }

    fn format_document(&mut self) {
        let text = self.editor.rope.as_str().to_string();
        match format_text(&text) {
            Some((program, formatted)) if formatted != text => {
                self.editor.replace_all_undoable(&formatted);
                self.is_modified = true;
                self.update_title();
                self.show_status(&format!("已用 {program} 格式化（未保存，可 Ctrl+Z）"));
            }
            Some(_) => self.show_status("格式化没有变化"),
            None => self.show_status("未找到 black/ruff：python -m pip install black"),
        }
        self.window.request_redraw();
    }

    fn save_and_format(&mut self) {
        let text = self.editor.rope.as_str().to_string();
        let Some((program, formatted)) = format_text(&text) else {
            self.show_status("未找到 black/ruff：python -m pip install black");
            return;
        };
        if formatted != text {
            self.editor.replace_all_undoable(&formatted);
            self.is_modified = true;
            self.update_title();
        }
        let _ = self.save_file();
        self.show_status(&format!("已用 {program} 格式化并保存"));
        self.window.request_redraw();
    }

    fn apply_extract_function(&mut self) {
        let Some(name) = self.extract_input.take() else {
            return;
        };
        let Some((start, end)) = self.extract_range.take() else {
            return;
        };
        let name = name.trim().to_string();
        if name.is_empty() {
            self.show_status("函数名不能为空");
            return;
        }
        if !self.is_python() {
            self.show_status("提取函数目前只支持 Python");
            return;
        }
        let text = self.editor.rope.as_str().to_string();
        match crate::refactor::extract_function(&text, start, end, &name) {
            Some(updated) => {
                self.editor.replace_all_undoable(&updated);
                self.is_modified = true;
                self.update_title();
                self.show_status(&format!("已提取函数 {name}()（未保存）"));
            }
            None => self.show_status("无法提取：检查选区与函数名"),
        }
        self.window.request_redraw();
    }

    fn start_extract_function(&mut self) {
        let (start_char, end_char) = self.editor.selection.get_range();
        let (start, mut end) = if start_char == end_char {
            let line = self.editor.cursor.line;
            (line, line)
        } else {
            (
                self.editor.rope.line_at_pos(start_char),
                self.editor.rope.line_at_pos(end_char),
            )
        };
        if start_char != end_char {
            let end_col = self.editor.rope.col_at_pos(end_char);
            if end_col == 0 && end > start {
                end -= 1;
            }
        }
        self.extract_range = Some((start, end));
        self.extract_input = Some(String::new());
        self.show_status("提取函数：输入函数名，Enter 确认 / Esc 取消");
        self.window.request_redraw();
    }

    fn start_rename_ast(&mut self, full: bool) {
        self.rename_full = full;
        let line = self
            .editor
            .rope
            .lines()
            .get(self.editor.cursor.line)
            .cloned()
            .unwrap_or_default();
        let chars: Vec<char> = line.chars().collect();
        let mut start = self.editor.cursor.col.min(chars.len());
        let mut end = start;
        while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
            start -= 1;
        }
        while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
            end += 1;
        }
        let word: String = chars[start..end].iter().collect();
        if word.is_empty() {
            self.show_status("光标不在标识符上");
            return;
        }
        self.rename_calls_old = Some(word);
        self.rename_calls_input = Some(String::new());
        self.show_status("项目重命名调用：输入新函数名，Enter 确认 / Esc 取消");
        self.window.request_redraw();
    }

    fn apply_rename_callsites(&mut self) {
        let Some(old) = self.rename_calls_old.take() else {
            return;
        };
        let Some(new) = self.rename_calls_input.take() else {
            return;
        };
        let new = new.trim().to_string();
        if new.is_empty() {
            self.show_status("新函数名不能为空");
            return;
        }
        let full = self.rename_full;
        self.rename_full = false;
        self.pending_refactor = Some((old.clone(), new.clone(), full));
        self.show_status(&format!(
            "确认{}：{old} → {new}，Enter 应用 / Esc 取消",
            if full { "项目重命名符号" } else { "项目重命名调用" }
        ));
        self.window.request_redraw();
    }

    fn commit_pending_refactor(&mut self) {
        let Some((old, new, full)) = self.pending_refactor.take() else {
            return;
        };
        let root = std::env::current_dir().unwrap_or_default();
        let result = if full {
            crate::refactor::rename_symbols_scoped(&root, &old, &new)
        } else {
            crate::refactor::rename_callsites(&root, &old, &new)
        };
        match result {
            Ok((files, edits)) => {
                self.show_status(&format!(
                    "{}：{old} → {new}，{edits} 处（{files} 个文件）",
                    if full { "项目重命名符号" } else { "项目重命名调用" }
                ));
                self.reload_from_disk();
            }
            Err(err) => self.show_status(&format!("项目重命名失败：{err}")),
        }
        self.window.request_redraw();
    }

    fn apply_symbol_rename(&mut self) {
        let Some(name) = self.rename_symbol_input.take() else {
            return;
        };
        let name = name.trim().to_string();
        if name.is_empty() {
            self.show_status("名字不能为空");
            return;
        }
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件还没有路径");
            return;
        };
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 尚未就绪");
            return;
        };
        let line = self.editor.cursor.line;
        let col = self.editor.cursor.col;
        let edits = client.rename(&path, line, col, &name);
        if edits.is_empty() {
            self.show_status("没有可重命名的符号");
            return;
        }
        let mut by_path: std::collections::HashMap<PathBuf, Vec<crate::lsp::RenameEdit>> =
            std::collections::HashMap::new();
        for edit in edits {
            by_path.entry(edit.path.clone()).or_default().push(edit);
        }
        let mut files = 0usize;
        let mut total = 0usize;
        for (target, group) in by_path {
            let is_current = self.editor.file_path.as_deref() == Some(target.as_path());
            if is_current {
                let text = self.editor.rope.as_str().to_string();
                let updated = apply_rename_edits(&text, &group);
                self.editor.replace_all_undoable(&updated);
                self.is_modified = true;
            } else {
                let Ok(loaded) = crate::fileio::read_file(&target) else {
                    continue;
                };
                let updated = apply_rename_edits(&loaded.text, &group);
                if crate::fileio::write_file(
                    &target,
                    &updated,
                    loaded.encoding,
                    loaded.line_ending,
                    loaded.modified,
                )
                .is_err()
                {
                    continue;
                }
            }
            files += 1;
            total += group.len();
        }
        self.update_title();
        self.show_status(&format!("已重命名 {total} 处（{files} 个文件）"));
        self.window.request_redraw();
    }

    fn run_scheme_acceptance(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let Some(scheme) = self.schemes.get(self.scheme_selected) else {
            self.show_status("没有选中方案");
            return;
        };
        if scheme.acceptance.is_empty() {
            self.show_status("该方案没有验收命令");
            return;
        }
        let scheme_id = scheme.id.clone();
        let commands = scheme.acceptance.clone();
        self.panel.title = "方案验收（运行中）".to_string();
        self.panel.visible = true;
        self.panel.running = true;
        self.panel.done.store(false, std::sync::atomic::Ordering::SeqCst);
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        if let Ok(mut output) = self.panel.output.lock() {
            output.clear();
        }
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.acceptance_cancel = cancel.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            use std::process::Stdio;
            let mut outcomes = Vec::new();
            for command in commands {
                if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let mut process = if cfg!(windows) {
                    let mut process = std::process::Command::new("cmd");
                    process.args(["/C", &command]);
                    process
                } else {
                    let mut process = std::process::Command::new("sh");
                    process.args(["-c", &command]);
                    process
                };
                process.stdout(Stdio::piped()).stderr(Stdio::piped());
                match process.current_dir(&root).spawn() {
                    Ok(mut child) => {
                        let mut readers = Vec::new();
                        if let Some(stdout) = child.stdout.take() {
                            let sender = sender.clone();
                            readers.push(std::thread::spawn(move || {
                                for line in std::io::BufReader::new(stdout).lines() {
                                    let Ok(line) = line else { continue };
                                    let _ = sender.send(AcceptanceEvent::Line(
                                        runner::LineKind::Stdout,
                                        line,
                                    ));
                                }
                            }));
                        }
                        if let Some(stderr) = child.stderr.take() {
                            let sender = sender.clone();
                            readers.push(std::thread::spawn(move || {
                                for line in std::io::BufReader::new(stderr).lines() {
                                    let Ok(line) = line else { continue };
                                    let _ = sender.send(AcceptanceEvent::Line(
                                        runner::LineKind::Stderr,
                                        line,
                                    ));
                                }
                            }));
                        }
                        let command_started = std::time::Instant::now();
                        let exit = loop {
                            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                                let _ = child.kill();
                                let _ = child.wait();
                                break -2;
                            }
                            if command_started.elapsed()
                                >= std::time::Duration::from_secs(300)
                            {
                                let _ = child.kill();
                                let _ = child.wait();
                                break -3;
                            }
                            match child.try_wait() {
                                Ok(Some(status)) => break status.code().unwrap_or(-1),
                                Ok(None) => {
                                    std::thread::sleep(std::time::Duration::from_millis(50))
                                }
                                Err(_) => break -1,
                            }
                        };
                        for reader in readers {
                            let _ = reader.join();
                        }
                        outcomes.push((command, exit));
                    }
                    Err(err) => {
                        let _ = sender.send(AcceptanceEvent::Line(
                            runner::LineKind::Error,
                            format!("无法启动: {err}"),
                        ));
                        outcomes.push((command, -1));
                    }
                }
            }
            let _ = sender.send(AcceptanceEvent::Finished { scheme_id, outcomes });
        });
        self.acceptance_rx = Some(receiver);
        self.acceptance_running = true;
        self.show_status("方案验收运行中…");
        self.window.request_redraw();
    }

    fn finish_acceptance(&mut self, scheme_id: String, outcomes: Vec<(String, i32)>) {
        let failed = outcomes.iter().filter(|(_, code)| *code != 0).count();
        if let Some(root) = self.sidebar.root.clone() {
            for (command, exit_code) in &outcomes {
                let mut record = crate::run::RunRecord::new(
                    format!("run-{}", crate::scheme::unix_now()),
                    scheme_id.clone(),
                );
                record.status = if *exit_code == 0 {
                    "passed".to_string()
                } else {
                    "failed".to_string()
                };
                record.output = format!("exit={exit_code} {command}");
                let _ = crate::run::save(&root, &record);
            }
        }
        self.panel.running = false;
        self.panel
            .done
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.panel.title = if failed == 0 {
            format!("方案验收（{} 条通过）", outcomes.len())
        } else {
            format!("方案验收（{failed}/{} 失败）", outcomes.len())
        };
        self.acceptance_running = false;
        self.acceptance_cancel
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let title = self.panel.title.clone();
        self.show_status(&title);
        self.window.request_redraw();
    }

    fn apply_scheme_acceptance(&mut self) {
        let Some(text) = self.scheme_acceptance_input.take() else {
            return;
        };
        let acceptance: Vec<String> = text
            .split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect();
        if acceptance.is_empty() {
            self.show_status("至少需要一条验收命令");
            return;
        }
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let Some(scheme) = self.schemes.get_mut(self.scheme_selected) else {
            self.show_status("没有选中方案");
            return;
        };
        scheme.acceptance = acceptance;
        match crate::scheme::save(&root, scheme) {
            Ok(_) => {
                self.refresh_schemes();
                self.show_status("验收命令已更新");
            }
            Err(err) => self.show_status(&format!("保存方案失败: {err}")),
        }
        self.window.request_redraw();
    }

    fn apply_scheme_goal(&mut self) {
        let Some(goal) = self.scheme_goal_input.take() else {
            return;
        };
        let goal = goal.trim().to_string();
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let Some(scheme) = self.schemes.get_mut(self.scheme_selected) else {
            self.show_status("没有选中方案");
            return;
        };
        scheme.goal = goal;
        match crate::scheme::save(&root, scheme) {
            Ok(_) => {
                self.refresh_schemes();
                self.show_status("方案目标已更新");
            }
            Err(err) => self.show_status(&format!("保存方案失败: {err}")),
        }
        self.window.request_redraw();
    }

    fn apply_scheme_title(&mut self) {
        let Some(title) = self.scheme_title_input.take() else {
            return;
        };
        let title = title.trim().to_string();
        if title.is_empty() {
            self.show_status("方案标题不能为空");
            return;
        }
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let Some(scheme) = self.schemes.get_mut(self.scheme_selected) else {
            self.show_status("没有选中方案");
            return;
        };
        scheme.title = title;
        match crate::scheme::save(&root, scheme) {
            Ok(_) => {
                self.refresh_schemes();
                self.show_status("方案已重命名");
            }
            Err(err) => self.show_status(&format!("保存方案失败: {err}")),
        }
        self.window.request_redraw();
    }

    fn cycle_scheme_status(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let Some(scheme) = self.schemes.get_mut(self.scheme_selected) else {
            self.show_status("没有选中方案");
            return;
        };
        scheme.status = match scheme.status {
            crate::scheme::SchemeStatus::Draft => crate::scheme::SchemeStatus::Active,
            crate::scheme::SchemeStatus::Active => crate::scheme::SchemeStatus::Done,
            crate::scheme::SchemeStatus::Done => crate::scheme::SchemeStatus::Blocked,
            crate::scheme::SchemeStatus::Blocked => crate::scheme::SchemeStatus::Draft,
        };
        let status = scheme.status.as_str().to_string();
        match crate::scheme::save(&root, scheme) {
            Ok(_) => {
                self.refresh_schemes();
                self.show_status(&format!("方案状态: {status}"));
            }
            Err(err) => self.show_status(&format!("保存方案失败: {err}")),
        }
        self.window.request_redraw();
    }

    fn reload_from_disk(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件还没有路径");
            return;
        };
        match crate::fileio::read_file(&path) {
            Ok(loaded) => {
                self.editor.encoding = loaded.encoding;
                self.editor.line_ending = loaded.line_ending;
                self.editor.replace_all_undoable(&loaded.text);
                self.editor.disk_modified = loaded.modified;
                self.is_modified = false;
                self.saved_text = Some(self.editor.rope.to_string());
                self.update_title();
                self.show_status("已从磁盘重新加载");
            }
            Err(err) => self.show_status(&format!("重新加载失败: {err}")),
        }
        self.window.request_redraw();
    }

    fn open_run_scheme(&mut self) {
        let Some(run) = self.runs.get(self.run_selected) else {
            return;
        };
        let scheme_id = run.scheme_id.clone();
        if scheme_id.is_empty() {
            self.show_status("这条运行没有关联方案");
            return;
        }
        self.refresh_schemes();
        let Some(index) = self.schemes.iter().position(|scheme| scheme.id == scheme_id) else {
            self.show_status(&format!("找不到方案 {scheme_id}"));
            return;
        };
        self.scheme_selected = index;
        self.scheme_detail = true;
        self.show_schemes = true;
        self.show_runs = false;
        self.run_detail = false;
        self.panel.visible = true;
        self.show_status(&format!("已打开方案 {scheme_id}"));
        self.window.request_redraw();
    }

    fn open_hunks(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件还没有路径");
            return;
        };
        let Ok(disk) = std::fs::read_to_string(&path) else {
            self.show_status("读取磁盘失败");
            return;
        };
        let segments = mynova_core::diff_segments(&disk, self.editor.rope.as_str());
        let hunks = segments
            .iter()
            .filter(|segment| matches!(segment, mynova_core::DiffSegment::Hunk { .. }))
            .count();
        if hunks == 0 {
            self.show_status("与磁盘没有差异");
            return;
        }
        self.hunk_choices = vec![true; hunks];
        self.hunk_index = 0;
        self.hunk_segments = Some(segments);
        self.hunk_disk = Some(disk);
        self.panel.visible = true;
        self.show_schemes = false;
        self.show_runs = false;
        self.show_conflicts = false;
        self.show_outline = false;
        self.diff_lines = None;
        self.diff_disk = None;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.show_status("逐块对比：a=磁盘 b=缓冲 Enter 应用");
        self.window.request_redraw();
    }

    fn apply_hunks(&mut self) {
        let Some(segments) = self.hunk_segments.take() else {
            return;
        };
        let text = mynova_core::apply_segments(&segments, &self.hunk_choices);
        self.editor.replace_all_undoable(&text);
        self.is_modified = true;
        self.hunk_disk = None;
        self.panel.visible = false;
        self.update_title();
        self.show_status(&format!(
            "已应用 {} 个变更块（未保存）",
            self.hunk_choices.len()
        ));
        self.window.request_redraw();
    }

    fn menu_item_disabled(&self, item: &str) -> bool {
        match item {
            "复制" | "剪切" => self.editor.get_selected_text().is_empty(),
            "粘贴" => self.clipboard.is_empty(),
            "与磁盘比较" | "逐块对比" | "重命名符号" => self.editor.file_path.is_none(),
            "方案列表" | "新建方案" => self.sidebar.root.is_none(),
            "编辑方案目标" | "编辑验收命令" | "运行方案验收" => {
                self.schemes.get(self.scheme_selected).is_none()
            }
            "取消方案验收" => !self.acceptance_running,
            _ => false,
        }
    }

    fn menu_advance(&self, current: usize, delta: isize, items: &[&'static str]) -> usize {
        let len = items.len();
        if len == 0 {
            return 0;
        }
        let mut index = current;
        for _ in 0..len {
            index = ((index as isize + delta).rem_euclid(len as isize)) as usize;
            if !self.menu_item_disabled(items[index]) {
                return index;
            }
        }
        current
    }

    fn menu_disabled_reason(&self, item: &str) -> &'static str {
        match item {
            "撤销" => "没有可撤销的操作",
            "重做" => "没有可重做的操作",
            "复制" | "剪切" => "没有选区",
            "粘贴" => "剪贴板为空",
            "与磁盘比较" | "逐块对比" => "当前文件没有路径",
            "重命名符号" => "当前文件没有路径或 LSP 未就绪",
            "方案列表" | "新建方案" => "还没有打开文件夹",
            "编辑方案目标" | "编辑验收命令" | "运行方案验收" => "没有选中方案",
            "取消方案验收" => "当前没有运行中的验收",
            _ => "当前不可用",
        }
    }

    fn update_menu_hover(&mut self, x: f32, y: f32) {
        let Some(open) = self.menu_open else {
            self.menu_hover = None;
            return;
        };
        let width = self.renderer.size().width as f32;
        let labels: Vec<String> = MENUS.iter().map(|(name, _)| name.to_string()).collect();
        let rects = menu_label_rects(&labels, width);
        let menu_x = rects
            .get(open)
            .map(|(x, _)| *x)
            .unwrap_or(4.0)
            .min((width - 214.0).max(4.0));
        let menu_y = TOP_BAR_HEIGHT + 2.0;
        let items = MENUS[open].1;
        let menu_h = items.len() as f32 * 24.0 + 6.0;
        if self.menu_sub {
            if let Some(children) = submenu_for(open, self.menu_item) {
                let right_x = menu_x + 210.0;
                let child_x = if right_x + 214.0 <= width {
                    right_x
                } else {
                    (menu_x - 210.0).max(4.0)
                };
                let child_y = menu_y + 3.0 + self.menu_item as f32 * 24.0;
                let child_h = children.len() as f32 * 24.0 + 6.0;
                if x >= child_x
                    && x <= child_x + 210.0
                    && y >= child_y
                    && y <= child_y + child_h
                {
                    let index = ((y - child_y - 3.0) / 24.0).floor() as usize;
                    if index < children.len() && self.menu_item_disabled(children[index]) {
                        if self.menu_hover != Some((open, index, true)) {
                            self.menu_hover = Some((open, index, true));
                            let reason = self.menu_disabled_reason(children[index]);
                            self.show_status(&format!("不可用：{reason}"));
                        }
                        return;
                    }
                }
            }
            self.menu_hover = None;
            return;
        }
        if x >= menu_x && x <= menu_x + 210.0 && y >= menu_y && y <= menu_y + menu_h {
            let index = ((y - menu_y - 3.0) / 24.0).floor() as usize;
            if index < items.len() && self.menu_item_disabled(items[index]) {
                if self.menu_hover != Some((open, index, false)) {
                    self.menu_hover = Some((open, index, false));
                    let reason = self.menu_disabled_reason(items[index]);
                    self.show_status(&format!("不可用：{reason}"));
                }
                return;
            }
        }
        self.menu_hover = None;
    }

    fn execute_menu_item(&mut self, name: &str) {
        if self.menu_item_disabled(name) {
            let reason = self.menu_disabled_reason(name);
            self.show_status(&format!("不可用：{reason}"));
            return;
        }
        match name {
            "撤销" => {
                if self.editor.undo() {
                    self.is_modified = true;
                    self.update_title();
                    self.report_cursor();
                }
            }
            "重做" => {
                if self.editor.redo() {
                    self.is_modified = true;
                    self.update_title();
                    self.report_cursor();
                }
            }
            "复制" => {
                self.clipboard = self.editor.get_selected_text();
                if !self.clipboard.is_empty() {
                    self.show_status("已复制");
                }
            }
            "剪切" => {
                self.clipboard = self.editor.get_selected_text();
                self.editor.delete_selection();
                self.is_modified = true;
                self.update_title();
                self.show_status("已剪切");
            }
            "粘贴" => {
                let text = self.clipboard.clone();
                if !text.is_empty() {
                    self.editor.insert_text_multi(&text);
                    self.is_modified = true;
                    self.update_title();
                    self.show_status("已粘贴");
                }
            }
            "全选" => {
                self.editor.select_all();
            }
            _ => self.execute_command(name),
        }
        self.window.request_redraw();
    }

    pub fn apply_session(&mut self, session: &crate::settings::Session) {
        if session.dark != self.is_dark() {
            self.toggle_theme();
        }
        self.recent = session.recent.clone();
        self.sidebar_right = session.sidebar_right;
        self.window.request_redraw();
    }

    fn execute_command(&mut self, name: &str) {
        match name {
            "新建文件" => self.new_file(),
            "打开文件" => {
                if let Some(path) = FileDialog::new().pick_file() {
                    let _ = self.open_path(path);
                }
            }
            "保存" => {
                let _ = self.save_file();
            }
            "另存为" => {
                let _ = self.save_file_as();
            }
            "查找" => self.toggle_find(),
            "替换" => self.toggle_replace(),
            "项目搜索：区分大小写" => {
                self.search_case_sensitive = !self.search_case_sensitive;
                if self.sidebar.search_mode {
                    self.update_project_search();
                }
                self.show_status(&format!(
                    "项目搜索区分大小写：{}",
                    if self.search_case_sensitive { "开" } else { "关" }
                ));
                self.window.request_redraw();
            }
            "项目搜索：全词匹配" => {
                self.search_whole_word = !self.search_whole_word;
                if self.sidebar.search_mode {
                    self.update_project_search();
                }
                self.show_status(&format!(
                    "项目搜索全词匹配：{}",
                    if self.search_whole_word { "开" } else { "关" }
                ));
                self.window.request_redraw();
            }
            "项目搜索：正则" => {
                self.search_regex = !self.search_regex;
                if self.sidebar.search_mode {
                    self.update_project_search();
                }
                self.show_status(&format!(
                    "项目搜索正则：{}",
                    if self.search_regex { "开" } else { "关" }
                ));
                self.window.request_redraw();
            }
            "项目搜索：命中上限" => {
                self.search_max_hits = if self.search_max_hits == 200 { 1000 } else { 200 };
                if self.sidebar.search_mode {
                    self.update_project_search();
                }
                self.show_status(&format!("项目搜索命中上限：{}", self.search_max_hits));
                self.window.request_redraw();
            }
            "跳转到行" => self.goto_line = Some(String::new()),
            "切换主题" => self.toggle_theme(),
            "终端" => self.toggle_terminal(),
            "终端：左右分屏" => self.toggle_terminal_split(),
            "终端：切换分屏焦点" => self.toggle_terminal_focus(),
            "诊断" => self.toggle_diagnostics(),
            "问题" => self.toggle_problems(),
            "AI 提案" => self.toggle_agent_panel(),
            "Agent 看板" => self.toggle_agent_panel(),
            "反馈 Bug" => self.feedback_bundle(),
            "检查更新" => self.check_update(),
            "打开下载页" => crate::update::open_releases(),
            "插件：运行" => self.run_plugin_dialog(),
            "插件：扫描" => self.scan_plugins(),
            "调试：时间轴" => self.toggle_debug_timeline(),
            "关闭标签" => self.close_tab(),
            "方案列表" => self.toggle_schemes(),
            "导出方案" => self.export_scheme_selected(),
            "导出目录" => self.show_exports_panel(),
            "新建方案" => self.create_scheme(),
            "运行记录" => self.toggle_runs(),
            "删除运行记录" => self.remove_run_selected(),
            "导出运行记录" => self.export_run_selected(),
            "三路合并" => self.three_way_merge(),
            "冲突块" => self.open_conflicts(),
            "大纲" => self.open_outline(),
            "添加光标向下" => {
                if self.editor.add_cursor_below() {
                    self.show_status("已添加光标");
                    self.window.request_redraw();
                }
            }
            "添加光标向上" => {
                if self.editor.add_cursor_above() {
                    self.show_status("已添加光标");
                    self.window.request_redraw();
                }
            }
            "格式化文档" => self.format_document(),
            "编码：UTF-8" => self.reload_with_encoding(mynova_core::TextEncoding::Utf8),
            "编码：GBK" => self.reload_with_encoding(mynova_core::TextEncoding::Gbk),
            "编码：UTF-16" => self.reload_with_encoding(mynova_core::TextEncoding::Utf16Le),
            "重命名符号" => self.rename_symbol_input = Some(String::new()),
            "自动导入" => self.open_auto_import(),
            "项目重命名调用" => self.start_rename_ast(false),
            "项目重命名符号" => self.start_rename_ast(true),
            "AI：解释选中" => self.explain_selection(),
            "AI：生成应用" => self.start_generate_app(),
            "AI：离线生成应用" => self.start_offline_generate(),
            "AI：预览生成页面" => self.preview_generated_html(),
            "AI：模板列表" => self.show_template_list(),
            "AI：校验当前 HTML" => self.validate_current_html(),
            "AI：保存为多文件项目" => self.save_generated_multi(),
            "AI：继续修改生成" => self.start_followup_generate(),
            "AI：内置预览" => self.inline_preview_html(),
            "提取函数" => self.start_extract_function(),
            "逐块对比" => self.open_hunks(),
            "重命名方案" => self.scheme_title_input = Some(String::new()),
            "编辑方案目标" => self.scheme_goal_input = Some(String::new()),
            "编辑验收命令" => self.scheme_acceptance_input = Some(String::new()),
            "运行方案验收" => self.run_scheme_acceptance(),
            "重新加载文件" => self.reload_from_disk(),
            "折叠/展开当前块" => self.toggle_fold_at_cursor(),
            "内容面板：大纲" => {
                self.outline_items = mynova_core::outline(self.editor.rope.as_str());
                self.content_mode = ContentMode::Outline;
                self.right_panel_visible = true;
                self.show_status("内容面板：大纲");
                self.window.request_redraw();
            }
            "内容面板：搜索" => {
                self.content_mode = ContentMode::Search;
                self.right_panel_visible = true;
                self.show_status("内容面板：项目搜索结果");
                self.window.request_redraw();
            }
            "侧栏：刷新" => {
                self.rebuild_tree();
                self.show_status("侧栏已刷新");
                self.window.request_redraw();
            }
            "侧栏：新建文件" => self.tree_create(true),
            "侧栏：新建文件夹" => self.tree_create(false),
            "调试开始" => self.start_debug(),
            "调试继续" => self.debug_command("continue", "继续"),
            "调试单步" => self.debug_command("next", "单步"),
            "调试停止" => self.stop_debug(true),
            "调试：条件断点" => self.start_condition_input(),
            "调试：求值" => {
                if self.debug.active && !self.debug.frames.is_empty() {
                    self.eval_input = Some(String::new());
                    self.show_status("调试求值：输入表达式，Enter 执行 / Esc 取消");
                } else {
                    self.show_status("先暂停到断点再求值");
                }
                self.window.request_redraw();
            }
            "调试：重启" => {
                if self.editor.file_path.is_some() {
                    self.stop_debug(false);
                    self.start_debug();
                } else {
                    self.show_status("当前文件没有路径，无法重启调试");
                }
            }
            "调试：异常过滤器" => self.toggle_exception_filters(),
            "调试：清除条件断点" => {
                if let Some(path) = self.editor.file_path.clone() {
                    let line = self.editor.cursor.line + 1;
                    self.debug.breakpoints.set_condition(&path, line, "");
                    self.sync_breakpoints_to_adapter();
                    self.show_status(&format!("已清除第 {line} 行断点条件"));
                }
                self.window.request_redraw();
            }
            "调试：附加" => self.start_debug_attach(),
            "WASM 沙箱" => self.run_wasm_demo(),
            "Notebook 演示" => self.run_notebook_demo(),
            "Notebook：打开" => self.run_notebook_open(),
            "Notebook：另存为 .py" => self.save_notebook_as_py(),
            "Notebook：导出 .ipynb" => self.export_notebook_ipynb(),
            "Notebook：保存回源文件" => self.notebook_save_back(),
            "Notebook：新增代码 cell" => self.notebook_add_cell(),
            "Notebook：删除选中 cell" => self.notebook_delete_cell(),
            "Notebook：上移 cell" => self.notebook_move_cell(-1),
            "Notebook：下移 cell" => self.notebook_move_cell(1),
            "Notebook：编辑选中 cell" => self.notebook_edit_cell(),
            "Notebook：查看已有输出" => self.notebook_show_outputs(),
            "Notebook：打开图片输出" => self.notebook_open_images(),
            "Notebook：图片缩略图" => self.notebook_thumbnail(),
            "Notebook：图片内嵌" => self.notebook_inline_image(),
            "Notebook：启动本地内核服务" => self.notebook_start_ipc(),
            "Notebook：关闭本地内核服务" => self.stop_notebook_ipc(),
            "Notebook：编辑原始 JSON" => self.edit_notebook_raw(),
            "SSH 演示" => self.run_ssh_demo(),
            "SSH：读取远程文件" => self.read_remote_file(),
            "IME 预编辑演示" => {
                if self.preedit.is_empty() {
                    self.preedit = "にほんご".to_string();
                } else {
                    self.preedit.clear();
                }
                self.window.request_redraw();
            }
            "Git 提交" => {
                // 只在真实仓库里打开模态：没有 .git 时直接提示，避免提交到用户
                // 没意识到的目录（E2E 也在临时仓库里跑）。
                let root = self
                    .editor
                    .file_path
                    .as_ref()
                    .and_then(|path| path.parent())
                    .map(|parent| parent.to_path_buf());
                match root {
                    Some(root) if crate::git::is_repo(&root) => {
                        self.git_commit_message.clear();
                        self.git_commit_modal = true;
                    }
                    Some(_) => self.show_status("当前目录不是 Git 仓库"),
                    None => self.show_status("当前文件没有磁盘路径，无法提交"),
                }
                self.window.request_redraw();
            }
            "切换右侧面板" => {
                self.right_panel_visible = !self.right_panel_visible;
                self.show_status(if self.right_panel_visible {
                    "已显示右侧面板"
                } else {
                    "已隐藏右侧面板"
                });
                self.window.request_redraw();
            }
            "设置" => {
                self.settings_modal = true;
                self.settings_selected = 0;
                self.window.request_redraw();
            }
            "清空崩溃备份" => {
                self.clear_backup_confirm = true;
                self.window.request_redraw();
            }
            "取消方案验收" => {
                if self.acceptance_running {
                    self.acceptance_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                    self.show_status("正在取消方案验收…");
                } else {
                    self.show_status("当前没有运行中的验收");
                }
                self.window.request_redraw();
            }
            "切换方案状态" => self.cycle_scheme_status(),
            "保存并格式化" => self.save_and_format(),
            "切换保存时格式化" => {
                self.format_on_save = !self.format_on_save;
                self.show_status(if self.format_on_save {
                    "保存时格式化：开"
                } else {
                    "保存时格式化：关"
                });
            }
            "清除多光标" => {
                self.editor.clear_extra_cursors();
                self.show_status("已清除多光标");
                self.window.request_redraw();
            }
            "关于 MyNova" => {
                self.about_modal = true;
                self.show_status("MyNova 0.6.0 · Rust 单文件编辑器原型");
            }
            "键盘快捷键" => {
                self.shortcuts_modal = true;
                self.show_status("键盘快捷键");
            }
            "与磁盘比较" => self.compare_with_disk(),
            _ => {}
        }
        self.palette = None;
        self.window.request_redraw();
    }

    /// 「与磁盘比较」：Git 仓库里优先用 `git diff`（patch 视角，和 `git status`
    /// 一致）；非仓库/未跟踪文件退回内存文本比较。
    fn compare_with_disk(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件还没有路径");
            return;
        };
        if let Some(root) = path.parent() {
            if crate::git::is_repo(root) {
                match crate::git::diff(root, &path) {
                    Ok(patch) if !patch.trim().is_empty() => {
                        let lines: Vec<PanelLine> = patch
                            .lines()
                            .map(|line| {
                                let color = if line.starts_with("+++") || line.starts_with("---") {
                                    [110, 110, 110]
                                } else if line.starts_with('+') {
                                    [90, 200, 120]
                                } else if line.starts_with('-') {
                                    [220, 100, 100]
                                } else if line.starts_with("@@") {
                                    [120, 170, 230]
                                } else {
                                    self.theme.fg
                                };
                                PanelLine {
                                    text: line.to_string(),
                                    color,
                                }
                            })
                            .collect();
                        let added = patch
                            .lines()
                            .filter(|line| line.starts_with('+') && !line.starts_with("+++"))
                            .count();
                        let removed = patch
                            .lines()
                            .filter(|line| line.starts_with('-') && !line.starts_with("---"))
                            .count();
                        self.open_diff_panel(
                            lines,
                            added,
                            removed,
                            format!("git diff：+{added} -{removed}"),
                        );
                        return;
                    }
                    Ok(_) => {
                        // 工作区无改动（或者文件未跟踪）：继续走文本比较，
                        // 这样"未保存的编辑 vs 磁盘"仍能看见差异。
                    }
                    Err(err) => {
                        self.show_status(&format!("git diff 失败，改用文本比较：{err}"));
                    }
                }
            }
        }
        let Ok(disk) = std::fs::read_to_string(&path) else {
            self.show_status("读取磁盘失败");
            return;
        };
        let lines = mynova_core::diff_lines(&disk, self.editor.rope.as_str());
        let added = lines.iter().filter(|line| line.kind == mynova_core::DiffKind::Insert).count();
        let removed = lines.iter().filter(|line| line.kind == mynova_core::DiffKind::Delete).count();
        let equal = lines.iter().filter(|line| line.kind == mynova_core::DiffKind::Equal).count();
        let panel_lines: Vec<PanelLine> = lines
            .iter()
            .map(|line| {
                let (prefix, color) = match line.kind {
                    mynova_core::DiffKind::Insert => ("+ ", [90, 200, 120]),
                    mynova_core::DiffKind::Delete => ("- ", [220, 100, 100]),
                    mynova_core::DiffKind::Equal => ("  ", self.theme.fg),
                };
                PanelLine {
                    text: format!("{prefix}{}", line.text),
                    color,
                }
            })
            .collect();
        self.diff_disk = Some(disk);
        self.open_diff_panel(
            panel_lines,
            added,
            removed,
            format!("与磁盘比较：+{added} -{removed}（相同 {equal} 行）"),
        );
    }

    /// 把比较结果放进底部面板，并记一条与方案关联的运行记录。
    fn open_diff_panel(
        &mut self,
        lines: Vec<PanelLine>,
        added: usize,
        removed: usize,
        status: String,
    ) {
        self.diff_lines = Some(lines);
        self.panel.visible = true;
        self.show_schemes = false;
        self.show_outline = false;
        self.show_conflicts = false;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        if let Some(root) = self.sidebar.root.clone() {
            let scheme_id = self
                .schemes
                .get(self.scheme_selected)
                .map(|scheme| scheme.id.clone())
                .unwrap_or_default();
            let mut record =
                crate::run::RunRecord::new(format!("run-{}", crate::scheme::unix_now()), scheme_id);
            record.output = format!("+{added} -{removed}");
            let _ = crate::run::save(&root, &record);
        }
        self.show_status(&status);
        self.window.request_redraw();
    }

    pub fn prompt_restore(&mut self) {
        let entries = crate::backup::list_meta();
        if entries.is_empty() {
            return;
        }
        self.restore_prompt = Some(entries);
        self.window.request_redraw();
    }

    fn restore_latest(&mut self) {
        let Some(entries) = self.restore_prompt.take() else {
            return;
        };
        let Some(entry) = entries.first() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&entry.bak) else {
            self.show_status("备份读取失败");
            return;
        };
        let mut editor = Editor::new();
        editor.set_text(&text);
        let original = entry.original.clone();
        let already_open = original.as_ref().is_some_and(|path| {
            self.editor.file_path.as_deref() == Some(path.as_path())
                || self.tabs.iter().enumerate().any(|(index, tab)| {
                    index != self.active && tab.path.as_deref() == Some(path.as_path())
                })
        });
        if already_open {
            editor.file_name = format!("{} (恢复副本)", entry.name);
            editor.file_path = None;
        } else {
            editor.file_name = entry.name.clone();
            editor.file_path = original;
        }
        self.add_tab(editor, true);
        self.is_modified = true;
        self.update_title();
        self.show_status(if already_open {
            "已作为恢复副本打开（原文件已打开；Ctrl+S 另存为）"
        } else {
            "已恢复最近备份（未写盘，Ctrl+S 才会保存）"
        });
        self.window.request_redraw();
    }

    pub fn session_snapshot(&self) -> crate::settings::Session {
        let mut tabs = Vec::new();
        if let Some(path) = &self.editor.file_path {
            tabs.push(path.clone());
        }
        for (index, tab) in self.tabs.iter().enumerate() {
            if index != self.active {
                if let Some(path) = &tab.path {
                    tabs.push(path.clone());
                }
            }
        }
        let size = self.window.inner_size();
        let scale = self.window.scale_factor() as f32;
        let position = self.window.outer_position().unwrap_or_default();
        crate::settings::Session {
            x: position.x as f32 / scale,
            y: position.y as f32 / scale,
            dark: self.is_dark(),
            tabs,
            recent: self.recent.clone(),
            format_on_save: self.format_on_save,
            sidebar_right: self.sidebar_right,
            width: size.width as f32 / scale,
            height: size.height as f32 / scale,
        }
    }

    pub fn save_session(&self) {
        crate::settings::save(&self.session_snapshot());
    }

    // ── 标签页 ──────────────────────────────────────────────────

    fn is_pristine(&self) -> bool {
        self.editor.file_path.is_none() && self.editor.rope.is_empty() && !self.is_modified
    }

    fn stash_active(&mut self) {
        let saved = self.saved_text.clone();
        let slot = &mut self.tabs[self.active];
        slot.name = self.editor.file_name.clone();
        slot.path = self.editor.file_path.clone();
        slot.modified = self.is_modified;
        slot.saved = saved;
        slot.editor = Some(std::mem::replace(&mut self.editor, Editor::new()));
    }

    fn add_tab(&mut self, editor: Editor, modified: bool) {
        self.stash_active();
        // 恢复副本/三路合并结果这类 `modified=true` 的新标签没有"保存点"，
        // saved_text 保持 None，否则 `*` 会被误清掉（它们还没落盘）。
        let saved = if modified {
            None
        } else {
            Some(editor.rope.to_string())
        };
        self.tabs.push(TabState {
            name: editor.file_name.clone(),
            path: editor.file_path.clone(),
            editor: None,
            modified,
            saved: saved.clone(),
            pinned: false,
        });
        self.editor = editor;
        self.is_modified = modified;
        self.saved_text = saved;
        self.active = self.tabs.len() - 1;
        self.update_title();
        self.window.request_redraw();
    }

    pub fn switch_tab(&mut self, index: usize) {
        if index >= self.tabs.len() || index == self.active {
            return;
        }
        self.stash_active();
        let Some(editor) = self.tabs[index].editor.take() else {
            return;
        };
        self.editor = editor;
        self.is_modified = self.tabs[index].modified;
        self.saved_text = self.tabs[index].saved.clone();
        self.active = index;
        self.scroll_x = 0.0;
        self.ensure_active_tab_visible();
        self.update_title();
        self.window.request_redraw();
    }

    fn cycle_tab(&mut self, delta: isize) {
        let len = self.tabs.len() as isize;
        if len <= 1 {
            return;
        }
        let next = (self.active as isize + delta).rem_euclid(len) as usize;
        self.switch_tab(next);
    }

    pub fn close_tab(&mut self) {
        if self.tabs.get(self.active).map(|tab| tab.pinned).unwrap_or(false) {
            self.show_status("标签已固定，先右键取消固定再关闭");
            return;
        }
        if self.tabs.len() <= 1 {
            self.editor = Editor::new();
            self.is_modified = false;
            self.tabs = vec![TabState {
                name: String::from("未命名"),
                path: None,
                editor: None,
                modified: false,
                saved: Some(String::new()),
                pinned: false,
            }];
            self.active = 0;
            self.saved_text = Some(String::new());
            self.update_title();
            self.window.request_redraw();
            return;
        }

        let removed = self.active;
        self.tabs.remove(removed);
        let next = removed.min(self.tabs.len() - 1);
        self.editor = self.tabs[next].editor.take().unwrap_or_else(Editor::new);
        self.is_modified = self.tabs[next].modified;
        self.active = next;
        self.scroll_x = 0.0;
        self.update_title();
        self.window.request_redraw();
    }

    fn tab_capacity(&self) -> usize {
        let width = self.renderer.size().width as f32;
        (((width - TAB_START_X - 8.0) / TAB_WIDTH).floor() as usize).max(1)
    }

    fn ensure_active_tab_visible(&mut self) {
        let cap = self.tab_capacity();
        if self.active >= self.tab_scroll + cap {
            self.tab_scroll = self.active + 1 - cap;
        }
        if self.active < self.tab_scroll {
            self.tab_scroll = self.active;
        }
        self.tab_scroll = self
            .tab_scroll
            .min(self.tabs.len().saturating_sub(cap));
    }

    fn open_quick_fixes(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件再使用 Quick Fix");
            return;
        };
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 不可用：安装 pyright 或设置 MYNOVA_LSP");
            return;
        };
        let line = self.editor.cursor.line;
        let col = self.editor.cursor.col;
        let actions = client.code_actions(&path, line, col);
        let count = actions.len();
        self.quick_fixes = Some(actions);
        self.quick_fix_selected = 0;
        self.refresh_quick_fix_popup();
        self.show_status(&format!(
            "快速修复：{count} 项（↑/↓ 选择，Enter 应用，Esc 关闭）"
        ));
        self.window.request_redraw();
    }

    fn open_auto_import(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件再使用自动导入");
            return;
        };
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 不可用：安装 pyright 或设置 MYNOVA_LSP");
            return;
        };
        let line = self.editor.cursor.line;
        let col = self.editor.cursor.col;
        let actions = client.code_actions_with_only(
            &path,
            line,
            col,
            &["source.organizeImports", "quickfix"],
        );
        let count = actions.len();
        if count == 0 {
            self.show_status("自动导入：当前没有可用的导入/修复动作");
            return;
        }
        self.quick_fixes = Some(actions);
        self.quick_fix_selected = 0;
        self.refresh_quick_fix_popup();
        self.show_status(&format!(
            "自动导入：{count} 项（↑/↓ 选择，Enter 应用，Esc 关闭）"
        ));
        self.window.request_redraw();
    }

    fn refresh_quick_fix_popup(&mut self) {
        let Some(actions) = self.quick_fixes.as_ref() else {
            return;
        };
        let mut lines = vec!["快速修复（Enter 应用 / Esc 关闭）".to_string()];
        for (index, action) in actions.iter().enumerate() {
            let marker = if index == self.quick_fix_selected { ">" } else { " " };
            lines.push(format!("{marker} {}", action.title));
        }
        if actions.is_empty() {
            lines.push("  （这个位置没有可用的 code action）".to_string());
        }
        self.hover = Some((lines, 420.0, 120.0));
    }

    fn apply_quick_fix(&mut self) {
        let Some(actions) = self.quick_fixes.as_ref() else {
            return;
        };
        let Some(action) = actions.get(self.quick_fix_selected) else {
            self.quick_fixes = None;
            self.hover = None;
            return;
        };
        if action.edits.is_empty() {
            self.show_status("这个 Quick Fix 只是命令（没有可应用的编辑）");
            self.quick_fixes = None;
            self.hover = None;
            return;
        }
        let Some(current) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径");
            return;
        };
        if action.edits.iter().any(|edit| edit.path != current) {
            self.show_status("Quick Fix 涉及其他文件：拒绝静默写入（需要审批流程）");
            self.quick_fixes = None;
            self.hover = None;
            return;
        }
        let updated = apply_rename_edits(&self.editor.rope.to_string(), &action.edits);
        self.editor.set_text(&updated);
        self.is_modified = true;
        self.update_title();
        self.show_status(&format!("已应用：{}", action.title));
        self.quick_fixes = None;
        self.hover = None;
        self.window.request_redraw();
    }

    fn show_signature_help(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件再查看签名");
            return;
        };
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 不可用：安装 pyright 或设置 MYNOVA_LSP");
            return;
        };
        let line = self.editor.cursor.line;
        let col = self.editor.cursor.col;
        match client.signature_help(&path, line, col) {
            Some(lines) => {
                self.hover = Some((lines, 420.0, 120.0));
                self.show_status("签名帮助（Ctrl+Shift+Space）");
            }
            None => self.show_status("没有可用的签名信息（把光标放到函数调用括号里）"),
        }
        self.window.request_redraw();
    }

    fn show_hover_at_cursor(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件再查看悬停信息");
            return;
        };
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 不可用：安装 pyright 或设置 MYNOVA_LSP");
            return;
        };
        let line = self.editor.cursor.line;
        let col = self.editor.cursor.col;
        match client.hover(&path, line, col) {
            Some(text) => {
                let lines: Vec<String> = text.lines().take(12).map(|l| l.to_string()).collect();
                self.hover = Some((lines, 420.0, 120.0));
                self.show_status("悬停信息（Ctrl+Shift+H）");
            }
            None => self.show_status("没有可用的悬停信息"),
        }
        self.window.request_redraw();
    }

    fn minimap_rect(&self) -> (f32, f32, f32, f32) {
        let width = self.renderer.size().width as f32;
        let right = self.right_dock_width()
            + if self.sidebar_right {
                self.visible_sidebar_width()
            } else {
                0.0
            };
        let x = (width - right - 64.0 - 60.0).max(0.0);
        (x, EDITOR_TOP, 60.0, (self.content_bottom() - EDITOR_TOP).max(1.0))
    }

    fn minimap_view(&self) -> Option<mynova_gpu::MinimapView> {
        let total = self.editor.rope.line_count();
        if total < 30 {
            return None;
        }
        let colors = (0..total)
            .map(|index| {
                self.ts_spans
                    .get(index)
                    .and_then(|spans| spans.first())
                    .map(|(_, _, kind)| self.syntax_color(*kind))
                    .unwrap_or(self.theme.fg)
            })
            .collect();
        let visible = self.visible_lines().max(1);
        Some(mynova_gpu::MinimapView {
            colors,
            total,
            view_start: self.editor.scroll_offset,
            view_end: (self.editor.scroll_offset + visible).min(total),
        })
    }

    fn update_hover(&mut self, x: f32, y: f32) {
        if self.mouse_dragging || self.tab_drag.is_some() {
            self.hover = None;
            return;
        }
        let Some(pos) = self.editor_hit(x, y) else {
            self.hover = None;
            self.hover_track = None;
            return;
        };
        let now = std::time::Instant::now();
        match self.hover_track {
            Some((tracked, at)) if tracked == pos => {
                if self.hover.is_none()
                    && self.hover_tried != Some(pos)
                    && now.duration_since(at) > std::time::Duration::from_millis(500)
                {
                    self.hover_tried = Some(pos);
                    if let (Some(path), Some(client)) =
                        (self.editor.file_path.clone(), self.lsp.client.clone())
                    {
                        let line = self.editor.rope.line_at_pos(pos);
                        let col = self.editor.rope.col_at_pos(pos);
                        if let Some(text) = client.hover(&path, line, col) {
                            let lines: Vec<String> = text
                                .lines()
                                .take(12)
                                .map(|line| line.to_string())
                                .collect();
                            if !lines.is_empty() {
                                self.hover = Some((lines, x, y));
                            }
                        }
                    }
                }
            }
            _ => {
                self.hover = None;
                self.hover_tried = None;
                self.hover_track = Some((pos, now));
            }
        }
    }

    fn breadcrumb_chain(&self) -> Vec<(usize, String)> {
        if !self.is_python() {
            return Vec::new();
        }
        let items = mynova_core::outline(self.editor.rope.as_str());
        let line = self.editor.cursor.line;
        let mut chain: Vec<&mynova_core::OutlineItem> = Vec::new();
        for item in &items {
            if item.line > line {
                break;
            }
            while let Some(last) = chain.last() {
                if last.col >= item.col {
                    chain.pop();
                } else {
                    break;
                }
            }
            chain.push(item);
        }
        chain
            .into_iter()
            .map(|item| {
                let kind = match item.kind {
                    mynova_core::OutlineKind::Class => "class",
                    mynova_core::OutlineKind::Function => "def",
                };
                (item.line, format!("{kind} {}", item.name))
            })
            .collect()
    }

    fn breadcrumb_items(&self) -> Vec<String> {
        let mut out = vec![self.editor.file_name.clone()];
        out.extend(self.breadcrumb_chain().into_iter().map(|(_, label)| label));
        out
    }

    fn tab_titles(&self) -> Vec<String> {
        let cap = self.tab_capacity();
        let start = self.tab_scroll.min(self.tabs.len());
        let end = (start + cap).min(self.tabs.len());
        self.tabs[start..end]
            .iter()
            .enumerate()
            .map(|(offset, tab)| {
                let index = start + offset;
                let (name, modified) = if index == self.active {
                    (&self.editor.file_name, self.is_modified)
                } else {
                    (&tab.name, tab.modified)
                };
                let title = if modified {
                    format!("*{name}")
                } else {
                    name.clone()
                };
                if tab.pinned {
                    format!("[P] {title}")
                } else {
                    title
                }
            })
            .collect()
    }

    fn breadcrumb_hit(&mut self, x: f32) -> Option<usize> {
        let labels = self.breadcrumb_items();
        if labels.len() <= 1 {
            return None;
        }
        let chain = self.breadcrumb_chain();
        let mut cursor_x = ACTIVITY_BAR_WIDTH + self.editor_sidebar_width() + 10.0;
        for (index, label) in labels.iter().enumerate() {
            if index > 0 {
                let sep = "  >  ";
                let sep_w = self.renderer.text_width(sep, 15);
                if x >= cursor_x && x < cursor_x + sep_w {
                    return None;
                }
                cursor_x += sep_w;
            }
            let width = self.renderer.text_width(label, 15);
            if x >= cursor_x && x < cursor_x + width {
                if index == 0 {
                    return None;
                }
                return chain.get(index - 1).map(|(line, _)| *line);
            }
            cursor_x += width;
        }
        None
    }

    /// 鼠标按下：侧栏、标签栏、编辑区。
    pub fn on_mouse_down(&mut self, x: f32, y: f32) -> bool {
        if y >= TOP_BAR_HEIGHT && y < EDITOR_TOP {
            if let Some(line) = self.breadcrumb_hit(x) {
                let start = self.editor.rope.line_start_of(line);
                self.editor.move_cursor_to(start);
                self.editor.scroll_to_cursor();
                self.show_status(&format!("已跳到第 {} 行", line + 1));
                self.window.request_redraw();
                return true;
            }
        }
        // Minimap：点击/拖拽跳到大致行
        let (map_x, map_y, map_w, map_h) = self.minimap_rect();
        if x >= map_x && x <= map_x + map_w && y >= map_y && y < map_y + map_h {
            let total = self.editor.rope.line_count();
            if total > 0 {
                let ratio = ((y - map_y) / map_h).clamp(0.0, 1.0);
                let line = (ratio * total as f32).floor() as usize;
                let line = line.min(total - 1);
                self.editor.scroll_offset = line.saturating_sub(self.visible_lines() / 2);
                let start = self.editor.rope.line_start_of(line);
                self.editor.move_cursor_to(start);
                self.editor.scroll_to_cursor();
                self.show_status(&format!("Minimap 跳到第 {} 行", line + 1));
                self.window.request_redraw();
                return true;
            }
        }
        if self.settings_modal {
            let size = self.renderer.size();
            let geo = modal_geometry(size.width as f32, size.height as f32);
            for index in 0..SETTINGS_BUTTONS {
                let (bx, by, bw, bh) = geo.button_rect(index);
                if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
                    self.activate_setting(index);
                    return true;
                }
            }
            return true;
        }

        let menu_width = self.renderer.size().width as f32;
        let menu_labels: Vec<String> = MENUS.iter().map(|(name, _)| name.to_string()).collect();
        let menu_rects = menu_label_rects(&menu_labels, menu_width);
        if let Some(open) = self.menu_open {
            if y <= TOP_BAR_HEIGHT {
                for (index, (lx, lw)) in menu_rects.iter().enumerate() {
                    if x >= *lx && x <= *lx + *lw {
                        self.menu_open = if index == open { None } else { Some(index) };
                        self.menu_item = 0;
                        self.menu_sub = false;
                        self.window.request_redraw();
                        return true;
                    }
                }
            }
            let items = MENUS[open].1;
            let menu_x = menu_rects
                .get(open)
                .map(|(x, _)| *x)
                .unwrap_or(4.0)
                .min((menu_width - 214.0).max(4.0));
            let menu_y = TOP_BAR_HEIGHT + 2.0;
            let menu_h = items.len() as f32 * 24.0 + 6.0;
            if self.menu_sub {
                if let Some(children) = submenu_for(open, self.menu_item) {
                    let right_x = menu_x + 210.0;
                    let child_x = if right_x + 214.0 <= menu_width {
                        right_x
                    } else {
                        (menu_x - 210.0).max(4.0)
                    };
                    let child_y = menu_y + 3.0 + self.menu_item as f32 * 24.0;
                    let child_h = children.len() as f32 * 24.0 + 6.0;
                    if x >= child_x
                        && x <= child_x + 210.0
                        && y >= child_y
                        && y <= child_y + child_h
                    {
                        let index = ((y - child_y - 3.0) / 24.0).floor() as usize;
                        if index < children.len() {
                            self.menu_sub_item = index;
                            let name = children[index];
                            self.menu_sub = false;
                            self.menu_open = None;
                            self.execute_menu_item(name);
                            return true;
                        }
                    }
                    self.menu_sub = false;
                }
            }
            if x >= menu_x && x <= menu_x + 210.0 && y >= menu_y && y <= menu_y + menu_h {
                let index = ((y - menu_y - 3.0) / 24.0).floor() as usize;
                if index < items.len() {
                    self.menu_item = index;
                    if submenu_for(open, index).is_some() {
                        self.menu_sub = true;
                        self.menu_sub_item = 0;
                    } else {
                        let name = items[index];
                        self.menu_open = None;
                        self.execute_menu_item(name);
                    }
                }
                self.window.request_redraw();
                return true;
            }
            self.menu_open = None;
            self.menu_sub = false;
            self.window.request_redraw();
            return true;
        }
        if y <= TOP_BAR_HEIGHT {
            for (index, (lx, lw)) in menu_rects.iter().enumerate() {
                if x >= *lx && x <= *lx + *lw {
                    self.menu_open = Some(index);
                    self.menu_item = 0;
                    self.menu_sub = false;
                    self.window.request_redraw();
                    return true;
                }
            }
        }

        if self.conflict_modal {
            let size = self.renderer.size();
            let geo = modal_geometry(size.width as f32, size.height as f32);
            for index in 0..3 {
                let (bx, by, bw, bh) = geo.button_rect(index);
                if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
                    self.apply_conflict(index);
                    return true;
                }
            }
            return true;
        }
        if self.close_confirm {
            let size = self.renderer.size();
            let geo = modal_geometry(size.width as f32, size.height as f32);
            for index in 0..3 {
                let (bx, by, bw, bh) = geo.button_rect(index);
                if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
                    self.close_selected = index;
                    self.confirm_close(index);
                    return true;
                }
            }
            return true;
        }
        if self.replace_confirm {
            let size = self.renderer.size();
            let geo = modal_geometry(size.width as f32, size.height as f32);
            if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
                eprintln!(
                    "MODAL click=({x:.0},{y:.0}) size={size:?} box=({:.0},{:.0}) btn0={:?}",
                    geo.box_x,
                    geo.box_y,
                    geo.button_rect(0)
                );
            }
            for index in 0..2 {
                let (bx, by, bw, bh) = geo.button_rect(index);
                if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
                    self.confirm_selected = index;
                    if index == 0 {
                        self.replace_all();
                    } else {
                        self.replace_confirm = false;
                        self.show_status("已取消全部替换");
                        self.window.request_redraw();
                    }
                    return true;
                }
            }
            // 模态期间吞掉所有其它点击
            return true;
        }
        if self.context_menu.is_some() && self.handle_context_menu_click(x, y) {
            return true;
        }

        // Problems 面板：点击诊断行跳到对应文件/行（双击语义先做成单击）
        if self.problems_panel && self.panel.visible {
            let panel_top = self.content_bottom() - PANEL_HEIGHT + PANEL_TITLE_HEIGHT;
            if y >= panel_top && x >= ACTIVITY_BAR_WIDTH {
                let index = ((y - panel_top) / PANEL_LINE_HEIGHT).floor();
                if index >= 0.0 {
                    let diags = self
                        .lsp
                        .client
                        .as_ref()
                        .map(|client| client.all_diagnostics())
                        .unwrap_or_default();
                    if let Some((path, diag)) = diags.get(index as usize).cloned() {
                        if self.editor.file_path.as_deref() != Some(path.as_path()) {
                            let _ = self.open_path(path);
                        }
                        let start = self.editor.rope.line_start_of(diag.line);
                        let col = diag.col.min(self.editor.rope.line_end_of(diag.line) - start);
                        self.editor.move_cursor_to(start + col);
                        self.editor.scroll_to_cursor();
                        self.show_status(&format!(
                            "跳到 {}:{}:{}",
                            self.editor.file_name,
                            diag.line + 1,
                            diag.col + 1
                        ));
                        self.window.request_redraw();
                        return true;
                    }
                }
            }
        }

        // 状态栏：点一下给出编码/换行/主题入口
        let status_top = self.renderer.size().height as f32 - STATUS_BAR_HEIGHT;
        if y >= status_top {
            let lf = matches!(self.editor.line_ending, mynova_core::LineEnding::Lf);
            self.context_items = vec![
                "编码（打开命令面板）".to_string(),
                format!("换行：{}（切换）", if lf { "LF" } else { "CRLF" }),
                "切换主题".to_string(),
                format!(
                    "Python：{}（切换）",
                    self.python_envs
                        .get(self.python_env_index)
                        .map(|env| env.label.as_str())
                        .unwrap_or("未探测")
                ),
            ];
            self.context_kind = 4;
            self.context_menu = Some(ContextMenuState {
                x: x.min(self.renderer.size().width as f32 - 160.0),
                y,
                selected: 0,
            });
            self.window.request_redraw();
            return true;
        }

        // 终端面板：鼠标上报优先，否则拖选文本
        if let Some(cell) = self.terminal_cell_at(x, y) {
            self.terminal.focused = true;
            if let Some((view_row, col)) = self.terminal_view_cell(x, y) {
                let mode = self
                    .terminal
                    .pty
                    .as_ref()
                    .map(|pty| pty.mouse_mode())
                    .unwrap_or(0);
                if mode != 0 {
                    self.terminal.mouse_button = 0;
                    if self.send_terminal_mouse(view_row, col, 0, false) {
                        return true;
                    }
                }
            }
            self.terminal.sel_anchor = Some(cell);
            self.terminal.selection = Some((cell, cell));
            self.terminal.dragging = true;
            self.window.request_redraw();
            return true;
        }

        // 水平滚动条
        if let Some((track_x, track_w, thumb_x, thumb_w)) = self.h_scrollbar_geometry() {
            let bar_y = self.content_bottom() - 9.0;
            if y >= bar_y
                && y <= bar_y + 9.0
                && x >= track_x
                && x <= track_x + track_w
            {
                let grab = if x >= thumb_x && x <= thumb_x + thumb_w {
                    x - thumb_x
                } else {
                    thumb_w / 2.0
                };
                self.h_scroll_drag = Some(grab);
                self.drag_h_scroll_to(x);
                return true;
            }
        }

        // 最右侧图标栏
        {
            let width = self.renderer.size().width as f32;
            if x >= width - RIGHT_RAIL_WIDTH && y > TOP_BAR_HEIGHT {
                let index = ((y - TOP_BAR_HEIGHT - 14.0) / 36.0).floor();
                if index >= 0.0 && index < 4.0 {
                    if index == 0.0 {
                        self.right_panel_visible = !self.right_panel_visible;
                    } else if index == 1.0 {
                        self.outline_items = mynova_core::outline(self.editor.rope.as_str());
                        self.content_mode = ContentMode::Outline;
                        self.right_panel_visible = true;
                        self.show_status("内容面板：大纲");
                    } else if index == 2.0 {
                        self.content_mode = ContentMode::Search;
                        self.right_panel_visible = true;
                        self.show_status("内容面板：搜索结果");
                    } else if index == 3.0 {
                        self.settings_modal = true;
                    } else {
                        self.show_status("该工具窗尚未实现");
                    }
                }
                self.window.request_redraw();
                return true;
            }
        }

        // 右侧工具窗：标题栏 × 折叠；面板区域吞掉点击
        if self.right_panel_visible {
            let width = self.renderer.size().width as f32;
            let panel_x = width - RIGHT_PANEL_WIDTH - RIGHT_RAIL_WIDTH;
            if x >= panel_x && y > TOP_BAR_HEIGHT {
                let panel_right = width - RIGHT_RAIL_WIDTH;
                if y <= TOP_BAR_HEIGHT + 34.0
                    && x >= panel_right - 36.0
                    && x < panel_right
                {
                    self.right_panel_visible = false;
                    self.show_status("已隐藏右侧面板");
                } else if y >= RIGHT_PANEL_LINES_TOP {
                    let row = ((y - RIGHT_PANEL_LINES_TOP) / RIGHT_PANEL_LINE_H).floor();
                    if row >= 0.0 {
                        self.activate_content_row(row as usize);
                    }
                }
                self.window.request_redraw();
                return true;
            }
        }

        // 左侧活动栏（项目/查找/运行/方案/设置）
        if x < ACTIVITY_BAR_WIDTH && y > TOP_BAR_HEIGHT {
            let index = ((y - TOP_BAR_HEIGHT - 14.0) / 40.0).floor();
            if index >= 0.0 && index < 5.0 {
                self.activate_activity(index as usize);
            }
            return true;
        }

        // 侧栏分隔线拖宽：左侧贴着活动栏右边，右侧贴着编辑区右边。
        if self.sidebar.visible && y > TOP_BAR_HEIGHT {
            let edge = if self.sidebar_right {
                self.sidebar_x()
            } else {
                ACTIVITY_BAR_WIDTH + self.sidebar_width
            };
            if sidebar_divider_hit(edge, x) {
                self.sidebar_drag = true;
                return true;
            }
        }

        // 侧栏优先：文件树/搜索结果行
        let sidebar_x = self.sidebar_x();
        if self.sidebar.visible && x >= sidebar_x && x < sidebar_x + self.sidebar_width {
            if y >= SIDEBAR_ROWS_TOP {
                let row = ((y - SIDEBAR_ROWS_TOP) / TREE_ROW_HEIGHT).floor();
                let max_rows = ((self.renderer.size().height as f32
                    - STATUS_BAR_HEIGHT
                    - SIDEBAR_ROWS_TOP)
                    / TREE_ROW_HEIGHT)
                    .floor();
                if row >= 0.0 && row < max_rows {
                    self.activate_sidebar_row(row as usize);
                }
            }
            return true;
        }

        // 顶栏：标签切换
        if y <= TOP_BAR_HEIGHT && !self.editor.is_find_mode {
            let titles = self.tab_titles();
            let local = ((x - TAB_START_X) / TAB_WIDTH).floor();
            if local >= 0.0 {
                let local = local as usize;
                let width = self.renderer.size().width as f32;
                if local < titles.len()
                    && TAB_START_X + (local as f32 + 1.0) * TAB_WIDTH <= width
                {
                    let index = (self.tab_scroll + local).min(self.tabs.len() - 1);
                    // 标签右侧 20px 是关闭按钮；更左边是切换。
                    let close_left = TAB_START_X + local as f32 * TAB_WIDTH + TAB_WIDTH - 20.0;
                    if x >= close_left {
                        self.switch_tab(index);
                        self.close_tab();
                    } else {
                        // 标签拖拽重排：按下记录，移动时交换。
                        self.tab_drag = Some(index);
                        self.switch_tab(index);
                    }
                }
            }
            return true;
        }

        // 行号槽折叠标记：点在标记区就折叠/展开该行开始的块（标记画 `-`/`+`）。
        if let Some(line) = self.fold_gutter_hit(x, y) {
            self.toggle_fold_start(line);
            return true;
        }

        // Alt+点击：在点击处加一个额外光标，不移动主光标（与 VSCode 一致）。
        // 按住继续拖动时，`alt_drag` 让每一行都得到同一个矩形选区。
        if self.modifiers.alt_key() && !self.modifiers.control_key() {
            if let Some(pos) = self.editor_hit(x, y) {
                self.terminal.focused = false;
                self.completion = None;
                self.context_menu = None;
                let line = self.editor.rope.line_at_pos(pos);
                let col = self.editor.rope.col_at_pos(pos);
                self.alt_drag = Some((line, col));
                self.mouse_anchor = Some(pos);
                self.mouse_dragging = true;
                self.drag_anchor_col = col;
                if self.editor.add_extra_cursor_at(pos) {
                    self.show_status("已添加光标");
                }
                self.window.request_redraw();
                return true;
            }
        }

        // 编辑区：单击定位 / 双击选词 / 三击选行
        if let Some(pos) = self.editor_hit(x, y) {
            self.alt_drag = None;
            self.terminal.focused = false;
            self.completion = None;
            self.context_menu = None;
            let now = std::time::Instant::now();
            let mut count = 1u8;
            if let Some((time, last_x, last_y)) = self.last_click {
                if now.duration_since(time) < std::time::Duration::from_millis(500)
                    && (x - last_x).abs() < 8.0
                    && (y - last_y).abs() < 8.0
                {
                    count = (self.click_count + 1).min(3);
                }
            }
            self.last_click = Some((now, x, y));
            self.click_count = count;
            if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
                eprintln!("CLICK count={count} pos={pos} ({x:.0},{y:.0})");
            }
            self.editor.move_cursor_to(pos);

            if count >= 3 {
                let start = self.editor.rope.line_start(pos);
                let end = self.editor.rope.line_end(pos);
                if end > start {
                    self.editor.selection.start = start;
                    self.editor.selection.end = end;
                }
            } else if count == 2 {
                let start = self.editor.rope.line_start(pos);
                let end = self.editor.rope.line_end(pos);
                let text = self.editor.rope.slice(start, end);
                let (word_start, word_end) = word_bounds(&text, pos - start);
                if word_end > word_start {
                    self.editor.move_cursor_to(start + word_end);
                    self.editor.selection.start = start + word_start;
                    self.editor.selection.end = start + word_end;
                }
            } else {
                self.mouse_anchor = Some(pos);
                self.mouse_dragging = true;
            }
            self.window.request_redraw();
            return true;
        }
        false
    }

    pub fn on_mouse_right_down(&mut self, x: f32, y: f32) -> bool {
        // 标签右键：关闭其他/关闭右侧/固定/关闭
        if y <= TOP_BAR_HEIGHT && !self.editor.is_find_mode {
            let local = ((x - TAB_START_X) / TAB_WIDTH).floor();
            if local >= 0.0 {
                let local = local as usize;
                let width = self.renderer.size().width as f32;
                if local < self.tab_titles().len()
                    && TAB_START_X + (local as f32 + 1.0) * TAB_WIDTH <= width
                {
                    let index = (self.tab_scroll + local).min(self.tabs.len() - 1);
                    self.switch_tab(index);
                    self.context_tab = Some(index);
                    let pinned = self.tabs[index].pinned;
                    self.context_items = vec![
                        "关闭其他标签".to_string(),
                        "关闭右侧标签".to_string(),
                        if pinned {
                            "取消固定".to_string()
                        } else {
                            "固定标签页".to_string()
                        },
                        "关闭".to_string(),
                    ];
                    self.context_kind = 3;
                    self.context_menu = Some(ContextMenuState {
                        x,
                        y,
                        selected: 0,
                    });
                    self.window.request_redraw();
                    return true;
                }
            }
        }
        // 侧栏文件树右键：新建/重命名/删除/刷新
        let sidebar_x = self.sidebar_x();
        if self.sidebar.visible
            && x >= sidebar_x
            && x < sidebar_x + self.sidebar_width
            && y >= SIDEBAR_ROWS_TOP
        {
            let row = ((y - SIDEBAR_ROWS_TOP) / TREE_ROW_HEIGHT).floor();
            let max_rows = ((self.renderer.size().height as f32
                - STATUS_BAR_HEIGHT
                - SIDEBAR_ROWS_TOP)
                / TREE_ROW_HEIGHT)
                .floor();
            if row >= 0.0 && row < max_rows && (row as usize) < self.sidebar.entries.len() {
                self.sidebar.selected = Some(row as usize);
                self.context_items = SIDEBAR_MENU_ITEMS.iter().map(|item| item.to_string()).collect();
                self.context_kind = 1;
                self.context_menu = Some(ContextMenuState {
                    x,
                    y,
                    selected: 0,
                });
                self.window.request_redraw();
                return true;
            }
        }
        if let Some(pos) = self.editor_hit(x, y) {
            // 右键点在已有选区内时保留选区，否则收起菜单前会先清掉要复制的内容
            let (start, end) = self.editor.selection.get_range();
            let inside_selection =
                !self.editor.selection.is_empty() && pos >= start && pos <= end;
            if !inside_selection {
                self.editor.move_cursor_to(pos);
            }
            self.context_items = CONTEXT_ITEMS.iter().map(|item| item.to_string()).collect();
            self.context_kind = 0;
            self.context_menu = Some(ContextMenuState {
                x,
                y,
                selected: 0,
            });
            self.window.request_redraw();
            return true;
        }
        false
    }

    fn context_menu_geometry(&self) -> Option<(f32, f32, f32, f32)> {
        let menu = self.context_menu.as_ref()?;
        let width = 140.0;
        let row_h = 24.0;
        let pad = 3.0;
        let height = self.context_items.len().max(1) as f32 * row_h + pad * 2.0;
        let panel_h = if self.panel.visible { PANEL_HEIGHT } else { 0.0 };
        let bottom = self.renderer.size().height as f32 - STATUS_BAR_HEIGHT - panel_h;
        let max_x = self.renderer.size().width as f32 - width - 4.0;
        let max_y = (bottom - height).max(TOP_BAR_HEIGHT + 2.0);
        let x = menu.x.min(max_x).max(4.0);
        let y = menu.y.clamp(TOP_BAR_HEIGHT + 2.0, max_y);
        Some((x, y, width, height))
    }

    fn handle_context_menu_click(&mut self, x: f32, y: f32) -> bool {
        let Some((menu_x, menu_y, width, height)) = self.context_menu_geometry() else {
            return false;
        };
        if x >= menu_x && x <= menu_x + width && y >= menu_y && y <= menu_y + height {
            let row_h = 24.0;
            let pad = 3.0;
            let index = ((y - menu_y - pad) / row_h).floor().max(0.0) as usize;
            if index < self.context_items.len() {
                if self.context_kind == 1 {
                    self.run_sidebar_action(index);
                } else if self.context_kind == 3 {
                    self.run_tab_action(index);
                } else if self.context_kind == 4 {
                    self.run_status_action(index);
                } else {
                    self.run_context_action(index);
                }
            }
            return true;
        }
        self.context_menu = None;
        false
    }

    fn run_status_action(&mut self, index: usize) {
        match index {
            0 => {
                self.palette = Some(PaletteState {
                    query: "编码".to_string(),
                    selected: 0,
                });
            }
            1 => {
                self.editor.line_ending = match self.editor.line_ending {
                    mynova_core::LineEnding::Lf => mynova_core::LineEnding::Crlf,
                    mynova_core::LineEnding::Crlf => mynova_core::LineEnding::Lf,
                };
                self.is_modified = true;
                self.update_title();
                self.show_status("已切换换行符（保存时生效）");
            }
            2 => self.toggle_theme(),
            3 => {
                if !self.python_envs.is_empty() {
                    self.python_env_index =
                        (self.python_env_index + 1) % self.python_envs.len();
                }
                self.show_status(&format!("Python 解释器：{}", self.python_interpreter()));
            }
            _ => {}
        }
        self.context_menu = None;
        self.window.request_redraw();
    }

    fn run_tab_action(&mut self, index: usize) {
        let Some(target) = self.context_tab else {
            self.context_menu = None;
            return;
        };
        if target >= self.tabs.len() {
            self.context_menu = None;
            self.context_tab = None;
            return;
        }
        match index {
            0 => {
                // 关闭其他：保留目标 + 固定 + 有未保存修改的标签
                let mut kept = Vec::new();
                let mut new_active = 0usize;
                for (i, tab) in self.tabs.drain(..).enumerate() {
                    let keep = i == target || tab.pinned || tab.modified;
                    if keep {
                        if i < target {
                            new_active += 1;
                        }
                        kept.push(tab);
                    }
                }
                self.tabs = kept;
                self.active = new_active.min(self.tabs.len().saturating_sub(1));
                self.switch_tab(self.active);
                self.show_status("已关闭其他标签（固定/未保存的保留）");
            }
            1 => {
                // 关闭右侧：保留固定与未保存
                let mut kept = Vec::new();
                for (i, tab) in self.tabs.drain(..).enumerate() {
                    if i > target && !tab.pinned && !tab.modified {
                        continue;
                    }
                    kept.push(tab);
                }
                self.tabs = kept;
                self.active = target.min(self.tabs.len().saturating_sub(1));
                self.switch_tab(self.active);
                self.show_status("已关闭右侧标签（固定/未保存的保留）");
            }
            2 => {
                self.tabs[target].pinned = !self.tabs[target].pinned;
                let pinned = self.tabs[target].pinned;
                self.switch_tab(target);
                self.show_status(if pinned {
                    "已固定标签页（不会随 Ctrl+W/关闭其他被关掉）"
                } else {
                    "已取消固定"
                });
            }
            3 => {
                self.switch_tab(target);
                self.close_tab();
            }
            _ => {}
        }
        self.context_menu = None;
        self.context_tab = None;
        self.window.request_redraw();
    }

    fn run_context_action(&mut self, index: usize) {        match index {
            0 => {
                self.clipboard = self.editor.get_selected_text();
                if !self.clipboard.is_empty() {
                    self.show_status("已复制");
                }
            }
            1 => {
                self.clipboard = self.editor.get_selected_text();
                self.editor.delete_selection();
                self.is_modified = true;
                self.update_title();
                self.show_status("已剪切");
            }
            2 => {
                let text = self.clipboard.clone();
                if !text.is_empty() {
                    self.editor.insert_text(&text);
                    self.is_modified = true;
                    self.update_title();
                    self.show_status("已粘贴");
                }
            }
            3 => {
                self.editor.select_all();
                self.show_status("全选");
            }
            _ => {}
        }
        self.context_menu = None;
    }

    fn run_sidebar_action(&mut self, index: usize) {
        match index {
            0 => self.tree_create(true),
            1 => self.tree_create(false),
            2 => {
                self.context_menu = None;
                self.start_rename();
            }
            3 => {
                self.context_menu = None;
                self.start_delete();
            }
            4 => {
                self.rebuild_tree();
                self.show_status("侧栏已刷新");
            }
            _ => {}
        }
        self.context_menu = None;
        self.window.request_redraw();
    }

    pub fn on_mouse_up(&mut self) {
        self.tab_drag = None;
        self.mouse_dragging = false;
        self.mouse_anchor = None;
        self.alt_drag = None;
        self.sidebar_drag = false;
        self.h_scroll_drag = None;
        self.terminal.dragging = false;
        self.terminal.sel_anchor = None;
        if self.terminal.mouse_button != 0 {
            let (x, y) = self.cursor_pos;
            if let Some((view_row, col)) = self.terminal_view_cell(x, y) {
                let button = self.terminal.mouse_button;
                self.send_terminal_mouse(view_row, col, button, true);
            }
            self.terminal.mouse_button = 0;
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        if let Some(from) = self.tab_drag {
            if y <= TOP_BAR_HEIGHT {
                let target = ((x - TAB_START_X) / TAB_WIDTH).floor();
                if target >= 0.0 {
                    let to = (self.tab_scroll + target as usize).min(self.tabs.len().saturating_sub(1));
                    if to < self.tabs.len() && to != from {
                        self.tabs.swap(from, to);
                        if self.active == from {
                            self.active = to;
                        } else if self.active == to {
                            self.active = from;
                        }
                        self.tab_drag = Some(to);
                        self.window.request_redraw();
                    }
                }
                return;
            }
        }
        if self.menu_open.is_some() {
            self.update_menu_hover(x, y);
            return;
        }
        self.update_hover(x, y);
        if let Some((view_row, col)) = self.terminal_view_cell(x, y) {
            let mode = self
                .terminal
                .pty
                .as_ref()
                .map(|pty| pty.mouse_mode())
                .unwrap_or(0);
            if mode == 1003 || (mode == 1002 && self.terminal.mouse_button != 0) {
                let code = 32 + self.terminal.mouse_button;
                if self.send_terminal_mouse(view_row, col, code, false) {
                    return;
                }
            }
        }
        if self.terminal.dragging {
            if let (Some(anchor), Some(cell)) =
                (self.terminal.sel_anchor, self.terminal_cell_at(x, y))
            {
                let selection = if anchor <= cell {
                    (anchor, cell)
                } else {
                    (cell, anchor)
                };
                self.terminal.selection = Some(selection);
                self.window.request_redraw();
            }
            return;
        }
        if self.sidebar_drag {
            let width = self.renderer.size().width as f32;
            self.sidebar_width =
                sidebar_width_after_drag(self.sidebar_right, x, width, self.right_dock_width());
            self.window.request_redraw();
            return;
        }
        if self.h_scroll_drag.is_some() {
            self.drag_h_scroll_to(x);
            return;
        }
        if !self.mouse_dragging {
            return;
        }
        // Alt+拖拽：把矩形选区广播到锚点行与当前行之间的每一行。
        if let Some((anchor_line, anchor_col)) = self.alt_drag {
            if let Some(pos) = self.editor_hit(x, y) {
                let line = self.editor.rope.line_at_pos(pos);
                let col = self.editor.rope.col_at_pos(pos);
                self.editor
                    .column_block_select(anchor_line, anchor_col, line, col);
                self.window.request_redraw();
                return;
            }
        }
        let Some(anchor) = self.mouse_anchor else {
            return;
        };
        let Some(pos) = self.editor_hit(x, y) else {
            return;
        };
        self.editor.move_cursor_to(pos);
        let target_col = self.editor.cursor.col;
        self.editor
            .broadcast_column_selection(self.drag_anchor_col, target_col);
        if pos != anchor {
            self.editor.selection.start = anchor;
            self.editor.selection.end = pos;
        }
        self.window.request_redraw();
    }

    pub fn on_mouse_wheel(&mut self, lines: f32) {
        if lines == 0.0 {
            return;
        }
        let (mx, my) = self.cursor_pos;
        if my <= TOP_BAR_HEIGHT && !self.editor.is_find_mode {
            let max = self
                .tabs
                .len()
                .saturating_sub(self.tab_capacity());
            if lines > 0.0 {
                self.tab_scroll = (self.tab_scroll + 1).min(max);
            } else {
                self.tab_scroll = self.tab_scroll.saturating_sub(1);
            }
            let _ = mx;
            self.window.request_redraw();
            return;
        }
        // 终端面板：滚轮回看历史 / 鼠标上报
        let (mx, my) = self.cursor_pos;
        if self.terminal_panel_hovered(mx, my) {
            if let Some((view_row, col)) = self.terminal_view_cell(mx, my) {
                let mode = self
                    .terminal
                    .pty
                    .as_ref()
                    .map(|pty| pty.mouse_mode())
                    .unwrap_or(0);
                if mode != 0 {
                    let code = if lines > 0.0 { 64 } else { 65 };
                    if self.send_terminal_mouse(view_row, col, code, false) {
                        return;
                    }
                }
            }
            let history = self
                .terminal
                .pty
                .as_ref()
                .map(|pty| pty.history_len())
                .unwrap_or(0);
            let delta = lines.round() as isize * 3;
            let next = self.terminal.scroll_back as isize + delta;
            self.terminal.scroll_back = next.clamp(0, history as isize) as usize;
            self.window.request_redraw();
            return;
        }
        if self.modifiers.shift_key() {
            let delta = lines.round() * 40.0;
            self.scroll_x = (self.scroll_x - delta).max(0.0);
            self.window.request_redraw();
            return;
        }
        let total = self.editor.rope.line_count();
        let visible = self.visible_lines().max(1);
        let max_scroll = total.saturating_sub(visible) as isize;
        let delta = lines.round() as isize;
        let next = self.editor.scroll_offset as isize - delta * 3;
        self.editor.scroll_offset = next.clamp(0, max_scroll) as usize;
        self.window.request_redraw();
    }

    /// 屏幕坐标 → 文档字符下标。
    fn editor_hit(&mut self, x: f32, y: f32) -> Option<usize> {
        let content_bottom = self.content_bottom();
        if y < EDITOR_TOP || y >= content_bottom {
            return None;
        }
        if x < ACTIVITY_BAR_WIDTH || x >= self.editor_right_x() {
            return None;
        }
        let total = self.editor.rope.line_count();
        let row = ((y - EDITOR_TOP) / self.renderer.body_line_height()).floor() as usize;
        let vis = self.visible_line_indices();
        let line_index = *vis.get(self.editor.scroll_offset + row)?;
        if line_index >= total {
            return None;
        }
        let start = self.editor.rope.line_start_of(line_index);
        let end = self.editor.rope.line_end_of(line_index);
        let text = self.editor.rope.slice(start, end);
        let origin = self
            .renderer
            .text_origin_x(self.editor_sidebar_width(), total);
        let advances: Vec<f32> = text
            .chars()
            .map(|ch| self.renderer.char_advance(ch))
            .collect();
        let col = column_at_x(&advances, x - origin + self.scroll_x);
        Some(start + col)
    }

    fn visible_sidebar_width(&self) -> f32 {
        if self.sidebar.visible {
            self.sidebar_width
        } else {
            0.0
        }
    }

    /// 右侧工具窗总宽（Content 面板 + 图标栏）；菜单打开时 Content 面板不画，与 build_frame 一致。
    fn right_dock_width(&self) -> f32 {
        let panel = if self.right_panel_visible && self.menu_open.is_none() {
            RIGHT_PANEL_WIDTH
        } else {
            0.0
        };
        panel + RIGHT_RAIL_WIDTH
    }

    /// 编辑区左侧实际让出的宽度：侧栏在右侧时不再挤占编辑区左侧。
    fn editor_sidebar_width(&self) -> f32 {
        if self.sidebar_right {
            0.0
        } else {
            self.visible_sidebar_width()
        }
    }

    /// 侧栏左边界 x（侧栏在右时贴着右侧工具窗的左边；与 renderer 的 layout_columns 一致）。
    fn sidebar_x(&self) -> f32 {
        let width = self.renderer.size().width as f32;
        if self.sidebar_right {
            (width - self.right_dock_width() - self.visible_sidebar_width())
                .max(ACTIVITY_BAR_WIDTH)
        } else {
            ACTIVITY_BAR_WIDTH
        }
    }

    /// 编辑区右边界 x。
    fn editor_right_x(&self) -> f32 {
        let width = self.renderer.size().width as f32;
        let sidebar_right_w = if self.sidebar_right {
            self.visible_sidebar_width()
        } else {
            0.0
        };
        (width - self.right_dock_width() - sidebar_right_w).max(ACTIVITY_BAR_WIDTH)
    }

    /// 点击是否落在行号槽的折叠标记区；命中返回 0-based 行号。
    fn fold_gutter_hit(&self, x: f32, y: f32) -> Option<usize> {
        if y < EDITOR_TOP || y >= self.content_bottom() {
            return None;
        }
        let (left, right) = self
            .renderer
            .fold_marker_bounds(self.editor_sidebar_width());
        if x < left - 2.0 || x > right + 2.0 {
            return None;
        }
        let row = ((y - EDITOR_TOP) / self.renderer.body_line_height()).floor() as usize;
        let vis = self.visible_line_indices();
        vis.get(self.editor.scroll_offset + row).copied()
    }

    fn content_bottom(&self) -> f32 {
        let panel_h = if self.panel.visible { PANEL_HEIGHT } else { 0.0 };
        self.renderer.size().height as f32 - STATUS_BAR_HEIGHT - panel_h
    }



    /// 鼠标上报：返回是否已把事件发给程序。
    fn send_terminal_mouse(&mut self, view_row: usize, col: usize, button: u8, release: bool) -> bool {
        let Some(pty) = self.terminal.pty.as_ref() else {
            return false;
        };
        if pty.mouse_mode() == 0 {
            return false;
        }
        let sequence = pty.encode_mouse(button, col, view_row, release);
        pty.send(&sequence);
        self.window.request_redraw();
        true
    }



    fn max_line_width(&mut self, total_lines: usize) -> f32 {
        let visible = self.visible_lines().max(1);
        let first = self
            .editor
            .scroll_offset
            .min(total_lines.saturating_sub(1));
        let last = (first + visible).min(total_lines.max(1));
        let mut max_width = 0.0f32;
        for index in first..last {
            let start = self.editor.rope.line_start_of(index);
            let end = self.editor.rope.line_end_of(index);
            let text = self.editor.rope.slice(start, end);
            let width = self.renderer.measure_text(&text);
            max_width = max_width.max(width);
        }
        max_width + 20.0
    }

    /// (track_x, track_w, thumb_x, thumb_w)
    fn h_scrollbar_geometry(&mut self) -> Option<(f32, f32, f32, f32)> {
        let total = self.editor.rope.line_count();
        let origin = self
            .renderer
            .text_origin_x(self.editor_sidebar_width(), total);
        let sidebar_right_w = if self.sidebar_right {
            self.visible_sidebar_width()
        } else {
            0.0
        };
        let panel_w = self.right_dock_width() + sidebar_right_w;
        let view_w = (self.renderer.size().width as f32 - origin - panel_w - 12.0).max(40.0);
        let content_w = self.max_line_width(total);
        if content_w <= view_w + 1.0 {
            return None;
        }
        let max_scroll = content_w - view_w;
        let thumb_w = (view_w / content_w * view_w).max(30.0);
        let thumb_x = origin + (self.scroll_x / max_scroll) * (view_w - thumb_w);
        Some((origin, view_w, thumb_x, thumb_w))
    }

    fn drag_h_scroll_to(&mut self, x: f32) {
        let Some((track_x, track_w, _thumb_x, thumb_w)) = self.h_scrollbar_geometry() else {
            return;
        };
        let grab = self.h_scroll_drag.unwrap_or(thumb_w / 2.0);
        let total = self.editor.rope.line_count();
        let origin = self
            .renderer
            .text_origin_x(self.editor_sidebar_width(), total);
        let sidebar_right_w = if self.sidebar_right {
            self.visible_sidebar_width()
        } else {
            0.0
        };
        let panel_w = self.right_dock_width() + sidebar_right_w;
        let view_w = (self.renderer.size().width as f32 - origin - panel_w - 12.0).max(40.0);
        let max_scroll = (self.max_line_width(total) - view_w).max(1.0);
        self.scroll_x = scroll_for_drag(track_x, track_w, thumb_w, grab, x, max_scroll);
        self.window.request_redraw();
    }

    fn apply_conflict(&mut self, action: usize) {
        self.conflict_modal = false;
        let Some(path) = self.editor.file_path.clone() else {
            return;
        };
        match action {
            0 => {
                // 覆盖：跳过 mtime 校验强制写入
                match crate::fileio::write_file(
                    &path,
                    self.editor.rope.as_str(),
                    self.editor.encoding,
                    self.editor.line_ending,
                    None,
                ) {
                    Ok(mtime) => {
                        self.editor.disk_modified = Some(mtime);
                        self.is_modified = false;
                        self.saved_text = Some(self.editor.rope.to_string());
                        self.update_title();
                        self.show_status("已覆盖外部修改");
                    }
                    Err(err) => self.show_status(&format!("覆盖失败: {err}")),
                }
            }
            1 => {
                // 重载：丢弃本地修改，读回磁盘内容
                match crate::fileio::read_file(&path) {
                    Ok(loaded) => {
                        self.editor.set_text(&loaded.text);
                        self.editor.encoding = loaded.encoding;
                        self.editor.line_ending = loaded.line_ending;
                        self.editor.disk_modified = loaded.modified;
                        self.is_modified = false;
                        self.saved_text = Some(self.editor.rope.to_string());
                        self.update_title();
                        self.show_status("已从磁盘重载");
                    }
                    Err(err) => self.show_status(&format!("重载失败: {err}")),
                }
            }
            _ => self.show_status("已取消保存"),
        }
        self.window.request_redraw();
    }

    fn selected_tree_entry(&self) -> Option<TreeEntry> {
        if self.sidebar.search_mode || !self.sidebar.visible {
            return None;
        }
        self.sidebar
            .entries
            .get(self.sidebar.selected?)
            .cloned()
    }

    fn start_rename(&mut self) -> bool {
        let Some(entry) = self.selected_tree_entry() else {
            self.show_status("请先在侧栏选中一个文件");
            return false;
        };
        self.rename_target = Some((entry.path, entry.name));
        self.show_status("重命名：输入新名字，Enter 确认 / Esc 取消");
        self.window.request_redraw();
        true
    }

    fn start_delete(&mut self) -> bool {
        let Some(entry) = self.selected_tree_entry() else {
            return false;
        };
        self.delete_target = Some(entry.path);
        self.show_status("确认删除？Enter 删除 / Esc 取消");
        self.window.request_redraw();
        true
    }

    fn commit_rename(&mut self) {
        let Some((old_path, name)) = self.rename_target.take() else {
            return;
        };
        let name = name.trim();
        if name.is_empty() {
            self.show_status("名字不能为空");
            return;
        }
        let Some(parent) = old_path.parent() else {
            return;
        };
        let new_path = parent.join(name);
        match std::fs::rename(&old_path, &new_path) {
            Ok(()) => {
                if self.editor.file_path.as_deref() == Some(old_path.as_path()) {
                    self.editor.file_path = Some(new_path.clone());
                    self.editor.file_name = name.to_string();
                }
                for tab in &mut self.tabs {
                    if let Some(editor) = &mut tab.editor {
                        if editor.file_path.as_deref() == Some(old_path.as_path()) {
                            editor.file_path = Some(new_path.clone());
                            editor.file_name = name.to_string();
                        }
                    }
                    if tab.path.as_deref() == Some(old_path.as_path()) {
                        tab.path = Some(new_path.clone());
                        tab.name = name.to_string();
                    }
                }
                self.rebuild_tree();
                self.update_title();
                self.show_status("已重命名");
            }
            Err(err) => self.show_status(&format!("重命名失败: {err}")),
        }
        self.window.request_redraw();
    }

    fn commit_delete(&mut self) {
        let Some(path) = self.delete_target.take() else {
            return;
        };
        let result = if path.is_dir() {
            std::fs::remove_dir(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match result {
            Ok(()) => {
                self.rebuild_tree();
                self.show_status("已删除");
            }
            Err(err) => self.show_status(&format!("删除失败: {err}")),
        }
        self.window.request_redraw();
    }

    pub fn set_selfcheck(&mut self, ok: bool, distro: &str) {        self.status_suffix = if ok {
            format!("WSL {distro} 可用")
        } else {
            format!("WSL {distro} 不可用（top 需导入）")
        };
        self.window.request_redraw();
    }

    /// 2 秒轮询一次打开中的文件，检测外部修改（保存冲突仍由 mtime 拒绝兜底）。
    fn poll_external_changes(&mut self) {
        if self.last_watch.elapsed() < std::time::Duration::from_secs(2) {
            return;
        }
        self.last_watch = std::time::Instant::now();
        let check = |editor: &Editor| {
            editor
                .file_path
                .as_ref()
                .zip(editor.disk_modified)
                .and_then(|(path, expected)| {
                    if external_change(path, expected) {
                        Some(path.display().to_string())
                    } else {
                        None
                    }
                })
        };
        let mut changed = check(&self.editor);
        if changed.is_none() {
            for (index, tab) in self.tabs.iter().enumerate() {
                if index == self.active {
                    continue;
                }
                if let Some(editor) = &tab.editor {
                    if let Some(path) = check(editor) {
                        changed = Some(path);
                        break;
                    }
                }
            }
        }
        self.external_note = changed
            .map(|path| format!("外部已修改: {path}"))
            .unwrap_or_default();
    }

    /// 跨显示器/缩放变化：重建 surface 配置并按新尺寸重新布局。
    pub fn on_scale_changed(&mut self) {
        let size = self.window.inner_size();
        self.renderer.resize(size);
        self.resize_terminal();
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    pub fn on_window_resized(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        self.renderer.resize(size);
        self.resize_terminal();
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }


    fn select_all_occurrences(&mut self) {
        let mut query = self.editor.get_selected_text();
        if query.is_empty() {
            let line = self.editor.current_line_text();
            let chars: Vec<char> = line.chars().collect();
            let col = self.editor.cursor.col.min(chars.len());
            let is_word = |c: char| c.is_alphanumeric() || c == '_';
            let mut start = col;
            while start > 0 && is_word(chars[start - 1]) {
                start -= 1;
            }
            let mut end = col;
            while end < chars.len() && is_word(chars[end]) {
                end += 1;
            }
            if start == end {
                self.show_status("Ctrl+Shift+L：先把光标放在标识符上，或选中要同步编辑的文本");
                return;
            }
            query = chars[start..end].iter().collect();
        }
        let n = self.editor.select_all_occurrences(&query);
        if n > 1 {
            self.show_status(&format!(
                "已选中 {n} 处 \"{query}\"，直接输入即可同步替换；Esc 取消多光标"
            ));
        } else if n == 1 {
            self.show_status(&format!("只找到 1 处 \"{query}\""));
        } else {
            self.show_status(&format!("没有找到 \"{query}\""));
        }
        self.window.request_redraw();
    }

    fn modified_tab_count(&self) -> usize {
        let mut count = usize::from(self.is_modified);
        for (index, tab) in self.tabs.iter().enumerate() {
            if index != self.active && tab.modified {
                count += 1;
            }
        }
        count
    }

    /// 关闭窗口：有未保存修改时弹模态框，返回 true 表示可以立即退出。
    pub fn request_close(&mut self) -> bool {
        if self.modified_tab_count() == 0 {
            return true;
        }
        self.close_confirm = true;
        self.close_selected = 0;
        self.show_status("有未保存修改：Enter 保存并退出 / 不保存 / 取消");
        self.window.request_redraw();
        false
    }

    pub fn take_exit_request(&mut self) -> bool {
        let requested = self.exit_requested;
        self.exit_requested = false;
        requested
    }

    fn save_all(&mut self) -> bool {
        if self.is_modified {
            if self.editor.file_path.is_none() {
                self.show_status("有未保存的新文件，请先另存再退出");
                return false;
            }
            if let Err(err) = self.save_file() {
                self.show_status(&format!("保存失败: {err}"));
                return false;
            }
        }
        let mut error: Option<String> = None;
        for index in 0..self.tabs.len() {
            if index == self.active || !self.tabs[index].modified {
                continue;
            }
            let Some(editor) = self.tabs[index].editor.as_mut() else {
                continue;
            };
            let Some(path) = editor.file_path.clone() else {
                error = Some("有未保存的新文件，请先另存再退出".to_string());
                break;
            };
            match crate::fileio::write_file(
                &path,
                editor.rope.as_str(),
                editor.encoding,
                editor.line_ending,
                editor.disk_modified,
            ) {
                Ok(mtime) => {
                    editor.disk_modified = Some(mtime);
                    self.tabs[index].modified = false;
                }
                Err(err) => {
                    error = Some(format!("保存失败: {err}"));
                    break;
                }
            }
        }
        if let Some(error) = error {
            self.show_status(&error);
            return false;
        }
        true
    }

    fn confirm_close(&mut self, action: usize) {
        self.close_confirm = false;
        match action {
            0 => {
                if self.save_all() {
                    self.exit_requested = true;
                }
            }
            1 => self.exit_requested = true,
            _ => self.show_status("已取消退出"),
        }
        self.window.request_redraw();
    }

    pub fn set_modifiers(&mut self, modifiers: ModifiersState) {
        self.modifiers = modifiers;
    }

    // ── 侧栏：文件树 / 项目搜索 ─────────────────────────────────

    fn refresh_git_at(&mut self, root: &std::path::Path) {
        self.git_summary = crate::git::status(root).ok().map(|s| {
            if s.entries.is_empty() {
                format!("⎇ {}", s.branch)
            } else {
                format!("⎇ {} ±{}", s.branch, s.entries.len())
            }
        });
    }

    /// 执行「Git 提交」模态里输入的信息，并刷新状态栏摘要。
    ///
    /// 失败时保留模态与输入，用户可以直接再按 Enter 重试（例如先配置 user.email）。
    fn commit_git_message(&mut self) {
        let root = self
            .editor
            .file_path
            .as_ref()
            .and_then(|path| path.parent())
            .map(|parent| parent.to_path_buf());
        let Some(root) = root else {
            self.git_commit_modal = false;
            self.show_status("当前文件没有磁盘路径，无法提交");
            self.window.request_redraw();
            return;
        };
        match crate::git::commit_all(&root, &self.git_commit_message) {
            Ok(out) => {
                self.git_commit_modal = false;
                self.refresh_git_at(&root);
                let summary = out
                    .lines()
                    .next()
                    .map(str::to_string)
                    .unwrap_or_else(|| "提交成功".to_string());
                self.show_status(&format!("已提交：{summary}"));
            }
            Err(err) => self.show_status(&format!("提交失败：{err}")),
        }
        self.window.request_redraw();
    }

    /// 设置模态的按钮动作（鼠标点击与键盘 Enter 共用）。
    fn activate_setting(&mut self, index: usize) {
        self.settings_selected = index.min(SETTINGS_BUTTONS - 1);
        match self.settings_selected {
            0 => self.toggle_theme(),
            1 => {
                self.format_on_save = !self.format_on_save;
                self.save_session();
            }
            2 => {
                self.sidebar_right = !self.sidebar_right;
                self.show_status(if self.sidebar_right {
                    "侧栏位置：右侧"
                } else {
                    "侧栏位置：左侧"
                });
                self.save_session();
            }
            _ => self.settings_modal = false,
        }
        self.window.request_redraw();
    }

    // ── 调试（DAP）──────────────────────────────────────────────





    fn remove_run_selected(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            return;
        };
        let Some(run) = self.runs.get(self.run_selected).cloned() else {
            return;
        };
        match crate::run::remove(&root, &run.id) {
            Ok(true) => {
                self.runs = crate::run::load_all(&root);
                self.run_selected = self.run_selected.min(self.runs.len().saturating_sub(1));
                self.run_detail = false;
                self.show_status(&format!("已删除运行记录：{}", run.id));
            }
            Ok(false) => self.show_status("运行记录已不存在"),
            Err(err) => self.show_status(&format!("删除运行记录失败：{err}")),
        }
        self.window.request_redraw();
    }


    fn export_scheme_selected(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            return;
        };
        let Some(scheme) = self.schemes.get(self.scheme_selected).cloned() else {
            return;
        };
        match crate::scheme::export(&root, &scheme) {
            Ok(path) => self.show_status(&format!("已导出方案：{}", path.display())),
            Err(err) => self.show_status(&format!("导出方案失败：{err}")),
        }
        self.window.request_redraw();
    }

    fn export_run_selected(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            return;
        };
        let Some(run) = self.runs.get(self.run_selected).cloned() else {
            return;
        };
        match crate::run::export(&root, &run) {
            Ok(path) => self.show_status(&format!("已导出运行记录：{}", path.display())),
            Err(err) => self.show_status(&format!("导出运行记录失败：{err}")),
        }
        self.window.request_redraw();
    }










    /// WASM 沙箱演示：跑内置 DEMO_WAT（燃料上限、无 WASI、只暴露 mynova.log）。
    fn run_wasm_demo(&mut self) {
        let outcome = mynova_wasm::Sandbox::new()
            .and_then(|sandbox| sandbox.run_wat(mynova_wasm::DEMO_WAT, "demo", &[]));
        match outcome {
            Ok(outcome) => {
                self.wasm_value = Some(outcome.value);
                self.wasm_logs = outcome.logs.clone();
                let mut lines = vec![
                    format!(
                        "沙箱：Wasmtime（fuel={}，无 WASI，只暴露 mynova.log）",
                        mynova_wasm::DEFAULT_FUEL
                    ),
                    format!("demo() = {}", outcome.value),
                ];
                for log in &outcome.logs {
                    lines.push(format!("log: {log}"));
                }
                self.wasm_lines = Some(lines);
                self.show_status(&format!("WASM 沙箱：demo() = {}", outcome.value));
            }
            Err(err) => {
                self.wasm_value = None;
                self.wasm_logs.clear();
                self.wasm_lines = Some(vec![format!("WASM 沙箱失败：{err:#}")]);
                self.show_status("WASM 沙箱执行失败");
            }
        }
        self.panel.visible = true;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.window.request_redraw();
    }

    /// Notebook 演示：解析内置 nbformat 4 文档，逐个代码单元交给 Python 内核执行。
    /// 打开 `.ipynb`（`MYNOVA_NOTEBOOK` 或文件对话框）并执行全部代码单元。
    /// 把 `.ipynb` 当普通 JSON 文本在编辑器里打开（可编辑/保存，但还没有单元格 UI）。
    fn edit_notebook_raw(&mut self) {
        let path = match std::env::var("MYNOVA_NOTEBOOK") {
            Ok(path) if !path.trim().is_empty() => std::path::PathBuf::from(path),
            _ => match rfd::FileDialog::new()
                .add_filter("Jupyter Notebook", &["ipynb"])
                .pick_file()
            {
                Some(path) => path,
                None => return,
            },
        };
        if self.open_path(path).is_err() {
            self.show_status("打开 Notebook 原始 JSON 失败");
        }
        self.window.request_redraw();
    }

    fn notebook_cells(&self) -> Option<Vec<mynova_notebook::Cell>> {
        let source = self.notebook_source.as_ref()?;
        if source.trim_start().starts_with('{') {
            mynova_notebook::Notebook::parse(source)
                .ok()
                .map(|notebook| notebook.cells)
        } else {
            Some(mynova_notebook::parse_percent(source))
        }
    }

    fn notebook_output_path(&self, default_name: &str) -> Option<std::path::PathBuf> {
        if let Ok(path) = std::env::var("MYNOVA_NOTEBOOK_OUT") {
            if !path.trim().is_empty() {
                return Some(std::path::PathBuf::from(path));
            }
        }
        rfd::FileDialog::new()
            .set_file_name(default_name)
            .save_file()
    }

    fn save_notebook_as_py(&mut self) {
        let Some(cells) = self.notebook_cells() else {
            self.show_status("先执行一次「Notebook：打开」再另存为");
            return;
        };
        let Some(path) = self.notebook_output_path("notebook.py") else {
            return;
        };
        let text = mynova_notebook::serialize_percent(&cells);
        match std::fs::write(&path, text) {
            Ok(()) => self.show_status(&format!("Notebook 已另存为：{}", path.display())),
            Err(err) => self.show_status(&format!("另存为失败：{err}")),
        }
        self.window.request_redraw();
    }

    fn export_notebook_ipynb(&mut self) {
        let Some(cells) = self.notebook_cells() else {
            self.show_status("先执行一次「Notebook：打开」再导出");
            return;
        };
        let Some(path) = self.notebook_output_path("notebook.ipynb") else {
            return;
        };
        let notebook = mynova_notebook::Notebook { cells };
        match notebook.to_json().and_then(|text| {
            std::fs::write(&path, text)
                .map_err(|err| anyhow::anyhow!("写入失败：{err}"))
        }) {
            Ok(()) => self.show_status(&format!("Notebook 已导出：{}", path.display())),
            Err(err) => self.show_status(&format!("导出失败：{err:#}")),
        }
        self.window.request_redraw();
    }

    fn parse_notebook_cells(&self, source: &str) -> Option<Vec<mynova_notebook::Cell>> {
        if source.trim_start().starts_with('{') {
            mynova_notebook::Notebook::parse(source)
                .ok()
                .map(|notebook| notebook.cells)
        } else {
            Some(mynova_notebook::parse_percent(source))
        }
    }

    fn refresh_notebook_panel(&mut self) {
        let Some(cells) = self.notebook_cell_list.clone() else {
            return;
        };
        let mut lines = vec![format!(
            "单元 {}/{}：↑/↓ 选择，Enter 运行，Shift+Enter 下一格，Alt+↑/↓ 移动",
            (self.notebook_selected + 1).min(cells.len().max(1)),
            cells.len()
        )];
        for (index, cell) in cells.iter().enumerate() {
            let marker = if index == self.notebook_selected { ">" } else { " " };
            let kind = match cell.kind {
                mynova_notebook::CellKind::Code => "code",
                mynova_notebook::CellKind::Markdown => "markdown",
                mynova_notebook::CellKind::Raw => "raw",
            };
            let first = cell
                .source
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .trim();
            lines.push(format!("{marker} {} [{kind}] {first}", index + 1));
        }
        if !self.notebook_outputs.is_empty() {
            lines.push("输出（Z 折叠/展开）：".to_string());
            let limit = if self.notebook_output_collapsed {
                1.min(self.notebook_outputs.len())
            } else {
                self.notebook_outputs.len()
            };
            for output in self.notebook_outputs.iter().take(limit) {
                lines.push(format!("  {output}"));
            }
            if self.notebook_output_collapsed && self.notebook_outputs.len() > limit {
                lines.push(format!(
                    "  … 已折叠 {} 行（按 Z 展开）",
                    self.notebook_outputs.len() - limit
                ));
            }
        }
        self.notebook_lines = Some(lines);
    }

    fn ensure_notebook_kernel(&mut self) -> bool {
        if self.notebook_kernel.is_some() {
            return true;
        }
        let python = self.python_interpreter();
        let script = std::env::var("MYNOVA_NOTEBOOK_KERNEL")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("tools/notebook_kernel.py"));
        match mynova_notebook::Kernel::start(&python, &script) {
            Ok(kernel) => {
                self.notebook_kernel = Some(kernel);
                true
            }
            Err(err) => {
                self.show_status(&format!("Notebook 内核启动失败：{err:#}"));
                false
            }
        }
    }

    fn run_notebook_cell(&mut self) {
        let Some(cells) = self.notebook_cell_list.clone() else {
            self.show_status("先打开一个 Notebook");
            return;
        };
        let Some(cell) = cells.get(self.notebook_selected) else {
            return;
        };
        if cell.kind != mynova_notebook::CellKind::Code {
            self.show_status("当前选中的不是代码单元");
            return;
        }
        if !self.ensure_notebook_kernel() {
            return;
        }
        let source = cell.source.clone();
        let index = self.notebook_selected + 1;
        let result = match self.notebook_kernel.as_mut() {
            Some(kernel) => kernel.execute(&source),
            None => return,
        };
        match result {
            Ok(output) => {
                if !output.stdout.trim().is_empty() {
                    self.notebook_outputs.push(output.stdout.trim().to_string());
                }
                if let Some(value) = output.result {
                    self.notebook_outputs.push(value);
                }
                if let Some(error) = output.error {
                    self.notebook_outputs
                        .push(format!("error: {}", error.lines().last().unwrap_or(&error)));
                }
                self.show_status(&format!("Notebook：单元 {index} 执行完成"));
            }
            Err(err) => self.show_status(&format!("Notebook 单元执行失败：{err:#}")),
        }
        self.refresh_notebook_panel();
        self.panel.visible = true;
        self.window.request_redraw();
    }

    fn notebook_doc_mtime(&self) -> Option<std::time::SystemTime> {
        self.notebook_doc
            .as_ref()
            .and_then(|doc| std::fs::metadata(doc).ok())
            .and_then(|meta| meta.modified().ok())
    }

    /// 轮询源文件 mtime：MCP/外部编辑后自动重载（不重跑内核）。
    fn poll_notebook_file(&mut self) {
        let Some(doc) = self.notebook_doc.clone() else {
            return;
        };
        let now = std::time::Instant::now();
        if let Some(last) = self.notebook_poll_at {
            if now.duration_since(last) < std::time::Duration::from_millis(500) {
                return;
            }
        }
        self.notebook_poll_at = Some(now);
        let modified = self.notebook_doc_mtime();
        if modified.is_some() && modified != self.notebook_doc_modified {
            self.notebook_doc_modified = modified;
            if let Ok(text) = std::fs::read_to_string(&doc) {
                if self.notebook_source.as_deref() != Some(text.as_str()) {
                    self.notebook_source = Some(text.clone());
                    self.notebook_cell_list = self.parse_notebook_cells(&text);
                    let count = self
                        .notebook_cell_list
                        .as_ref()
                        .map(|cells| cells.len())
                        .unwrap_or(0);
                    self.notebook_selected = self.notebook_selected.min(count.saturating_sub(1));
                    self.refresh_notebook_panel();
                    self.show_status("Notebook：检测到文件变化，已重新加载");
                }
            }
        }
        self.poll_notebook_sidecar(&doc);
    }

    /// MCP/外部 run 写出的 sidecar 变化时，把输出载入面板。
    fn poll_notebook_sidecar(&mut self, doc: &std::path::Path) {
        let sidecar = mynova_notebook::sidecar_path(doc);
        let at = std::fs::metadata(&sidecar)
            .ok()
            .and_then(|meta| meta.modified().ok());
        if at.is_none() || at == self.notebook_sidecar_at {
            return;
        }
        self.notebook_sidecar_at = at;
        let Ok(text) = std::fs::read_to_string(&sidecar) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        let outputs: Vec<String> = value["outputs"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if outputs.is_empty() || outputs == self.notebook_outputs {
            return;
        }
        self.notebook_outputs = outputs;
        self.refresh_notebook_panel();
        self.show_status("Notebook：已载入外部/MCP 输出");
    }

    /// 把当前 cells 按源格式写回 `notebook_doc`。
    fn persist_notebook_cells(&mut self) -> bool {
        let Some(doc) = self.notebook_doc.clone() else {
            self.show_status("当前 Notebook 没有源文件（演示模式）");
            return false;
        };
        let Some(cells) = self.notebook_cell_list.clone() else {
            self.show_status("先打开一个 Notebook");
            return false;
        };
        let text = if doc.extension().map(|ext| ext == "ipynb").unwrap_or(false) {
            match (mynova_notebook::Notebook {
                cells: cells.clone(),
            })
            .to_json()
            {
                Ok(text) => text,
                Err(err) => {
                    self.show_status(&format!("Notebook 序列化失败：{err:#}"));
                    return false;
                }
            }
        } else {
            mynova_notebook::serialize_percent(&cells)
        };
        if let Err(err) = std::fs::write(&doc, &text) {
            self.show_status(&format!("Notebook 写回失败：{err}"));
            return false;
        }
        self.notebook_source = Some(text);
        self.notebook_doc_modified = self.notebook_doc_mtime();
        self.notebook_cells = cells.len();
        self.refresh_notebook_panel();
        true
    }

    fn notebook_save_back(&mut self) {
        if self.persist_notebook_cells() {
            self.show_status("Notebook：已保存回源文件");
        }
        self.window.request_redraw();
    }

    fn notebook_add_cell(&mut self) {
        let Some(cells) = self.notebook_cell_list.as_mut() else {
            self.show_status("先打开一个 Notebook");
            return;
        };
        let insert = (self.notebook_selected + 1).min(cells.len());
        cells.insert(
            insert,
            mynova_notebook::Cell {
                kind: mynova_notebook::CellKind::Code,
                source: String::new(),
            },
        );
        self.notebook_selected = insert;
        if self.persist_notebook_cells() {
            self.show_status("Notebook：已新增代码 cell");
        }
        self.window.request_redraw();
    }

    fn notebook_delete_cell(&mut self) {
        let Some(cells) = self.notebook_cell_list.as_mut() else {
            self.show_status("先打开一个 Notebook");
            return;
        };
        if cells.is_empty() {
            return;
        }
        let index = self.notebook_selected.min(cells.len() - 1);
        cells.remove(index);
        self.notebook_selected = index.min(cells.len().saturating_sub(1));
        if self.persist_notebook_cells() {
            self.show_status("Notebook：已删除选中 cell");
        }
        self.window.request_redraw();
    }

    /// 上移/下移选中 cell（命令模式操作，写回源文件）。
    fn notebook_move_cell(&mut self, delta: i32) {
        let Some(cells) = self.notebook_cell_list.as_mut() else {
            return;
        };
        let count = cells.len();
        let current = self.notebook_selected.min(count.saturating_sub(1));
        let target = current as i32 + delta;
        if target < 0 || target >= count as i32 || count == 0 {
            return;
        }
        cells.swap(current, target as usize);
        self.notebook_selected = target as usize;
        if self.persist_notebook_cells() {
            self.show_status(if delta < 0 {
                "Notebook：cell 已上移"
            } else {
                "Notebook：cell 已下移"
            });
        }
        self.window.request_redraw();
    }

    /// 把选中 cell 放到编辑器里编辑；Ctrl+S 写回 Notebook。
    fn notebook_edit_cell(&mut self) {
        let Some(cells) = self.notebook_cell_list.clone() else {
            self.show_status("先打开一个 Notebook");
            return;
        };
        let Some(cell) = cells.get(self.notebook_selected) else {
            return;
        };
        let Some(doc) = self.notebook_doc.clone() else {
            self.show_status("演示 Notebook 没有源文件，无法编辑 cell");
            return;
        };
        let index = self.notebook_selected;
        let source = cell.source.clone();
        self.new_file();
        self.editor.set_text(&source);
        self.editor.file_name = format!("cell {} 编辑", index + 1);
        self.editor.file_path = None;
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.name = self.editor.file_name.clone();
        }
        self.is_modified = false;
        self.saved_text = Some(source);
        self.notebook_edit_target = Some((doc, index));
        self.show_status("编辑 cell 后按 Ctrl+S 写回 Notebook");
        self.window.request_redraw();
    }

    /// 读取 ipynb 已有输出并只展示白名单 MIME（图片为占位符，不执行 HTML/JS）。
    fn notebook_show_outputs(&mut self) {
        let Some(doc) = self.notebook_doc.clone() else {
            self.show_status("当前 Notebook 没有源文件");
            return;
        };
        let Ok(text) = std::fs::read_to_string(&doc) else {
            self.show_status("读取 Notebook 失败");
            return;
        };
        let outputs = mynova_notebook::safe_outputs(&text);
        if outputs.is_empty() {
            self.show_status("这个 Notebook 没有可安全展示的输出");
            return;
        }
        self.notebook_outputs = outputs;
        self.refresh_notebook_panel();
        self.panel.visible = true;
        self.show_status("Notebook：已载入文件内已有输出（白名单 MIME）");
        self.window.request_redraw();
    }

    pub fn stop_notebook_ipc(&mut self) {
        if self.notebook_ipc.take().is_some() {
            self.notebook_ipc_port = 0;
            self.notebook_ipc_token.clear();
            let _ = std::fs::remove_file(".mynova/notebook/ipc.json");
            self.show_status("Notebook 内核服务已关闭");
            self.window.request_redraw();
        }
    }

    /// 启动本地 TCP 服务：MCP 连进来用 GUI 的持久内核跑 cell。
    fn notebook_start_ipc(&mut self) {
        if self.notebook_ipc.is_some() {
            self.show_status(&format!("Notebook 内核服务已在 127.0.0.1:{}", self.notebook_ipc_port));
            return;
        }
        match std::net::TcpListener::bind("127.0.0.1:0") {
            Ok(listener) => {
                let _ = listener.set_nonblocking(true);
                self.notebook_ipc_port = listener
                    .local_addr()
                    .map(|addr| addr.port())
                    .unwrap_or(0);
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_nanos() as u64)
                    .unwrap_or(0);
                self.notebook_ipc_token = format!(
                    "{:016x}",
                    nanos ^ (std::process::id() as u64).rotate_left(17)
                );
                self.notebook_ipc = Some(listener);
                println!(
                    "MYNOVA_NOTEBOOK_IPC=127.0.0.1:{} MYNOVA_NOTEBOOK_IPC_TOKEN={}",
                    self.notebook_ipc_port, self.notebook_ipc_token
                );
                let ipc_path = std::path::Path::new(".mynova/notebook/ipc.json");
                if let Some(parent) = ipc_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(
                    ipc_path,
                    format!(
                        "{{\"port\":{},\"token\":\"{}\"}}\n",
                        self.notebook_ipc_port, self.notebook_ipc_token
                    ),
                );
                self.show_status(&format!(
                    "Notebook 内核服务已启动：127.0.0.1:{}（token 只走 stdout / .mynova/notebook/ipc.json）",
                    self.notebook_ipc_port
                ));
            }
            Err(err) => self.show_status(&format!("启动内核服务失败：{err}")),
        }
        self.window.request_redraw();
    }

    /// 处理本地内核服务的请求（每个连接一行 JSON）。
    fn poll_notebook_ipc(&mut self) {
        let Some(listener) = self.notebook_ipc.take() else {
            self.return_ipc_listener(None);
            return;
        };
        let mut handled = 0;
        while handled < 4 {
            match listener.accept() {
                Ok((stream, _)) => {
                    self.handle_ipc_connection(stream);
                    handled += 1;
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        self.return_ipc_listener(Some(listener));
    }

    fn return_ipc_listener(&mut self, listener: Option<std::net::TcpListener>) {
        if let Some(listener) = listener {
            self.notebook_ipc = Some(listener);
        }
    }

    fn handle_ipc_connection(&mut self, stream: std::net::TcpStream) {
        use std::io::{BufRead, BufReader, Write};
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
        let mut reader = BufReader::new(match stream.try_clone() {
            Ok(clone) => clone,
            Err(_) => return,
        });
        let mut writer = stream;
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let reply = match serde_json::from_str::<serde_json::Value>(&line) {
            Ok(request) => {
                if request["token"].as_str() != Some(self.notebook_ipc_token.as_str()) {
                    serde_json::json!({"ok": false, "error": "unauthorized"})
                } else if request["cmd"].as_str() == Some("run_cell") {
                    let index = request["index"].as_u64().unwrap_or(0) as usize;
                    self.run_ipc_cell(index)
                } else {
                    serde_json::json!({"ok": false, "error": "unknown cmd"})
                }
            }
            Err(err) => serde_json::json!({"ok": false, "error": format!("bad json: {err}")}),
        };
        let _ = writeln!(writer, "{reply}");
        let _ = writer.flush();
    }

    fn run_ipc_cell(&mut self, index: usize) -> serde_json::Value {
        let Some(cell) = self
            .notebook_cell_list
            .as_ref()
            .and_then(|cells| cells.get(index))
            .cloned()
        else {
            return serde_json::json!({"ok": false, "error": "cell index out of range"});
        };
        if cell.kind != mynova_notebook::CellKind::Code {
            return serde_json::json!({"ok": false, "error": "not a code cell"});
        }
        if !self.ensure_notebook_kernel() {
            return serde_json::json!({"ok": false, "error": "kernel unavailable"});
        }
        let result = match self.notebook_kernel.as_mut() {
            Some(kernel) => kernel.execute(&cell.source),
            None => return serde_json::json!({"ok": false, "error": "kernel unavailable"}),
        };
        match result {
            Ok(output) => {
                if !output.stdout.trim().is_empty() {
                    self.notebook_outputs.push(output.stdout.trim().to_string());
                }
                if let Some(value) = &output.result {
                    self.notebook_outputs.push(value.clone());
                }
                let error = output
                    .error
                    .map(|text| text.lines().last().unwrap_or(&text).to_string());
                if let Some(err) = &error {
                    self.notebook_outputs.push(format!("error: {err}"));
                }
                self.refresh_notebook_panel();
                self.show_status(&format!("Notebook：IPC 执行单元 {}", index + 1));
                self.window.request_redraw();
                serde_json::json!({
                    "ok": true,
                    "index": index,
                    "stdout": output.stdout,
                    "result": output.result,
                    "error": error,
                })
            }
            Err(err) => serde_json::json!({"ok": false, "error": format!("{err:#}")}),
        }
    }

    /// 把 ipynb 里的 PNG 输出导出到临时目录并打开第一张（系统查看器）。
    fn notebook_open_images(&mut self) {
        let Some(doc) = self.notebook_doc.clone() else {
            self.show_status("当前 Notebook 没有源文件");
            return;
        };
        let Ok(text) = std::fs::read_to_string(&doc) else {
            self.show_status("读取 Notebook 失败");
            return;
        };
        let images = mynova_notebook::safe_images(&text);
        if images.is_empty() {
            self.show_status("这个 Notebook 没有图片输出");
            return;
        }
        let stem = doc
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "notebook".to_string());
        let dir = std::env::temp_dir()
            .join("mynova-notebook-images")
            .join(stem);
        let _ = std::fs::create_dir_all(&dir);
        let mut first = None;
        for (index, bytes) in images.iter().enumerate() {
            let path = dir.join(format!("image-{}.png", index + 1));
            if std::fs::write(&path, bytes).is_ok() && first.is_none() {
                first = Some(path);
            }
        }
        if let Some(path) = first {
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", &path.to_string_lossy()])
                .spawn();
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(&path).spawn();
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
            self.show_status(&format!(
                "Notebook：已导出 {} 张图片到 {}（打开第一张）",
                images.len(),
                dir.display()
            ));
        }
        self.window.request_redraw();
    }

    /// 把 ipynb 里的 PNG 输出解成字符缩略图放进面板（不弹外部查看器）。
    fn notebook_thumbnail(&mut self) {
        let Some(doc) = self.notebook_doc.clone() else {
            self.show_status("当前 Notebook 没有源文件");
            return;
        };
        let Ok(text) = std::fs::read_to_string(&doc) else {
            self.show_status("读取 Notebook 失败");
            return;
        };
        let images = mynova_notebook::safe_images(&text);
        if images.is_empty() {
            self.show_status("这个 Notebook 没有图片输出");
            return;
        }
        let mut lines = Vec::new();
        for (index, bytes) in images.iter().enumerate().take(2) {
            lines.push(format!("图片 {}：", index + 1));
            lines.extend(mynova_notebook::thumbnail_lines(bytes, 40, 10));
        }
        self.notebook_outputs = lines;
        self.refresh_notebook_panel();
        self.panel.visible = true;
        self.show_status(&format!(
            "Notebook：{} 张图片的字符缩略图",
            images.len().min(2)
        ));
        self.window.request_redraw();
    }

    /// 把第一张 PNG 解码后作为 RGB 像素内嵌到面板（逐像素矩形，最多 96×48）。
    fn notebook_inline_image(&mut self) {
        let Some(doc) = self.notebook_doc.clone() else {
            self.show_status("当前 Notebook 没有源文件");
            return;
        };
        let Ok(text) = std::fs::read_to_string(&doc) else {
            self.show_status("读取 Notebook 失败");
            return;
        };
        let images = mynova_notebook::safe_images(&text);
        let Some(first) = images.first() else {
            self.show_status("这个 Notebook 没有图片输出");
            return;
        };
        let Some((width, height, pixels)) = mynova_notebook::inline_image(first, 256, 128) else {
            self.show_status("PNG 解码失败");
            return;
        };
        self.notebook_image = Some(mynova_gpu::PanelImage {
            width,
            height,
            pixels,
        });
        self.panel.visible = true;
        self.show_status(&format!("Notebook：内嵌图片 {width}×{height}"));
        self.window.request_redraw();
    }

    fn run_notebook_open(&mut self) {
        let env_notebook = std::env::var("MYNOVA_NOTEBOOK")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let mut chosen: Option<std::path::PathBuf> = None;
        let source = match &env_notebook {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(err) => {
                    self.notebook_lines = Some(vec![format!("Notebook 读取失败：{err}")]);
                    self.show_status("Notebook 读取失败");
                    self.panel.visible = true;
                    self.window.request_redraw();
                    return;
                }
            },
            None => match rfd::FileDialog::new()
                .add_filter("Jupyter Notebook", &["ipynb", "py"])
                .pick_file()
            {
                Some(path) => match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        chosen = Some(path);
                        text
                    }
                    Err(err) => {
                        self.notebook_lines = Some(vec![format!("Notebook 读取失败：{err}")]);
                        self.show_status("Notebook 读取失败");
                        self.panel.visible = true;
                        self.window.request_redraw();
                        return;
                    }
                },
                None => return,
            },
        };
        self.notebook_doc = chosen.or_else(|| env_notebook.map(std::path::PathBuf::from));
        self.notebook_doc_modified = self.notebook_doc_mtime();
        self.notebook_image = None;
        self.run_notebook_source(&source);
    }

    fn run_notebook_demo(&mut self) {
        self.notebook_doc = None;
        self.run_notebook_source(mynova_notebook::DEMO_NOTEBOOK);
    }

    fn run_notebook_source(&mut self, source: &str) {
        self.notebook_source = Some(source.to_string());
        let mut lines: Vec<String> = Vec::new();
        let mut outputs: Vec<String> = Vec::new();
        let mut cells = 0usize;
        let result = (|| -> anyhow::Result<()> {
            let notebook = if source.trim_start().starts_with('{') {
                mynova_notebook::Notebook::parse(source)?
            } else {
                // 文本 cell 源（py:percent）：`# %%` 切分，不强制 JSON。
                mynova_notebook::Notebook {
                    cells: mynova_notebook::parse_percent(source),
                }
            };
            cells = notebook.cells.len();
            let python = self.python_interpreter();
            let script = std::env::var("MYNOVA_NOTEBOOK_KERNEL")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("tools/notebook_kernel.py"));
            let mut kernel = mynova_notebook::Kernel::start(&python, &script)?;
            for (index, cell) in notebook.code_cells().enumerate() {
                let summary = cell.source.lines().next().unwrap_or("").trim().to_string();
                let output = kernel.execute(&cell.source)?;
                if let Some(error) = output.error {
                    let first = error.lines().last().unwrap_or(&error).to_string();
                    lines.push(format!("单元 {}：{summary}  ❌ {first}", index + 1));
                    outputs.push(format!("error: {first}"));
                } else {
                    let mut line = format!("单元 {}：{summary}", index + 1);
                    if !output.stdout.trim().is_empty() {
                        line.push_str(&format!("  stdout: {}", output.stdout.trim()));
                        outputs.push(output.stdout.trim().to_string());
                    }
                    if let Some(value) = output.result {
                        line.push_str(&format!("  → {value}"));
                        outputs.push(value);
                    }
                    lines.push(line);
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.notebook_cells = cells;
                self.notebook_outputs = outputs;
                self.notebook_cell_list = self.parse_notebook_cells(source);
                self.notebook_selected = 0;
                self.refresh_notebook_panel();
                let sidecar_enabled = std::env::var("MYNOVA_NOTEBOOK_SIDECAR")
                    .map(|value| value != "0")
                    .unwrap_or(true);
                if let Some(doc) = self.notebook_doc.clone() {
                    if !sidecar_enabled {
                        self.show_status("Notebook：代码单元执行完成（sidecar 已关闭）");
                    } else {
                        match mynova_notebook::write_sidecar(&doc, &self.notebook_outputs) {
                            Ok(path) => self.show_status(&format!(
                                "Notebook：执行完成，输出 sidecar：{}",
                                path.display()
                            )),
                            Err(err) => self.show_status(&format!(
                                "Notebook：执行完成（sidecar 写入失败：{err}）"
                            )),
                        }
                    }
                } else {
                    self.show_status("Notebook：代码单元执行完成");
                }
            }
            Err(err) => {
                self.notebook_cells = 0;
                self.notebook_outputs.clear();
                self.notebook_lines = Some(vec![format!("Notebook 执行失败：{err:#}")]);
                self.show_status("Notebook 执行失败");
            }
        }
        self.panel.visible = true;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.window.request_redraw();
    }

    /// SSH 读取远程文件：`cat` 到本地临时副本并用编辑器打开（保存仍是本地文件）。
    fn read_remote_file(&mut self) {
        let spec = std::env::var("MYNOVA_SSH_TARGET").unwrap_or_default();
        let key = std::env::var("MYNOVA_SSH_KEY")
            .ok()
            .filter(|value| !value.is_empty());
        let remote = std::env::var("MYNOVA_SSH_REMOTE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "remote_demo.py".to_string());
        if spec.trim().is_empty() {
            self.show_status("设置 MYNOVA_SSH_TARGET=user@host:port 后再读远程文件");
            return;
        }
        let target = match mynova_remote::SshTarget::parse(&spec) {
            Ok(target) => target,
            Err(err) => {
                self.show_status(&format!("SSH 目标解析失败：{err}"));
                return;
            }
        };
        let target = if let Some(key) = key {
            target.with_key(key)
        } else {
            target
        };
        let session = mynova_remote::SshSession::new(target);
        if let Err(err) = session.connect() {
            self.show_status(&format!("SSH 连接失败：{err:#}"));
            return;
        }
        match session.exec(&format!("cat {remote}")) {
            Ok(output) => {
                let name = std::path::Path::new(&remote)
                    .file_name()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_else(|| "remote.txt".to_string());
                let dir = std::env::temp_dir().join("mynova-remote");
                let _ = std::fs::create_dir_all(&dir);
                let path = dir.join(name);
                if let Err(err) = std::fs::write(&path, &output.stdout) {
                    self.show_status(&format!("写入远程副本失败：{err}"));
                    return;
                }
                if self.open_path(path).is_ok() {
                    self.show_status(&format!("远程文件已读取：{remote}（本地副本）"));
                }
            }
            Err(err) => self.show_status(&format!("SSH 读取失败：{err:#}")),
        }
        self.window.request_redraw();
    }

    /// SSH 演示：用系统 OpenSSH 客户端连 MYNOVA_SSH_TARGET，跑一条标记命令。
    fn run_ssh_demo(&mut self) {
        let spec = std::env::var("MYNOVA_SSH_TARGET").unwrap_or_default();
        let key = std::env::var("MYNOVA_SSH_KEY")
            .ok()
            .filter(|value| !value.is_empty());
        if spec.trim().is_empty() {
            self.remote_target.clear();
            self.remote_connected = false;
            self.remote_stdout.clear();
            self.remote_lines = Some(vec![
                "未配置 MYNOVA_SSH_TARGET（格式 user@host:port）".to_string(),
                "示例：MYNOVA_SSH_TARGET=mynova@127.0.0.1:2222".to_string(),
            ]);
            self.show_status("SSH：未配置目标");
            self.panel.visible = true;
            self.window.request_redraw();
            return;
        }
        let mut target = match mynova_remote::SshTarget::parse(&spec) {
            Ok(target) => target,
            Err(err) => {
                self.remote_target = spec.clone();
                self.remote_connected = false;
                self.remote_lines = Some(vec![format!("SSH 目标解析失败：{err}")]);
                self.show_status("SSH：目标格式错误");
                self.panel.visible = true;
                self.window.request_redraw();
                return;
            }
        };
        if let Some(key) = key {
            target = target.with_key(key);
        }
        let session = mynova_remote::SshSession::new(target);
        let destination = format!("{}:{}", session.target.destination(), session.target.port);
        match session.connect() {
            Ok(output) => {
                self.remote_target = destination;
                self.remote_connected = true;
                self.remote_stdout = output.stdout.trim().to_string();
                self.remote_lines = Some(vec![
                    format!("目标：{}", self.remote_target),
                    "传输：系统 OpenSSH 客户端（BatchMode，超时 5s）".to_string(),
                    format!("远端输出：{}", self.remote_stdout),
                ]);
                self.show_status("SSH：连接成功");
            }
            Err(err) => {
                self.remote_target = destination;
                self.remote_connected = false;
                self.remote_stdout.clear();
                self.remote_lines = Some(vec![
                    format!("目标：{}", self.remote_target),
                    format!("连接失败：{err:#}"),
                ]);
                self.show_status("SSH：连接失败");
            }
        }
        self.panel.visible = true;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.window.request_redraw();
    }

    /// 新建侧栏文件/文件夹（目标目录 = 选中的目录，或选中文件的父目录，或根目录）。
    fn tree_create(&mut self, file: bool) {
        let Some(parent) = self.tree_parent_dir() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let created = if file {
            explorer::create_file(&parent, "untitled", "txt")
        } else {
            explorer::create_dir(&parent, "新建文件夹")
        };
        match created {
            Ok(path) => {
                self.rebuild_tree();
                if file {
                    let _ = self.open_path(path.clone());
                }
                if let Some(index) = self
                    .sidebar
                    .entries
                    .iter()
                    .position(|entry| entry.path == path)
                {
                    self.sidebar.selected = Some(index);
                }
                self.show_status(&format!(
                    "已创建：{}",
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default()
                ));
            }
            Err(err) => self.show_status(&format!("新建失败：{err}")),
        }
        self.window.request_redraw();
    }

    fn tree_parent_dir(&self) -> Option<std::path::PathBuf> {
        if let Some(entry) = self.selected_tree_entry() {
            if entry.is_dir {
                return Some(entry.path);
            }
            return entry.path.parent().map(std::path::Path::to_path_buf);
        }
        self.sidebar.root.clone()
    }



    pub fn open_folder(&mut self, path: PathBuf) {
        self.refresh_git_at(&path);
        self.sidebar.root = Some(path);
        self.sidebar.expanded.clear();
        self.sidebar.visible = true;
        self.sidebar.search_mode = false;
        self.sidebar.search_query.clear();
        self.sidebar.search_hits.clear();
        self.rebuild_tree();
        self.show_status("已打开文件夹");
        self.window.request_redraw();
    }

    fn rebuild_tree(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            self.sidebar.entries.clear();
            return;
        };
        self.sidebar.entries = explorer::scan_tree(&root, &self.sidebar.expanded, 2000);
        self.sidebar.selected = None;
    }

    fn activate_sidebar_row(&mut self, index: usize) {
        if self.sidebar.search_mode {
            if index < self.sidebar.search_hits.len() {
                self.sidebar.search_selected = index;
                self.open_search_hit(index);
            }
            return;
        }
        let Some(entry) = self.sidebar.entries.get(index).cloned() else {
            return;
        };
        self.sidebar.selected = Some(index);
        if entry.is_dir {
            if !self.sidebar.expanded.remove(&entry.path) {
                self.sidebar.expanded.insert(entry.path);
            }
            self.rebuild_tree();
            self.window.request_redraw();
        } else {
            let _ = self.open_path(entry.path);
        }
    }




    fn activate_activity(&mut self, index: usize) {
        self.activity_active = index;
        match index {
            0 => self.sidebar.visible = !self.sidebar.visible,
            1 => self.execute_command("查找"),
            2 => self.run_current_file(),
            3 => self.execute_command("方案列表"),
            4 => self.settings_modal = true,
            _ => {}
        }
        self.window.request_redraw();
    }

    pub fn show_status(&mut self, msg: &str) {
        self.status_message = msg.to_string();
        self.status_timer = 120;
    }

    pub fn update_title(&self) {
        let title = if self.is_modified {
            format!("* {} - MyNova 编辑器", self.editor.file_name)
        } else {
            format!("{} - MyNova 编辑器", self.editor.file_name)
        };
        self.window.set_title(&title);
    }

    /// 按"上次保存/打开时的文本"重算 `*`：撤销回到保存点时标题自动去掉 `*`。
    ///
    /// 只在事件处理后被主循环调用（不是每帧），先比长度再比内容，避免逐键扫全文。
    pub fn refresh_modified_state(&mut self) {
        let modified = {
            let Some(saved) = &self.saved_text else {
                return;
            };
            let text = self.editor.rope.as_str();
            text.len() != saved.len() || text != saved.as_str()
        };
        if modified != self.is_modified {
            self.is_modified = modified;
            self.update_title();
        }
    }

    // ── 文件 ────────────────────────────────────────────────────

    pub fn open_file(&mut self) -> Result<()> {
        if let Some(path) = FileDialog::new().add_filter("文本文件", TEXT_FILTERS).pick_file() {
            self.open_path(path)?;
        }
        Ok(())
    }

    /// 打开指定路径（供命令行参数与文件对话框共用）。
    pub fn open_path(&mut self, path: std::path::PathBuf) -> Result<()> {
        if let Some(parent) = path.parent() {
            self.refresh_git_at(parent);
        }
        if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
            eprintln!("OPEN {}", path.display());
        }

        // 已经打开过的文件：切到对应标签，不重复开
        if self.editor.file_path.as_deref() == Some(path.as_path()) {
            return Ok(());
        }
        if let Some(index) = self
            .tabs
            .iter()
            .enumerate()
            .position(|(index, tab)| index != self.active && tab.path.as_deref() == Some(path.as_path()))
        {
            self.switch_tab(index);
            return Ok(());
        }

        let loaded = crate::fileio::read_file(&path)?;
        let file_name = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名".to_string());

        let mut editor = Editor::new();
        editor.set_text(&loaded.text);
        editor.move_cursor_to(0);
        editor.file_name = file_name.clone();
        editor.file_path = Some(path.clone());
        editor.encoding = loaded.encoding;
        editor.line_ending = loaded.line_ending;
        editor.disk_modified = loaded.modified;

        if self.is_pristine() && self.tabs.len() == 1 {
            // 复用空白标签，避免开第一个文件时留下一个空的"未命名"
            self.editor = editor;
            self.is_modified = false;
            self.saved_text = Some(self.editor.rope.to_string());
            self.tabs[0].name = file_name;
            self.tabs[0].path = Some(path.clone());
            self.tabs[0].modified = false;
            self.tabs[0].saved = self.saved_text.clone();
            self.tabs[0].editor = None;
            self.active = 0;
            self.update_title();
            self.window.request_redraw();
        } else {
            self.add_tab(editor, false);
        }
        self.scroll_x = 0.0;
        self.recent.retain(|recent| recent != &path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(10);
        self.show_status("已打开");
        Ok(())
    }

    pub fn save_file(&mut self) -> Result<()> {
        if let Some((_doc, index)) = self.notebook_edit_target.clone() {
            let text = self.editor.rope.as_str().to_string();
            if let Some(cells) = self.notebook_cell_list.as_mut() {
                if let Some(cell) = cells.get_mut(index) {
                    cell.source = text;
                }
            }
            if self.persist_notebook_cells() {
                self.notebook_edit_target = None;
                self.is_modified = false;
                self.saved_text = Some(self.editor.rope.to_string());
                self.update_title();
                self.notebook_outputs.clear();
                self.refresh_notebook_panel();
                self.show_status("Notebook：cell 已写回源文件");
                self.window.request_redraw();
                return Ok(());
            }
            return Ok(());
        }
        if self.format_on_save && self.is_python() {
            let text = self.editor.rope.as_str().to_string();
            if let Some((_, formatted)) = format_text(&text) {
                if formatted != text {
                    self.editor.replace_all_undoable(&formatted);
                    self.is_modified = true;
                    self.update_title();
                }
            }
        }
        let Some(path) = self.editor.file_path.clone() else {
            return self.save_file_as();
        };
        if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
            eprintln!("SAVE {} ({} chars)", path.display(), self.editor.rope.len());
        }
        let result = crate::fileio::write_file(
            &path,
            self.editor.rope.as_str(),
            self.editor.encoding,
            self.editor.line_ending,
            self.editor.disk_modified,
        );
        let mtime = match result {
            Ok(mtime) => mtime,
            Err(err) if format!("{err}").contains("外部修改") => {
                self.conflict_modal = true;
                self.conflict_selected = 0;
                self.show_status("文件已被外部修改：覆盖 / 重载 / 取消");
                self.window.request_redraw();
                return Ok(());
            }
            Err(err) => return Err(err),
        };
        self.editor.disk_modified = Some(mtime);
        self.is_modified = false;
        self.saved_text = Some(self.editor.rope.to_string());
        self.update_title();
        self.show_status("已保存");
        Ok(())
    }

    pub fn save_file_as(&mut self) -> Result<()> {
        if let Some(path) = FileDialog::new().add_filter("文本文件", TEXT_FILTERS).save_file() {
            let mtime = crate::fileio::write_file(
                &path,
                self.editor.rope.as_str(),
                self.editor.encoding,
                self.editor.line_ending,
                None,
            )?;
            self.editor.disk_modified = Some(mtime);
            self.editor.file_path = Some(path.clone());
            self.editor.file_name = path
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| "未命名".to_string());
            self.is_modified = false;
            self.saved_text = Some(self.editor.rope.to_string());
            self.update_title();
            self.show_status("已保存");
        }
        Ok(())
    }

    pub fn new_file(&mut self) {
        if self.is_pristine() {
            return;
        }
        let mut editor = Editor::new();
        editor.file_name = format!("未命名 {}", self.tabs.len() + 1);
        self.add_tab(editor, false);
        self.scroll_x = 0.0;
        self.show_status("新建文件");
    }

    // ── 查找 ────────────────────────────────────────────────────

    pub fn toggle_find(&mut self) {
        self.editor.is_find_mode = !self.editor.is_find_mode;
        self.replace_active = false;
        self.replace_focus = false;
        self.replace_confirm = false;
        if self.editor.is_find_mode {
            self.editor.find_query.clear();
            self.editor.find_results.clear();
            self.editor.current_find_index = 0;
            self.show_status("查找：Enter 下一个 / Shift+Enter 上一个 / Esc 退出");
        } else {
            self.editor.find_results.clear();
            self.show_status("退出查找");
        }
        self.window.request_redraw();
    }

    /// Ctrl+H：打开带替换输入框的查找栏。
    pub fn toggle_replace(&mut self) {
        if !self.editor.is_find_mode {
            self.editor.is_find_mode = true;
            self.editor.find_query.clear();
        }
        self.editor.find_results.clear();
        self.editor.current_find_index = 0;
        self.replace_active = true;
        self.replace_focus = false;
        self.replace_confirm = false;
        self.show_status("替换：先输入查找内容，Tab 切到替换，Enter 替换并下一个，Shift+Enter 上一个，Ctrl+Enter 全部");
        self.window.request_redraw();
    }

    fn replace_one(&mut self) {
        if self.editor.find_query.is_empty() {
            self.show_status("请输入要查找的文本");
            return;
        }
        if self.editor.find_results.is_empty() {
            let query = self.editor.find_query.clone();
            self.editor.find(&query);
        }
        let replacement = self.replace_query.clone();
        let Some(replaced_at) = self.editor.replace_current(&replacement) else {
            self.show_status("没有可替换的匹配");
            return;
        };
        self.is_modified = true;
        self.update_title();
        let query = self.editor.find_query.clone();
        self.editor.find(&query);
        let index = self
            .editor
            .find_results
            .iter()
            .position(|result| result.start >= replaced_at)
            .unwrap_or(0);
        self.editor.current_find_index = index;
        if let Some(result) = self.editor.find_results.get(index).cloned() {
            self.select_range(result.start, result.end);
        }
        let remaining = self.editor.find_results.len();
        self.show_status(&format!("已替换 1 处，剩余 {remaining} 处"));
        self.window.request_redraw();
    }

    fn replace_all(&mut self) {
        if self.editor.find_query.is_empty() {
            self.show_status("请输入要查找的文本");
            return;
        }
        self.replace_confirm = false;
        let query = self.editor.find_query.clone();
        let replacement = self.replace_query.clone();
        let count = self.editor.replace(&query, &replacement);
        self.is_modified = true;
        self.update_title();
        self.editor.find(&query);
        self.editor.selection.clear();
        self.show_status(&format!("已全部替换 {count} 处"));
        self.window.request_redraw();
    }

    /// Ctrl+Enter：先请求确认，避免误替换全文。
    fn request_replace_all(&mut self) {
        if self.editor.find_query.is_empty() {
            self.show_status("请输入要查找的文本");
            return;
        }
        let count = self.editor.find_results.len();
        if count == 0 {
            self.show_status("没有匹配项");
            return;
        }
        self.replace_confirm = true;
        self.confirm_selected = 0;
        self.show_status(&format!("确认全部替换 {count} 处？Enter 确认 / Esc 取消"));
        self.window.request_redraw();
    }

    /// 查询变化后重新搜索，并选中第一个命中。
    fn update_find(&mut self) {
        let query = self.editor.find_query.clone();
        if query.is_empty() {
            self.find_pending = None;
            self.editor.find_results.clear();
            self.editor.current_find_index = 0;
            return;
        }
        // 大文件输入时防抖 120ms；小文件立即出结果
        if self.editor.rope.len() > 2000 {
            self.find_pending = Some(std::time::Instant::now());
            return;
        }
        self.run_find();
    }

    /// 大文件查找防抖是否仍在等待；供事件循环使用 WaitUntil 唤醒。
    pub fn find_pending(&self) -> bool {
        self.find_pending.is_some()
    }


    fn poll_find(&mut self) {
        if let Some(started) = self.find_pending {
            if started.elapsed() >= std::time::Duration::from_millis(120) {
                self.find_pending = None;
                self.run_find();
                self.window.request_redraw();
            }
        }
    }

    fn run_find(&mut self) {
        let query = self.editor.find_query.clone();
        if query.is_empty() {
            return;
        }
        let key = (
            query.clone(),
            self.find_case_sensitive,
            self.find_whole_word,
            self.find_regex,
        );
        // 同一 query/选项且文档长度未变：复用上次结果，避免重复全文扫描
        if self.last_find_key.as_ref() == Some(&key)
            && self.last_find_len == self.editor.rope.len()
        {
            return;
        }
        self.editor.find_with(
            &query,
            mynova_core::search::SearchOptions {
                case_sensitive: self.find_case_sensitive,
                whole_word: self.find_whole_word,
                regex: self.find_regex,
            },
        );
        self.last_find_key = Some(key);
        self.last_find_len = self.editor.rope.len();
        self.editor.current_find_index = 0;
        if let Some(first) = self.editor.find_results.first().cloned() {
            self.select_range(first.start, first.end);
        }
        if self.editor.find_results.len() >= 10_000 {
            self.show_status("结果超过 10000 条，只显示前 10000 条");
        }
    }

    fn cached_bracket_pair(&mut self) -> Option<(usize, usize)> {
        let key = (self.editor.rope.len(), self.editor.cursor.pos);
        if let Some((len, pos, pair)) = self.bracket_cache {
            if (len, pos) == key {
                return pair;
            }
        }
        let pair = if self.editor.rope.len() <= 200_000 {
            matching_brackets(self.editor.rope.as_str(), self.editor.cursor.pos)
        } else {
            None
        };
        self.bracket_cache = Some((key.0, key.1, pair));
        pair
    }
    fn select_range(&mut self, start: usize, end: usize) {
        self.editor.move_cursor_to(start);
        self.editor.selection.start = start;
        self.editor.selection.end = end;
        self.ensure_cursor_visible();
    }

    fn goto_match(&mut self, forward: bool) {
        if self.editor.find_results.is_empty() {
            return;
        }
        let found = if forward {
            self.editor.find_next()
        } else {
            self.editor.find_prev()
        };
        if let Some(result) = found {
            self.select_range(result.start, result.end);
        }
        self.window.request_redraw();
    }

    pub fn find_next(&mut self) {
        if self.editor.find_query.is_empty() {
            self.show_status("请输入要查找的文本");
            return;
        }
        if self.editor.find_results.is_empty() {
            let query = self.editor.find_query.clone();
            self.editor.find(&query);
            self.editor.current_find_index = 0;
            if let Some(first) = self.editor.find_results.first().cloned() {
                self.select_range(first.start, first.end);
            }
            self.window.request_redraw();
            return;
        }
        self.goto_match(true);
    }

    fn load_agent_proposals(&mut self) {
        self.agent_proposals.clear();
        self.agent_registry.clear();
        let root = std::env::current_dir().unwrap_or_default();
        if let Ok(text) = std::fs::read_to_string(root.join(".mynova/agent/agents.json")) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                for agent in value["agents"].as_array().into_iter().flatten() {
                    self.agent_registry.push((
                        agent["name"].as_str().unwrap_or("").to_string(),
                        agent["role"].as_str().unwrap_or("").to_string(),
                        agent["status"].as_str().unwrap_or("").to_string(),
                        agent["task"].as_str().unwrap_or("").to_string(),
                    ));
                }
            }
        }
        let dir = root
            .join(".mynova")
            .join("agent")
            .join("proposals");
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                    continue;
                };
                self.agent_proposals.push(AgentProposal {
                    id: value["id"].as_str().unwrap_or("").to_string(),
                    path: value["path"].as_str().unwrap_or("").to_string(),
                    content: value["content"].as_str().unwrap_or("").to_string(),
                    reason: value["reason"].as_str().unwrap_or("").to_string(),
                    base_sha256: value["base_sha256"].as_str().unwrap_or("").to_string(),
                });
            }
        }
        self.agent_proposals.sort_by(|a, b| a.id.cmp(&b.id));
        self.agent_selected = self
            .agent_selected
            .min(self.agent_proposals.len().saturating_sub(1));
    }

    fn toggle_agent_panel(&mut self) {
        if self.panel.visible && self.agent_panel {
            self.panel.visible = false;
            self.agent_panel = false;
        } else {
            self.load_agent_proposals();
            self.agent_panel = true;
            self.problems_panel = false;
            self.panel.visible = true;
            self.show_status(&format!(
                "AI 提案：{} 个（↑/↓ 选择，Enter 批准落盘，Esc 关闭）",
                self.agent_proposals.len()
            ));
        }
        self.window.request_redraw();
    }

    fn apply_agent_proposal(&mut self) {
        let Some(proposal) = self.agent_proposals.get(self.agent_selected) else {
            return;
        };
        let relative = proposal.path.clone();
        let content = proposal.content.clone();
        let id = proposal.id.clone();
        let base_sha256 = proposal.base_sha256.clone();
        let path = std::path::Path::new(&relative);
        if path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            self.show_status("提案路径非法，拒绝写入");
            return;
        }
        let root = std::env::current_dir().unwrap_or_default();
        let target = root.join(path);
        if !base_sha256.is_empty() {
            use sha2::{Digest, Sha256};
            let current = std::fs::read(&target).unwrap_or_default();
            let hash = format!("{:x}", Sha256::digest(&current));
            if hash != base_sha256 {
                self.show_status("提案生成后文件已变化，拒绝覆盖；请重新生成提案");
                return;
            }
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = target.with_extension("mynova-tmp");
        if std::fs::write(&tmp, &content).is_err() || std::fs::rename(&tmp, &target).is_err() {
            let _ = std::fs::remove_file(&tmp);
            self.show_status("写入失败");
            return;
        }
        let _ = std::fs::remove_file(
            root.join(".mynova")
                .join("agent")
                .join("proposals")
                .join(format!("{id}.json")),
        );
        self.show_status(&format!("已批准 AI 提案：{relative}"));
        self.load_agent_proposals();
        self.window.request_redraw();
    }

    fn poll_update(&mut self) {
        let Some(receiver) = self.update_rx.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Some(tag)) => {
                if crate::update::is_newer(&tag, env!("CARGO_PKG_VERSION")) {
                    self.update_latest = Some(tag.clone());
                    self.show_status(&format!("发现新版本 {tag}（命令面板：打开下载页）"));
                }
            }
            Ok(None) => {}
            Err(std::sync::mpsc::TryRecvError::Empty) => self.update_rx = Some(receiver),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn run_plugin_dialog(&mut self) {
        let Some(path) = FileDialog::new()
            .add_filter("WASM plugin", &["wasm"])
            .pick_file()
        else {
            return;
        };
        self.run_plugin(&path);
    }

    fn explain_selection(&mut self) {
        let Some(config) = crate::llm::Config::from_env() else {
            self.show_status("未配置 LLM：设置 MYNOVA_LLM_URL / MYNOVA_LLM_KEY / MYNOVA_LLM_MODEL");
            return;
        };
        let mut text = self.editor.get_selected_text();
        if text.trim().is_empty() {
            text = self
                .editor
                .rope
                .lines()
                .get(self.editor.cursor.line)
                .cloned()
                .unwrap_or_default();
        }
        if text.trim().is_empty() {
            self.show_status("没有可解释的代码");
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let prompt = format!("请解释这段代码的作用、潜在问题与改进建议：\n```python\n{text}\n```");
            let _ = sender.send(crate::llm::ask(&config, "你是代码审查助手，只输出解释，不要编造 API。", &prompt));
        });
        self.llm_rx = Some(receiver);
        self.wasm_lines = Some(vec!["AI 解释中…".to_string()]);
        self.panel.visible = true;
        self.panel.title = "AI 解释".to_string();
        self.show_status("AI 解释中…");
        self.window.request_redraw();
    }

    fn poll_llm(&mut self) {
        let Some(receiver) = self.llm_rx.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(answer)) => {
                let lines = answer.lines().map(|line| line.to_string()).collect();
                self.wasm_lines = Some(lines);
                self.show_status("AI 解释完成");
                self.window.request_redraw();
            }
            Ok(Err(err)) => {
                self.wasm_lines = Some(vec![format!("AI 解释失败：{err}")]);
                self.show_status("AI 解释失败");
                self.window.request_redraw();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => self.llm_rx = Some(receiver),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn start_generate_app(&mut self) {
        self.generate_offline = false;
        self.generate_followup = false;
        self.generate_input = Some(String::new());
        let hint = if crate::llm::Config::from_env().is_some() {
            "描述要生成的应用（LLM），Enter 生成 / Esc 取消"
        } else {
            "描述要生成的应用（离线模板：总账/待办/笔记/计算器/通用），Enter 生成"
        };
        self.show_status(hint);
        self.window.request_redraw();
    }

    fn start_offline_generate(&mut self) {
        self.generate_offline = true;
        self.generate_followup = false;
        self.generate_input = Some(String::new());
        self.show_status("离线模板：总账/待办/笔记/计算器/通用，Enter 生成 / Esc 取消");
        self.window.request_redraw();
    }

    fn show_template_list(&mut self) {
        let root = std::env::current_dir().unwrap_or_default();
        let (builtin, custom) = crate::appgen::list_templates(&root);
        let mut lines = vec![
            "离线模板（AI：离线生成应用 / ai offline）".to_string(),
            format!("内置：{}", builtin.join(" / ")),
            "关键词：总账/工资/考勤/ledger；待办/todo；笔记/note；计算器/calculator；".to_string(),
            "库存/inventory；发票/报价/invoice；问卷/报名/survey；其他→通用页面".to_string(),
        ];
        if custom.is_empty() {
            lines.push("自定义：无（把 xxx.html 放到 .mynova/templates/）".to_string());
        } else {
            lines.push(format!("自定义：{}", custom.join(" / ")));
            lines.push("自定义模板按文件名分词匹配需求，优先于内置模板".to_string());
        }
        lines.push("生成后用 AI：预览生成页面（preview app）在浏览器预览".to_string());
        self.wasm_lines = Some(lines);
        self.panel.visible = true;
        self.panel.title = "离线应用模板".to_string();
        self.show_status("已列出离线应用模板");
        self.window.request_redraw();
    }

    fn inline_preview_html(&mut self) {
        let text = self.editor.rope.to_string();
        let lower = text.trim_start().to_lowercase();
        if !lower.starts_with("<!doctype") && !lower.starts_with("<html") {
            self.show_status("当前标签不是 HTML 页面，先运行 AI：生成应用");
            return;
        }
        let report = crate::appgen::validate_html(&text);
        if !report.ok() {
            self.show_status("HTML 有错误，先修正再预览");
            self.validate_current_html();
            return;
        }
        let root = std::env::current_dir().unwrap_or_default();
        let dir = root.join(".mynova").join("preview");
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.show_status(&format!("预览目录创建失败：{err}"));
            return;
        }
        let stem: String = self
            .editor
            .file_name
            .trim_end_matches(".html")
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' })
            .collect();
        let stem = if stem.is_empty() { "preview".to_string() } else { stem };
        let html_path = dir.join(format!("{stem}.html"));
        let png_path = dir.join(format!("{stem}.png"));
        if let Err(err) = std::fs::write(&html_path, &text) {
            self.show_status(&format!("预览写入失败：{err}"));
            return;
        }
        let profile = dir.join("edge-profile");
        let html_url = format!("file:///{}", html_path.to_string_lossy().replace('\\', "/"));
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let dm_candidates = [
                std::env::var("MYNOVA_DM_RENDERER").unwrap_or_default(),
                "C:/Users/86545/PycharmProjects/pythonProject3/venv/MY_MUSE/DM_LL/dm_browser/src/render/dm_render_test.exe".to_string(),
                "../MY_MUSE/DM_LL/dm_browser/src/render/dm_render_test.exe".to_string(),
                "../MY_MUSE/DM_LL/dm_browser/build/Release/dm_render_test.exe".to_string(),
            ];
            if let Some(renderer) = dm_candidates
                .into_iter()
                .find(|path| !path.is_empty() && std::path::Path::new(path).exists())
            {
                let status = std::process::Command::new(&renderer)
                    .args([
                        html_path.to_string_lossy().as_ref(),
                        "1200",
                        "800",
                        "--png",
                        png_path.to_string_lossy().as_ref(),
                    ])
                    .output();
                match status {
                    Ok(_out) if png_path.exists() => {
                        let _ = sender.send(Ok(png_path.to_string_lossy().to_string()));
                    }
                    Ok(out) => {
                        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                        let _ = sender.send(Err(if err.is_empty() {
                            "DM_LL 渲染器没有生成截图".to_string()
                        } else {
                            err.chars().take(240).collect()
                        }));
                    }
                    Err(err) => {
                        let _ = sender.send(Err(format!("启动 DM_LL 渲染器失败：{err}")));
                    }
                }
                return;
            }
            let candidates = [
                std::env::var("MYNOVA_BROWSER").unwrap_or_default(),
                "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe".to_string(),
                "C:/Program Files/Microsoft/Edge/Application/msedge.exe".to_string(),
            ];
            let browser = candidates
                .into_iter()
                .find(|path| !path.is_empty() && std::path::Path::new(path).exists());
            let Some(browser) = browser else {
                let _ = sender.send(Err("未找到 Edge/Chromium（可设置 MYNOVA_BROWSER）".to_string()));
                return;
            };
            let _ = std::fs::remove_file(&png_path);
            let status = std::process::Command::new(&browser)
                .args([
                    "--headless=new",
                    "--disable-gpu",
                    "--hide-scrollbars",
                    "--window-size=1200,800",
                    &format!("--user-data-dir={}", profile.display()),
                    &format!("--screenshot={}", png_path.display()),
                    &html_url,
                ])
                .output();
            match status {
                Ok(_out) if png_path.exists() => {
                    let _ = sender.send(Ok(png_path.to_string_lossy().to_string()));
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let _ = sender.send(Err(if err.is_empty() {
                        "浏览器没有生成截图".to_string()
                    } else {
                        err.chars().take(240).collect()
                    }));
                }
                Err(err) => {
                    let _ = sender.send(Err(format!("启动浏览器失败：{err}")));
                }
            }
        });
        self.preview_rx = Some(receiver);
        self.show_status("正在生成内置预览…");
        self.window.request_redraw();
    }

    pub fn preview_pending(&self) -> bool {
        self.preview_rx.is_some() || self.generate_rx.is_some()
    }

    fn poll_inline_preview(&mut self) {
        let Some(receiver) = self.preview_rx.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(path)) => match std::fs::read(&path) {
                Ok(bytes) => match mynova_notebook::inline_image(&bytes, 960, 540) {
                    Some((width, height, pixels)) => {
                        self.notebook_image = Some(mynova_gpu::PanelImage {
                            width,
                            height,
                            pixels,
                        });
                        self.panel.visible = true;
                        self.show_status(&format!("内置预览已生成：{path}（{width}×{height}）"));
                        self.window.request_redraw();
                    }
                    None => {
                        self.show_status("预览 PNG 解码失败");
                        self.window.request_redraw();
                    }
                },
                Err(err) => {
                    self.show_status(&format!("读取预览失败：{err}"));
                    self.window.request_redraw();
                }
            },
            Ok(Err(err)) => {
                self.show_status(&format!("内置预览失败：{err}"));
                self.window.request_redraw();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => self.preview_rx = Some(receiver),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn preview_generated_html(&mut self) {
        let text = self.editor.rope.to_string();
        let trimmed = text.trim_start().to_lowercase();
        if !trimmed.starts_with("<!doctype") && !trimmed.starts_with("<html") {
            self.show_status("当前标签不是 HTML 页面，先运行 AI：生成应用");
            return;
        }
        let root = std::env::current_dir().unwrap_or_default();
        let dir = root.join(".mynova").join("preview");
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.show_status(&format!("预览目录创建失败：{err}"));
            return;
        }
        let stem: String = self
            .editor
            .file_name
            .trim_end_matches(".html")
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' })
            .collect();
        let stem = if stem.is_empty() { "preview".to_string() } else { stem };
        let path = dir.join(format!("{stem}.html"));
        if let Err(err) = std::fs::write(&path, text) {
            self.show_status(&format!("预览写入失败：{err}"));
            return;
        }
        crate::update::open_url(&path.to_string_lossy());
        self.show_status(&format!("已在浏览器预览：{}", path.display()));
    }

    fn open_generated_html(&mut self, html: &str) {
        let mut editor = Editor::new();
        editor.file_name = "generated.html".to_string();
        editor.replace_all_undoable(html);
        self.add_tab(editor, true);
        self.last_generated_html = Some(html.to_string());
        let report = crate::appgen::validate_html(html);
        if !report.ok() || !report.warnings.is_empty() {
            let mut lines = vec!["AI 生成校验".to_string()];
            for error in &report.errors {
                lines.push(format!("错误：{error}"));
            }
            for warning in &report.warnings {
                lines.push(format!("警告：{warning}"));
            }
            self.wasm_lines = Some(lines);
            self.panel.visible = true;
            self.panel.title = "AI 生成校验".to_string();
        } else {
            self.panel.visible = false;
        }
    }

    fn validate_current_html(&mut self) {
        let html = self.editor.rope.to_string();
        let report = crate::appgen::validate_html(&html);
        let mut lines = vec![format!(
            "HTML 校验：{} 错误 / {} 警告",
            report.errors.len(),
            report.warnings.len()
        )];
        for error in &report.errors {
            lines.push(format!("错误：{error}"));
        }
        for warning in &report.warnings {
            lines.push(format!("警告：{warning}"));
        }
        self.wasm_lines = Some(lines);
        self.panel.visible = true;
        self.panel.title = "HTML 校验".to_string();
        self.show_status(if report.ok() {
            "HTML 校验通过（有警告时请看面板）"
        } else {
            "HTML 校验发现错误"
        });
        self.window.request_redraw();
    }

    fn save_generated_multi(&mut self) {
        let html = self.editor.rope.to_string();
        let report = crate::appgen::validate_html(&html);
        if !report.ok() {
            self.show_status("HTML 有错误，先修正再拆分为多文件");
            self.validate_current_html();
            return;
        }
        let split = crate::appgen::split_html(&html);
        let root = std::env::current_dir().unwrap_or_default();
        let mut dir = root.join("generated_app");
        let mut index = 2;
        while dir.exists() {
            dir = root.join(format!("generated_app_{index}"));
            index += 1;
        }
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.show_status(&format!("创建目录失败：{err}"));
            return;
        }
        let files = [
            ("index.html", split.index.as_str()),
            ("style.css", split.css.as_str()),
            ("app.js", split.js.as_str()),
        ];
        for (name, content) in files {
            if let Err(err) = std::fs::write(dir.join(name), content) {
                self.show_status(&format!("写入 {name} 失败：{err}"));
                return;
            }
        }
        self.show_status(&format!("已保存多文件项目：{}", dir.display()));
        self.window.request_redraw();
    }

    fn start_followup_generate(&mut self) {
        if self.last_generated_html.is_none() {
            self.show_status("还没有生成过页面，先运行 AI：生成应用");
            return;
        }
        if crate::llm::Config::from_env().is_none() {
            self.show_status("继续修改需要 LLM：设置 MYNOVA_LLM_URL / KEY / MODEL");
            return;
        }
        self.generate_offline = false;
        self.generate_followup = true;
        self.generate_input = Some(String::new());
        self.show_status("输入修改要求，Enter 继续生成 / Esc 取消");
        self.window.request_redraw();
    }

    fn apply_generate_app(&mut self) {
        let prompt = self
            .generate_input
            .take()
            .unwrap_or_default()
            .trim()
            .to_string();
        if prompt.is_empty() {
            self.show_status("请输入应用需求");
            return;
        }
        if self.generate_followup {
            self.generate_followup = false;
            let Some(config) = crate::llm::Config::from_env() else {
                self.show_status("继续修改需要配置 LLM");
                return;
            };
            let previous = self.last_generated_html.clone().unwrap_or_default();
            let (sender, receiver) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let user = format!(
                    "已有 HTML 页面如下，请根据修改要求输出完整的新 HTML（保持单文件、原生 JS/CSS、无 CDN）：\n要求：{prompt}\n\n现有 HTML：\n{previous}"
                );
                let result = crate::llm::ask(
                    &config,
                    crate::llm::generation_system_prompt(),
                    &user,
                );
                let _ = sender.send(result);
            });
            self.generate_rx = Some(receiver);
            self.wasm_lines = Some(vec!["AI 继续修改生成…".to_string()]);
            self.panel.visible = true;
            self.panel.title = "AI 修改生成".to_string();
            self.show_status("AI 继续修改中…");
            self.window.request_redraw();
            return;
        }
        if self.generate_offline || crate::llm::Config::from_env().is_none() {
            self.generate_offline = false;
            let root = std::env::current_dir().unwrap_or_default();
            let app = crate::appgen::generate_with_root(&prompt, &root);
            let bytes = app.html.len();
            self.open_generated_html(&app.html);
            self.show_status(&format!(
                "离线已生成 {}（{bytes} 字节）；检查后 Ctrl+S 保存",
                app.kind
            ));
            self.window.request_redraw();
            return;
        }
        let Some(config) = crate::llm::Config::from_env() else {
            self.show_status("未配置 LLM");
            return;
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let user = format!("用户需求：{prompt}");
            let result = crate::llm::ask(
                &config,
                crate::llm::generation_system_prompt(),
                &user,
            );
            let _ = sender.send(result);
        });
        self.generate_rx = Some(receiver);
        self.wasm_lines = Some(vec![
            "AI 生成应用…".to_string(),
            "生成完成后会在新标签页打开 generated.html".to_string(),
        ]);
        self.panel.visible = true;
        self.panel.title = "AI 生成应用".to_string();
        self.show_status("AI 生成中…");
        self.window.request_redraw();
    }

    fn poll_generate(&mut self) {
        let Some(receiver) = self.generate_rx.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(answer)) => {
                let html = crate::llm::clean_html(&answer);
                let lower = html.to_lowercase();
                if !lower.contains("<html") && !lower.contains("<!doctype") {
                    self.wasm_lines = Some(vec![
                        "AI 返回内容不是 HTML，未写入标签页。".to_string(),
                    ]);
                    self.show_status("AI 生成失败：输出不是 HTML");
                    self.window.request_redraw();
                    return;
                }
                let mut editor = Editor::new();
                editor.file_name = "generated.html".to_string();
                editor.replace_all_undoable(&html);
                self.add_tab(editor, true);
                self.panel.visible = false;
                self.show_status(&format!(
                    "AI 已生成 generated.html（{} 字节）；检查后 Ctrl+S 保存",
                    html.len()
                ));
                self.window.request_redraw();
            }
            Ok(Err(err)) => {
                self.wasm_lines = Some(vec![format!("AI 生成失败：{err}")]);
                self.show_status("AI 生成失败");
                self.window.request_redraw();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => self.generate_rx = Some(receiver),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn run_plugin(&mut self, path: &std::path::Path) {
        let name = path.display().to_string();
        let plugin_path = path.to_path_buf();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = crate::plugins::run(&plugin_path).map_err(|err| format!("{err:#}"));
            let _ = sender.send(result);
        });
        self.plugin_name = name.clone();
        self.plugin_rx = Some(receiver);
        self.wasm_lines = Some(vec![format!("插件运行中：{name}")]);
        self.panel.visible = true;
        self.panel.title = format!("插件 · {name}");
        self.show_status(&format!("插件运行中：{name}"));
        self.window.request_redraw();
    }

    fn poll_plugin(&mut self) {
        let Some(receiver) = self.plugin_rx.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(run)) => {
                let mut lines = vec![format!("插件：{}", self.plugin_name)];
                lines.push(format!(
                    "on_load/run = {}  fuel={}",
                    run.value, run.fuel_used
                ));
                for log in &run.logs {
                    lines.push(format!("log: {log}"));
                }
                self.wasm_lines = Some(lines);
                self.wasm_value = Some(run.value);
                self.wasm_logs = run.logs;
                self.show_status("插件运行完成");
                self.window.request_redraw();
            }
            Ok(Err(err)) => {
                self.wasm_lines = Some(vec![format!("插件运行失败：{err}")]);
                self.show_status("插件运行失败");
                self.window.request_redraw();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => self.plugin_rx = Some(receiver),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn scan_plugins(&mut self) {
        let root = std::env::current_dir().unwrap_or_default();
        let plugins = crate::plugins::scan(&root);
        let mut lines = vec![format!("插件目录：{}", crate::plugins::plugin_dir(&root).display())];
        if plugins.is_empty() {
            lines.push("没有 .wasm 插件（拖入窗口或放到 .mynova/plugins/）".to_string());
        }
        for plugin in &plugins {
            lines.push(format!("{}  ← {}", plugin.name, plugin.path.display()));
        }
        self.wasm_lines = Some(lines);
        self.panel.visible = true;
        self.panel.title = "WASM 插件".to_string();
        self.show_status(&format!("发现 {} 个插件", plugins.len()));
        self.window.request_redraw();
    }

    /// 拖入文件：.wasm 当插件运行，其它交给打开文件。
    pub fn open_dropped_file(&mut self, path: std::path::PathBuf) -> bool {
        if path.extension().and_then(|ext| ext.to_str()) == Some("wasm") {
            self.run_plugin(&path);
            true
        } else {
            match self.open_path(path) {
                Ok(()) => true,
                Err(err) => {
                    self.show_status(&format!("打开拖入文件失败：{err:#}"));
                    false
                }
            }
        }
    }

    fn feedback_bundle(&mut self) {
        let root = std::env::current_dir().unwrap_or_default();
        match crate::feedback::bundle(&root) {
            Ok(path) => {
                self.show_status(&format!("反馈包已生成：{}", path.display()));
                crate::update::open_url(crate::feedback::ISSUE_URL);
            }
            Err(err) => self.show_status(&format!("反馈包生成失败：{err}")),
        }
    }

    fn check_update(&mut self) {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::update::fetch_latest());
        });
        self.update_rx = Some(receiver);
        self.show_status("正在检查更新…");
    }

    fn maybe_record_debug_snapshot(&mut self) {
        if !self.debug.active || self.debug.variables.is_empty() {
            return;
        }
        let line = self.debug.frames.first().map(|frame| frame.line).unwrap_or(0);
        let file = self
            .debug
            .frames
            .first()
            .and_then(|frame| frame.path.clone())
            .unwrap_or_else(|| self.editor.file_name.clone());
        let exception = self.debug.status.contains("异常")
            || self.debug.status.to_lowercase().contains("exception");
        if self.debug.snapshots.last().is_some_and(|snapshot| {
            snapshot.line == line
                && snapshot.file == file
                && snapshot.variables == self.debug.variables
                && snapshot.exception == exception
                && snapshot.status == self.debug.status
        }) {
            return;
        }
        let seq = self.debug.snapshots.last().map(|s| s.seq + 1).unwrap_or(1);
        self.debug.snapshots.push(DebugSnapshot {
            seq,
            line,
            file: file.clone(),
            variables: self.debug.variables.clone(),
            exception,
            status: self.debug.status.clone(),
        });
        if self.debug.snapshots.len() > 50 {
            let remove = self.debug.snapshots.len() - 50;
            self.debug.snapshots.drain(0..remove);
        }
        self.debug.snapshot_selected = self.debug.snapshots.len().saturating_sub(1);
        let dir = std::env::current_dir()
            .unwrap_or_default()
            .join(".mynova")
            .join("debug");
        let _ = std::fs::create_dir_all(&dir);
        let payload: Vec<serde_json::Value> = self
            .debug
            .snapshots
            .iter()
            .map(|snapshot| {
                serde_json::json!({
                    "seq": snapshot.seq,
                    "line": snapshot.line,
                    "file": snapshot.file,
                    "variables": snapshot.variables,
                    "exception": snapshot.exception,
                    "status": snapshot.status,
                })
            })
            .collect();
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            let _ = std::fs::write(dir.join("timeline.json"), text);
        }
    }

    fn toggle_debug_timeline(&mut self) {
        if self.debug.timeline {
            self.debug.timeline = false;
            self.panel.visible = false;
        } else {
            self.agent_panel = false;
            self.problems_panel = false;
            self.debug.timeline = true;
            self.panel.visible = true;
            self.show_status(&format!(
                "调试时间轴：{} 个快照（导出 .mynova/debug/timeline.json）",
                self.debug.snapshots.len()
            ));
        }
        self.window.request_redraw();
    }

    fn open_agent_diff(&mut self) {
        let Some(proposal) = self.agent_proposals.get(self.agent_selected) else {
            self.show_status("没有可审阅的 AI 提案");
            return;
        };
        let root = std::env::current_dir().unwrap_or_default();
        let target = root.join(&proposal.path);
        let bytes = std::fs::read(&target).unwrap_or_default();
        let base_sha256 = sha256_hex(&bytes);
        let old = String::from_utf8_lossy(&bytes).to_string();
        let diff = crate::agent_diff::diff(&old, &proposal.content);
        if !diff.changed() {
            self.show_status("提案与当前文件一致，没有 diff");
            return;
        }
        self.agent_diff = Some(AgentDiffView {
            proposal_id: proposal.id.clone(),
            path: proposal.path.clone(),
            diff,
            selected: 0,
            base_sha256,
        });
        self.agent_diff_side = false;
        self.agent_panel = false;
        self.problems_panel = false;
        self.panel.visible = true;
        self.show_status("Diff 审阅：↑/↓ 选块，A 切换，Shift+A 全接受，Shift+R 全拒绝，Enter 应用");
        self.window.request_redraw();
    }

    fn side_diff_view(&self) -> Option<mynova_gpu::SideDiffView> {
        use crate::agent_diff::DiffKind;
        use mynova_gpu::{SideDiffRow, SideDiffView};

        let view = self.agent_diff.as_ref()?;
        let (side_rows, scroll) = crate::agent_diff::side_rows(&view.diff.lines, view.selected);
        let same = self.theme.fg;
        let add = [110, 220, 150];
        let del = [235, 120, 120];
        let dim = [120, 120, 120];
        let rows = side_rows
            .into_iter()
            .map(|row| SideDiffRow {
                left: row.left,
                right: row.right,
                left_color: match row.left_kind {
                    Some(DiffKind::Delete) => del,
                    Some(DiffKind::Same) => same,
                    _ => dim,
                },
                right_color: match row.right_kind {
                    Some(DiffKind::Add) => add,
                    Some(DiffKind::Same) => same,
                    _ => dim,
                },
            })
            .collect();
        Some(SideDiffView {
            title: format!(
                "Diff 左右分屏 · {} · 已接受 {}/{} · V 切回统一",
                view.path,
                view.diff.hunks.iter().filter(|hunk| hunk.accepted).count(),
                view.diff.hunks.len()
            ),
            rows,
            scroll,
            bg: self.theme.gutter_bg,
            fg: self.theme.fg,
            divider: self.theme.status_bg,
        })
    }
    fn toggle_agent_diff_hunk(&mut self) {
        let Some(view) = self.agent_diff.as_mut() else {
            return;
        };
        let Some(hunk) = view.diff.hunks.get_mut(view.selected) else {
            return;
        };
        hunk.accepted = !hunk.accepted;
        self.window.request_redraw();
    }

    fn set_all_hunks(&mut self, accepted: bool) {
        let Some(view) = self.agent_diff.as_mut() else {
            return;
        };
        for hunk in &mut view.diff.hunks {
            hunk.accepted = accepted;
        }
        self.show_status(if accepted {
            "已接受全部 hunk；Enter 应用"
        } else {
            "已拒绝全部 hunk；Enter 保持原文"
        });
        self.window.request_redraw();
    }

    fn apply_agent_diff(&mut self) {
        let Some(view) = self.agent_diff.as_ref() else {
            return;
        };
        let relative_str = view.path.clone();
        let base_sha256 = view.base_sha256.clone();
        let accepted = view.diff.hunks.iter().filter(|hunk| hunk.accepted).count();
        let total = view.diff.hunks.len();
        let content = view.diff.apply();
        let root = std::env::current_dir().unwrap_or_default();
        let relative = std::path::Path::new(&relative_str);
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            self.show_status("提案路径非法，拒绝写入");
            return;
        }
        if let Some(owner) = diff_lock_owner(&root, &relative_str) {
            self.show_status(&format!("文件被 {owner} 锁定，拒绝写入"));
            return;
        }
        let target = root.join(relative);
        let current = std::fs::read(&target).unwrap_or_default();
        if sha256_hex(&current) != base_sha256 {
            self.show_status("文件在 Diff 打开后已变化，请重新打开 Diff");
            return;
        }
        let original = std::fs::read(&target).ok();
        if target.exists() {
            if let Err(err) = backup_diff_file(&root, &target) {
                self.show_status(&format!("Diff 备份失败，拒绝写入：{err}"));
                return;
            }
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = target.with_extension("mynova-diff-tmp");
        if std::fs::write(&tmp, &content).is_err() || std::fs::rename(&tmp, &target).is_err() {
            let _ = std::fs::remove_file(&tmp);
            match &original {
                Some(data) => {
                    let _ = std::fs::write(&target, data);
                }
                None => {
                    let _ = std::fs::remove_file(&target);
                }
            }
            self.show_status("Diff 写入失败，已恢复原文件");
            return;
        }
        let _ = std::fs::remove_file(
            root.join(".mynova")
                .join("agent")
                .join("proposals")
                .join(format!("{}.json", view.proposal_id)),
        );
        audit_diff_apply(&root, &relative_str, accepted, total);
        if self.editor.file_path.as_ref() == Some(&target) {
            self.reload_from_disk();
        }
        self.agent_diff = None;
        self.agent_diff_side = false;
        self.show_status(&format!(
            "已按 hunk 应用 {relative_str}（接受 {accepted}/{total} 块，已备份）"
        ));
        self.load_agent_proposals();
        self.window.request_redraw();
    }

    fn python_interpreter(&self) -> String {
        self.python_envs
            .get(self.python_env_index)
            .map(|env| env.interpreter.display().to_string())
            .unwrap_or_else(|| "python".to_string())
    }

    fn load_theme_json(&mut self) {
        if self.custom_theme_loaded {
            return;
        }
        self.custom_theme_loaded = true;
        let path = std::env::var("MYNOVA_THEME")
            .ok()
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .map(|dir| dir.join(".mynova").join("theme.json"))
            });
        let Some(path) = path else { return };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            self.show_status("theme.json 解析失败（JSON 无效）");
            return;
        };
        fn color(json: &serde_json::Value, key: &str) -> Option<[u8; 3]> {
            let raw = json.get(key)?.as_str()?.trim().trim_start_matches('#');
            if raw.len() != 6 {
                return None;
            }
            let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
            let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
            let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
            Some([r, g, b])
        }
        let mut theme = self.theme;
        if let Some(value) = color(&json, "bg") {
            theme.bg = value;
        }
        if let Some(value) = color(&json, "fg") {
            theme.fg = value;
        }
        if let Some(value) = color(&json, "cursor") {
            theme.cursor = value;
        }
        if let Some(value) = color(&json, "selection") {
            theme.selection = value;
        }
        if let Some(value) = color(&json, "line_highlight") {
            theme.line_highlight = value;
        }
        if let Some(value) = color(&json, "gutter_bg") {
            theme.gutter_bg = value;
        }
        if let Some(value) = color(&json, "status_bg") {
            theme.status_bg = value;
        }
        if let Some(value) = color(&json, "status_fg") {
            theme.status_fg = value;
        }
        self.theme = theme;
        // 顺序与 syntax_color 的索引一致：Builtin,Keyword,String,Comment,Number,Function,Decorator
        self.custom_syntax = [
            color(&json, "builtin"),
            color(&json, "keyword"),
            color(&json, "string"),
            color(&json, "comment"),
            color(&json, "number"),
            color(&json, "function"),
            color(&json, "decorator"),
        ];
        self.show_status(&format!("已加载主题：{}", path.display()));
    }

    pub fn toggle_theme(&mut self) {
        if self.theme.bg[0] == 36 {
            self.theme = Theme {
                bg: [240, 240, 240],
                fg: [30, 30, 30],
                cursor: [0, 0, 255],
                selection: [200, 210, 230],
                line_highlight: [230, 235, 240],
                gutter_bg: [225, 225, 225],
                status_bg: [200, 200, 200],
                status_fg: [30, 30, 30],
            };
            self.show_status("切换到亮色主题");
        } else {
            self.theme = Theme::default();
            self.show_status("切换到暗色主题");
        }
        self.window.request_redraw();
    }

    // ── 光标移动 ────────────────────────────────────────────────

    fn move_extras_horizontal(&mut self, delta: isize) {
        let rope = &self.editor.rope;
        for cursor in &mut self.editor.extra_cursors {
            let line_start = rope.line_start(cursor.pos);
            let line_end = rope.line_end(cursor.pos);
            let pos = if delta < 0 {
                cursor.pos.saturating_sub(1).max(line_start)
            } else {
                (cursor.pos + 1).min(line_end)
            };
            cursor.pos = pos;
            cursor.line = rope.line_at_pos(pos);
            cursor.col = rope.col_at_pos(pos);
        }
    }

    fn move_extras_vertical(&mut self, delta: isize) {
        let rope = &self.editor.rope;
        let line_count = rope.line_count();
        for cursor in &mut self.editor.extra_cursors {
            let target = cursor.line as isize + delta;
            if target < 0 || target >= line_count as isize {
                continue;
            }
            let line = target as usize;
            let col = cursor.col.min(rope.get_line(line).chars().count());
            let pos = rope.line_start_of(line) + col;
            cursor.pos = pos;
            cursor.line = line;
            cursor.col = col;
        }
    }

    fn move_vertical(&mut self, delta: isize, extend: bool) -> bool {
        let line = self.editor.cursor.line as isize;
        let target = line + delta;
        let max_line = self.editor.rope.line_count() as isize - 1;
        if target < 0 || target > max_line {
            return false;
        }
        let target = target as usize;
        let start = self.editor.rope.line_start_of(target);
        let end = self.editor.rope.line_end_of(target);
        let pos = (start + self.editor.cursor.col).min(end);
        if extend {
            self.editor.move_cursor_with_selection(pos);
        } else {
            self.editor.move_cursor_to(pos);
        }
        true
    }

    fn move_horizontal(&mut self, delta: isize, extend: bool) {
        if !extend && !self.editor.selection.is_empty() {
            let (start, end) = self.editor.selection.get_range();
            let pos = if delta < 0 { start } else { end };
            self.editor.move_cursor_to(pos);
            return;
        }
        let pos = if delta < 0 {
            self.editor.cursor.pos.saturating_sub(1)
        } else {
            (self.editor.cursor.pos + 1).min(self.editor.rope.len())
        };
        if extend {
            self.editor.move_cursor_with_selection(pos);
        } else {
            self.editor.move_cursor_to(pos);
        }
    }

    fn report_cursor(&mut self) {
        // 行/列已经常驻状态栏；光标一动就清掉过期的临时提示。
        self.status_message.clear();
        self.status_timer = 0;
    }

    // ── 输入法 ──────────────────────────────────────────────────

    pub fn on_ime(&mut self, ime: Ime) -> bool {
        match ime {
            Ime::Preedit(text, _) => {
                self.preedit = text;
                true
            }
            Ime::Commit(text) if !text.is_empty() => {
                self.preedit.clear();
                // 与键盘输入一致：多光标时每个光标都插入。
                self.editor.insert_text_multi(&text);
                self.is_modified = true;
                self.update_title();
                self.report_cursor();
                true
            }
            Ime::Enabled => true,
            _ => false,
        }
    }

    // ── 键盘 ────────────────────────────────────────────────────

    pub fn handle_key_event(&mut self, key_event: KeyEvent) -> bool {
        if self.pending_refactor.is_some() {
            match &key_event.logical_key {
                Key::Named(NamedKey::Enter) => {
                    self.commit_pending_refactor();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.pending_refactor = None;
                    self.show_status("已取消重构");
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }
        if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
            eprintln!("KEY {:?} mods={:?}", key_event, self.modifiers);
        }
        if key_event.state != ElementState::Pressed {
            return false;
        }
        // 终端多实例快捷键要在 PTY 输入之前处理（聚焦终端时也会被吞掉）。
        if self.modifiers.control_key() && self.modifiers.shift_key() {
            if let Key::Character(ch) = &key_event.logical_key {
                if ch.eq_ignore_ascii_case("t") {
                    self.terminal_new();
                    return true;
                }
                if ch.eq_ignore_ascii_case("d") {
                    self.toggle_terminal_split();
                    return true;
                }
                if ch.eq_ignore_ascii_case("j") {
                    self.toggle_terminal_focus();
                    return true;
                }
                if let Ok(index) = ch.parse::<usize>() {
                    if (1..=9).contains(&index) {
                        self.terminal_switch(index - 1);
                        return true;
                    }
                }
                if let Some(index) = shifted_digit(ch) {
                    self.terminal_switch(index - 1);
                    return true;
                }
            }
        }
        if self.debug.timeline && self.panel.visible && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.debug.snapshot_selected =
                        self.debug.snapshot_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.debug.snapshot_selected + 1 < self.debug.snapshots.len() {
                        self.debug.snapshot_selected += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.debug.timeline = false;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if self.agent_diff.is_some() && self.panel.visible && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    if let Some(view) = self.agent_diff.as_mut() {
                        view.selected = view.selected.saturating_sub(1);
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if let Some(view) = self.agent_diff.as_mut() {
                        if view.selected + 1 < view.diff.hunks.len() {
                            view.selected += 1;
                        }
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(ch) if ch.eq_ignore_ascii_case("v") => {
                    self.agent_diff_side = !self.agent_diff_side;
                    self.show_status(if self.agent_diff_side {
                        "Diff 左右分屏：V 切回统一视图，↑/↓ 选块"
                    } else {
                        "Diff 统一视图：V 切换左右分屏"
                    });
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(ch) if ch == "A" && self.modifiers.shift_key() => {
                    self.set_all_hunks(true);
                    return true;
                }
                Key::Character(ch) if ch == "R" && self.modifiers.shift_key() => {
                    self.set_all_hunks(false);
                    return true;
                }
                Key::Character(ch) if ch.eq_ignore_ascii_case("a") => {
                    self.toggle_agent_diff_hunk();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_agent_diff();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.agent_diff = None;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if self.agent_panel && self.panel.visible && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.agent_selected = self.agent_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.agent_selected + 1 < self.agent_proposals.len() {
                        self.agent_selected += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_agent_proposal();
                    return true;
                }
                Key::Character(ch) if ch.eq_ignore_ascii_case("r") => {
                    self.load_agent_proposals();
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(ch) if ch.eq_ignore_ascii_case("d") => {
                    self.open_agent_diff();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.agent_panel = false;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if self.quick_fixes.is_some() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.quick_fix_selected = self.quick_fix_selected.saturating_sub(1);
                    self.refresh_quick_fix_popup();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    let count = self.quick_fixes.as_ref().map(|items| items.len()).unwrap_or(0);
                    if self.quick_fix_selected + 1 < count {
                        self.quick_fix_selected += 1;
                    }
                    self.refresh_quick_fix_popup();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_quick_fix();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.quick_fixes = None;
                    self.hover = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        // snippet 占位符：Tab 依次跳到下一个；其他按键结束跳转状态。
        let is_tab = matches!(key_event.logical_key, Key::Named(NamedKey::Tab));
        if is_tab && !self.modifiers.control_key() && !self.snippet_nav.is_empty() {
            self.advance_snippet();
            return true;
        }
        if !is_tab {
            self.snippet_nav.clear();
            self.snippet_index = 0;
        }

        if matches!(key_event.logical_key, Key::Named(NamedKey::F12)) {
            self.menu_open = if self.menu_open.is_some() {
                None
            } else {
                Some(0)
            };
            self.menu_item = 0;
            self.window.request_redraw();
            return true;
        }

        if self.menu_open.is_none()
            && self.modifiers.alt_key()
            && !self.modifiers.control_key()
        {
            if let Key::Character(ch) = &key_event.logical_key {
                let index = match ch.to_lowercase().as_str() {
                    "f" => Some(0),
                    "e" => Some(1),
                    "r" => Some(2),
                    "v" => Some(3),
                    "p" => Some(4),
                    "h" => Some(5),
                    _ => None,
                };
                if let Some(index) = index {
                    self.menu_open = Some(index);
                    self.menu_item = 0;
                    self.window.request_redraw();
                    return true;
                }
            }
        }

        if let Some(open) = self.menu_open {
            if self.menu_sub {
                let children = submenu_for(open, self.menu_item).unwrap_or(&[]);
                match &key_event.logical_key {
                    Key::Named(NamedKey::Escape) | Key::Named(NamedKey::ArrowLeft) => {
                        self.menu_sub = false;
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        self.menu_sub_item =
                            self.menu_advance(self.menu_sub_item, -1, children);
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        self.menu_sub_item =
                            self.menu_advance(self.menu_sub_item, 1, children);
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::Enter) => {
                        if let Some(name) = children.get(self.menu_sub_item).copied() {
                            self.menu_sub = false;
                            self.menu_open = None;
                            self.execute_menu_item(name);
                        }
                        return true;
                    }
                    _ => {}
                }
            } else {
                match &key_event.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        self.menu_open = None;
                        self.menu_sub = false;
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        self.menu_item = self.menu_advance(self.menu_item, -1, MENUS[open].1);
                        self.menu_sub = false;
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        self.menu_item = self.menu_advance(self.menu_item, 1, MENUS[open].1);
                        self.menu_sub = false;
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        if submenu_for(open, self.menu_item).is_some() {
                            self.menu_sub = true;
                            self.menu_sub_item = 0;
                            self.window.request_redraw();
                            return true;
                        }
                    }
                    Key::Named(NamedKey::Enter) => {
                        if submenu_for(open, self.menu_item).is_some() {
                            self.menu_sub = true;
                            self.menu_sub_item = 0;
                            self.window.request_redraw();
                            return true;
                        }
                        let index = self.menu_item.min(MENUS[open].1.len().saturating_sub(1));
                        let name = MENUS[open].1[index];
                        self.menu_open = None;
                        self.execute_menu_item(name);
                        return true;
                    }
                    _ => {}
                }
            }
        }

        if self.conflict_modal {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowLeft)
                | Key::Named(NamedKey::ArrowRight)
                | Key::Named(NamedKey::Tab) => {
                    self.conflict_selected = (self.conflict_selected + 1) % 3;
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    let action = self.conflict_selected;
                    self.apply_conflict(action);
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.conflict_modal = false;
                    self.show_status("已取消保存");
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        // 调试线程：面板里 ↑↓ 选择线程，Enter 切换（只在调试暂停且多线程时生效）。
        if self.panel.visible
            && self.debug.active
            && self.debug.threads.len() > 1
            && self.palette.is_none()
            && self.completion.is_none()
            && self.condition_input.is_none()
            && self.eval_input.is_none()
            && !self.show_runs
            && !self.show_outline
            && !self.show_conflicts
            && self.diff_lines.is_none()
        {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.debug.thread_selected = self.debug.thread_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.debug.thread_selected + 1 < self.debug.threads.len() {
                        self.debug.thread_selected += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.switch_debug_thread();
                    return true;
                }
                _ => {}
            }
        }

        // 导出目录：只响应 Esc（关闭）。
        if self.panel.visible && self.show_exports {
            if matches!(key_event.logical_key, Key::Named(NamedKey::Escape)) {
                self.show_exports = false;
                self.panel.visible = false;
                self.window.request_redraw();
                return true;
            }
        }

        if self.panel.visible && self.show_outline && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.outline_selected = self.outline_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.outline_selected + 1 < self.outline_items.len() {
                        self.outline_selected += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.jump_outline();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.show_outline = false;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.panel.visible && self.show_conflicts && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() => {
                    let choice = match ch.to_lowercase().as_str() {
                        "o" => Some(mynova_core::ConflictChoice::Ours),
                        "t" => Some(mynova_core::ConflictChoice::Theirs),
                        "b" => Some(mynova_core::ConflictChoice::Both),
                        _ => None,
                    };
                    if let Some(choice) = choice {
                        self.choose_conflict(choice);
                    }
                    return true;
                }
                Key::Named(NamedKey::ArrowUp) => {
                    self.conflict_index = self.conflict_index.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.conflict_index + 1 < self.conflict_hunks.len() {
                        self.conflict_index += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.show_conflicts = false;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.panel.visible && self.notebook_cell_list.is_some() && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    if self.modifiers.alt_key() {
                        self.notebook_move_cell(-1);
                        return true;
                    }
                    self.notebook_selected = self.notebook_selected.saturating_sub(1);
                    self.refresh_notebook_panel();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.modifiers.alt_key() {
                        self.notebook_move_cell(1);
                        return true;
                    }
                    let count = self
                        .notebook_cell_list
                        .as_ref()
                        .map(|cells| cells.len())
                        .unwrap_or(0);
                    if self.notebook_selected + 1 < count {
                        self.notebook_selected += 1;
                    }
                    self.refresh_notebook_panel();
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(ch) if ch.eq_ignore_ascii_case("z") => {
                    self.notebook_output_collapsed = !self.notebook_output_collapsed;
                    self.refresh_notebook_panel();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    if self.modifiers.shift_key() {
                        // Jupyter 习惯：Shift+Enter 运行当前 cell 并前进到下一格。
                        self.run_notebook_cell();
                        let count = self
                            .notebook_cell_list
                            .as_ref()
                            .map(|cells| cells.len())
                            .unwrap_or(0);
                        if self.notebook_selected + 1 < count {
                            self.notebook_selected += 1;
                            self.refresh_notebook_panel();
                            self.window.request_redraw();
                        }
                    } else {
                        self.run_notebook_cell();
                    }
                    return true;
                }
                Key::Named(NamedKey::F2) => {
                    self.notebook_edit_cell();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.panel.visible && self.show_runs && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.run_selected = self.run_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.run_selected + 1 < self.runs.len() {
                        self.run_selected += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Delete) => {
                    self.remove_run_selected();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    if self.run_detail {
                        self.open_run_scheme();
                    } else if self.runs.get(self.run_selected).is_some() {
                        self.run_detail = true;
                        self.window.request_redraw();
                    }
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    if self.run_detail {
                        self.run_detail = false;
                        self.window.request_redraw();
                        return true;
                    }
                    self.show_runs = false;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.panel.visible && self.hunk_segments.is_some() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.hunk_index = self.hunk_index.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.hunk_index + 1 < self.hunk_choices.len() {
                        self.hunk_index += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(ch) if ch == "a" => {
                    if self.hunk_index < self.hunk_choices.len() {
                        self.hunk_choices[self.hunk_index] = false;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(ch) if ch == "b" => {
                    if self.hunk_index < self.hunk_choices.len() {
                        self.hunk_choices[self.hunk_index] = true;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_hunks();
                    return true;
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    self.hunk_choices.iter_mut().for_each(|choice| *choice = false);
                    self.apply_hunks();
                    return true;
                }
                Key::Named(NamedKey::ArrowRight) => {
                    self.hunk_choices.iter_mut().for_each(|choice| *choice = true);
                    self.apply_hunks();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.hunk_segments = None;
                    self.hunk_disk = None;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.panel.visible && self.diff_lines.is_some() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowLeft) => {
                    self.accept_disk_version();
                    return true;
                }
                Key::Named(NamedKey::ArrowRight) | Key::Named(NamedKey::Enter) => {
                    self.diff_lines = None;
                    self.diff_disk = None;
                    self.panel.visible = false;
                    self.show_status("已保留编辑器版本（未保存）");
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.diff_lines = None;
                    self.diff_disk = None;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.panel.visible && self.show_schemes && self.palette.is_none() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) => {
                    self.scheme_selected = self.scheme_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if self.scheme_selected + 1 < self.schemes.len() {
                        self.scheme_selected += 1;
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    if self.schemes.get(self.scheme_selected).is_some() {
                        self.scheme_detail = true;
                        self.window.request_redraw();
                    }
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    if self.scheme_detail {
                        self.scheme_detail = false;
                        self.window.request_redraw();
                        return true;
                    }
                    self.show_schemes = false;
                    self.panel.visible = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if self.restore_prompt.is_some() {
            match &key_event.logical_key {
                Key::Named(NamedKey::Enter) => {
                    self.restore_latest();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.restore_prompt = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if self.clear_backup_confirm {
            match &key_event.logical_key {
                Key::Named(NamedKey::Enter) => {
                    let removed = crate::backup::clear_all();
                    self.clear_backup_confirm = false;
                    self.restore_prompt = None;
                    self.show_status(&format!("已删除 {removed} 个备份文件"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.clear_backup_confirm = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if self.shortcuts_modal {
            match &key_event.logical_key {
                Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Escape) => {
                    self.shortcuts_modal = false;
                    self.window.request_redraw();
                }
                _ => {}
            }
            return true;
        }

        if self.about_modal {
            match &key_event.logical_key {
                Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Escape) => {
                    self.about_modal = false;
                    self.window.request_redraw();
                }
                _ => {}
            }
            return true;
        }

        if let Some(mut palette) = self.palette.take() {
            let mut run: Option<&'static str> = None;
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() => palette.query.push_str(ch),
                Key::Named(NamedKey::Space) if !self.modifiers.control_key() => palette.query.push(' '),
                Key::Named(NamedKey::Backspace) => {
                    palette.query.pop();
                }
                Key::Named(NamedKey::ArrowUp) => {
                    palette.selected = palette.selected.saturating_sub(1);
                }
                Key::Named(NamedKey::ArrowDown) => palette.selected += 1,
                Key::Named(NamedKey::Enter) => {
                    let names = palette_commands(&palette.query);
                    run = names.get(palette.selected).copied();
                }
                Key::Named(NamedKey::Escape) => {
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
            if let Some(name) = run {
                self.execute_command(name);
            } else {
                let len = palette_commands(&palette.query).len();
                palette.selected = palette.selected.min(len.saturating_sub(1));
                self.palette = Some(palette);
                self.window.request_redraw();
            }
            return true;
        }

        if let Some(input) = self.eval_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.eval_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.eval_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.eval_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.commit_eval_input();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.eval_input = None;
                    self.show_status("已取消调试求值");
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if let Some((line, input)) = self.condition_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.condition_input = Some((line, format!("{input}{ch}")));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.condition_input = Some((line, format!("{input} ")));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.condition_input = Some((line, next));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.commit_condition_input();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.condition_input = None;
                    self.show_status("已取消条件断点输入");
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        if let Some((path, input)) = self.rename_target.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.rename_target = Some((path, format!("{input}{ch}")));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.rename_target = Some((path, next));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.commit_rename();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.rename_target = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }
        if self.delete_target.is_some() {
            match &key_event.logical_key {
                Key::Named(NamedKey::Enter) => {
                    self.commit_delete();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.delete_target = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.scheme_acceptance_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.scheme_acceptance_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.scheme_acceptance_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.scheme_acceptance_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_scheme_acceptance();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.scheme_acceptance_input = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.scheme_goal_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.scheme_goal_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.scheme_goal_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.scheme_goal_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_scheme_goal();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.scheme_goal_input = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.scheme_title_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.scheme_title_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.scheme_title_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.scheme_title_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_scheme_title();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.scheme_title_input = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.rename_calls_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.rename_calls_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.rename_calls_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_rename_callsites();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.rename_calls_input = None;
                    self.rename_calls_old = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.generate_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.generate_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.generate_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.generate_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_generate_app();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.generate_input = None;
                    self.show_status("已取消生成");
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.extract_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.extract_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.extract_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.extract_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_extract_function();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.extract_input = None;
                    self.extract_range = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.rename_symbol_input.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() && !ch.is_empty() => {
                    self.rename_symbol_input = Some(format!("{input}{ch}"));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.rename_symbol_input = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) => {
                    self.rename_symbol_input = Some(format!("{input} "));
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.apply_symbol_rename();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.rename_symbol_input = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if let Some(input) = self.goto_line.clone() {
            match &key_event.logical_key {
                Key::Character(ch) if ch.chars().all(|c| c.is_ascii_digit()) => {
                    if input.len() < 8 {
                        self.goto_line = Some(format!("{input}{ch}"));
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    let mut next = input;
                    next.pop();
                    self.goto_line = Some(next);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    let total = self.editor.rope.line_count();
                    if let Some(line) = parse_goto_line(&input, total) {
                        self.goto_line = None;
                        self.editor.move_cursor_to(self.editor.rope.line_start_of(line));
                        self.ensure_cursor_visible();
                        self.show_status(&format!("跳到第 {} 行", line + 1));
                    } else {
                        self.show_status("行号无效");
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.goto_line = None;
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }

        if self.close_confirm {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowLeft)
                | Key::Named(NamedKey::ArrowRight)
                | Key::Named(NamedKey::Tab) => {
                    self.close_selected = (self.close_selected + 1) % 3;
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    let action = self.close_selected;
                    self.confirm_close(action);
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.close_confirm = false;
                    self.show_status("已取消退出");
                    self.window.request_redraw();
                    return true;
                }
                _ => return true,
            }
        }
        if self.git_commit_modal {
            match &key_event.logical_key {
                Key::Character(ch) if !self.modifiers.control_key() => {
                    self.git_commit_message.push_str(ch);
                }
                Key::Named(NamedKey::Space) if !self.modifiers.control_key() => {
                    self.git_commit_message.push(' ');
                }
                Key::Named(NamedKey::Backspace) => {
                    self.git_commit_message.pop();
                }
                Key::Named(NamedKey::Enter) => {
                    self.commit_git_message();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.git_commit_modal = false;
                    self.show_status("已取消提交");
                }
                _ => {}
            }
            self.window.request_redraw();
            return true;
        }
        if self.settings_modal {
            // 模态期间的按键全部吞掉：以前没有这个分支，字母会落进正文
            // （设置框底下看不到），属于能改坏文件的交互缺陷。
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowUp) | Key::Named(NamedKey::ArrowLeft) => {
                    self.settings_selected = setting_step(self.settings_selected, false);
                }
                Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::ArrowRight) => {
                    self.settings_selected = setting_step(self.settings_selected, true);
                }
                Key::Named(NamedKey::Tab) => {
                    self.settings_selected =
                        setting_step(self.settings_selected, !self.modifiers.shift_key());
                }
                Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space) => {
                    let index = self.settings_selected.min(SETTINGS_BUTTONS - 1);
                    self.activate_setting(index);
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.settings_modal = false;
                    self.show_status("已关闭设置");
                }
                _ => {}
            }
            self.window.request_redraw();
            return true;
        }
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        if matches!(key_event.logical_key, Key::Named(NamedKey::F12)) {
            self.start_extract_function();
            return true;
        }
        if ctrl && shift {
            if let Key::Character(ch) = &key_event.logical_key {
                if ch.eq_ignore_ascii_case("u") {
                    self.start_extract_function();
                    return true;
                }
            }
        }
        let alt = self.modifiers.alt_key();

        if self.editor.is_find_mode && alt && !ctrl {
            if let Key::Character(ch) = &key_event.logical_key {
                if ch.eq_ignore_ascii_case("c") {
                    self.find_case_sensitive = !self.find_case_sensitive;
                    self.update_find();
                    self.show_status(if self.find_case_sensitive {
                        "区分大小写：开"
                    } else {
                        "区分大小写：关"
                    });
                    self.window.request_redraw();
                    return true;
                }
                if ch.eq_ignore_ascii_case("r") {
                    self.find_regex = !self.find_regex;
                    self.update_find();
                    self.show_status(if self.find_regex {
                        "正则搜索：开"
                    } else {
                        "正则搜索：关"
                    });
                    self.window.request_redraw();
                    return true;
                }
                if ch.eq_ignore_ascii_case("w") {
                    self.find_whole_word = !self.find_whole_word;
                    self.update_find();
                    self.show_status(if self.find_whole_word {
                        "全词匹配：开"
                    } else {
                        "全词匹配：关"
                    });
                    self.window.request_redraw();
                    return true;
                }
            }
        }

        if self.status_timer > 0 {
            self.status_timer -= 1;
            if self.status_timer == 0 {
                self.report_cursor();
            }
        }

        // 右键菜单按键
        if self.context_menu.is_some() {
            let mut action = 0u8;
            let count = self.context_items.len().max(1);
            if let Some(menu) = self.context_menu.as_mut() {
                match &key_event.logical_key {
                    Key::Named(NamedKey::ArrowDown) => {
                        menu.selected = (menu.selected + 1) % count;
                        action = 1;
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        menu.selected = (menu.selected + count - 1) % count;
                        action = 1;
                    }
                    Key::Named(NamedKey::Enter) => {
                        action = 2;
                    }
                    Key::Named(NamedKey::Escape) => {
                        action = 3;
                    }
                    _ => {
                        action = 4;
                    }
                }
            }
            match action {
                1 => {
                    self.window.request_redraw();
                    return true;
                }
                2 => {
                    let index = self
                        .context_menu
                        .as_ref()
                        .map(|menu| menu.selected)
                        .unwrap_or(0);
                    self.run_context_action(index);
                    self.window.request_redraw();
                    return true;
                }
                3 => {
                    self.context_menu = None;
                    self.window.request_redraw();
                    return true;
                }
                4 => {
                    self.context_menu = None;
                }
                _ => {}
            }
        }

        // 终端输入
        if self.terminal.focused {
            if let Some(pty) = &self.terminal.pty {
                // 回看：Shift+PageUp/PageDown（普通 PageUp 仍转发给程序）
                if shift {
                    match &key_event.logical_key {
                        Key::Named(NamedKey::PageUp) => {
                            self.terminal.scroll_back += crate::pty::PTY_ROWS;
                            self.window.request_redraw();
                            return true;
                        }
                        Key::Named(NamedKey::PageDown) => {
                            self.terminal.scroll_back = self
                                .terminal
                                .scroll_back
                                .saturating_sub(crate::pty::PTY_ROWS);
                            self.window.request_redraw();
                            return true;
                        }
                        _ => {}
                    }
                }
                // raw 模式：直接转发按键，shell/全屏程序自己回显
                if ctrl
                    && matches!(&key_event.logical_key, Key::Character(ch) if ch.eq_ignore_ascii_case("v"))
                {
                    let text = self.clipboard.clone();
                    if !text.is_empty() {
                        self.terminal.scroll_back = 0;
                        pty.send(&text);
                    }
                    self.window.request_redraw();
                    return true;
                }
                let ctrl_c = matches!(
                    &key_event.logical_key,
                    Key::Character(ch) if ctrl && ch.eq_ignore_ascii_case("c")
                );
                if ctrl_c
                    && self
                        .terminal
                        .selection
                        .map(|(start, end)| end > start)
                        .unwrap_or(false)
                {
                    self.copy_terminal_selection();
                    self.window.request_redraw();
                    return true;
                }
                let payload: Option<String> = match &key_event.logical_key {
                    Key::Character(c) if ctrl && c.eq_ignore_ascii_case("c") => {
                        Some("\u{3}".to_string())
                    }
                    Key::Character(c) if ctrl && c.eq_ignore_ascii_case("d") => {
                        Some("\u{4}".to_string())
                    }
                    Key::Character(c) if !ctrl => Some(c.to_string()),
                    Key::Named(NamedKey::Space) => Some(" ".to_string()),
                    Key::Named(NamedKey::Enter) => Some("\r".to_string()),
                    Key::Named(NamedKey::Backspace) => Some("\u{7f}".to_string()),
                    Key::Named(NamedKey::Tab) => Some("\t".to_string()),
                    Key::Named(NamedKey::Escape) => Some("\u{1b}".to_string()),
                    Key::Named(NamedKey::ArrowUp) => Some("\u{1b}[A".to_string()),
                    Key::Named(NamedKey::ArrowDown) => Some("\u{1b}[B".to_string()),
                    Key::Named(NamedKey::ArrowRight) => Some("\u{1b}[C".to_string()),
                    Key::Named(NamedKey::ArrowLeft) => Some("\u{1b}[D".to_string()),
                    Key::Named(NamedKey::Home) => Some("\u{1b}[H".to_string()),
                    Key::Named(NamedKey::End) => Some("\u{1b}[F".to_string()),
                    Key::Named(NamedKey::Delete) => Some("\u{1b}[3~".to_string()),
                    Key::Named(NamedKey::PageUp) => Some("\u{1b}[5~".to_string()),
                    Key::Named(NamedKey::PageDown) => Some("\u{1b}[6~".to_string()),
                    _ => None,
                };
                if let Some(payload) = payload {
                    self.terminal.scroll_back = 0;
                    self.terminal.selection = None;
                    pty.send(&payload);
                }
                self.window.request_redraw();
                return true;
            }
            match &key_event.logical_key {
                Key::Character(c) if ctrl && c.eq_ignore_ascii_case("c") => {
                    self.window.request_redraw();
                    return true;
                }
                Key::Character(c) if !ctrl => {
                    self.terminal.input.push_str(c);
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) if !ctrl => {
                    self.terminal.input.push(' ');
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    self.terminal.input.pop();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.run_terminal_command();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.terminal.focused = false;
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        // 项目搜索输入
        if self.sidebar.search_mode {
            match &key_event.logical_key {
                Key::Character(c) if !ctrl => {
                    self.sidebar.search_query.push_str(c);
                    self.update_project_search();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) if !ctrl => {
                    self.sidebar.search_query.push(' ');
                    self.update_project_search();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    self.sidebar.search_query.pop();
                    self.update_project_search();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.open_search_hit(self.sidebar.search_selected);
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.sidebar.search_mode = false;
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    let len = self.sidebar.search_hits.len();
                    if len > 0 {
                        self.sidebar.search_selected =
                            (self.sidebar.search_selected + 1).min(len - 1);
                    }
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::ArrowUp) => {
                    self.sidebar.search_selected =
                        self.sidebar.search_selected.saturating_sub(1);
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        // 查找/替换栏：输入进字段，而不是正文
        if self.editor.is_find_mode {
            if self.replace_confirm {
                match &key_event.logical_key {
                    Key::Named(NamedKey::ArrowLeft)
                    | Key::Named(NamedKey::ArrowRight)
                    | Key::Named(NamedKey::Tab) => {
                        self.confirm_selected = if self.confirm_selected == 0 { 1 } else { 0 };
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::Enter) => {
                        if self.confirm_selected == 0 {
                            self.replace_all();
                        } else {
                            self.replace_confirm = false;
                            self.show_status("已取消全部替换");
                            self.window.request_redraw();
                        }
                        return true;
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.replace_confirm = false;
                        self.show_status("已取消全部替换");
                        self.window.request_redraw();
                        return true;
                    }
                    _ => return true,
                }
            }
            if self.replace_active && self.replace_focus {
                match &key_event.logical_key {
                    Key::Character(c) if !ctrl => {
                        self.replace_query.push_str(c);
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::Space) if !ctrl => {
                        self.replace_query.push(' ');
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::Backspace) => {
                        self.replace_query.pop();
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::Tab) => {
                        self.replace_focus = false;
                        self.window.request_redraw();
                        return true;
                    }
                    Key::Named(NamedKey::Enter) if ctrl => {
                        self.request_replace_all();
                        return true;
                    }
                    Key::Named(NamedKey::Enter) if shift => {
                        self.goto_match(false);
                        return true;
                    }
                    Key::Named(NamedKey::Enter) => {
                        self.replace_one();
                        return true;
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.toggle_find();
                        return true;
                    }
                    _ => {}
                }
            }
            match &key_event.logical_key {
                Key::Character(c) if !ctrl => {
                    self.editor.find_query.push_str(c);
                    self.update_find();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Space) if !ctrl => {
                    self.editor.find_query.push(' ');
                    self.update_find();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    self.editor.find_query.pop();
                    self.update_find();
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Tab) if self.replace_active => {
                    self.replace_focus = true;
                    self.window.request_redraw();
                    return true;
                }
                Key::Named(NamedKey::Enter) if ctrl && self.replace_active => {
                    self.request_replace_all();
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.goto_match(!shift);
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.toggle_find();
                    return true;
                }
                _ => {}
            }
        }

        // 补全弹层按键
        let mut completion_action = 0u8;
        if let Some(state) = self.completion.as_mut() {
            match &key_event.logical_key {
                Key::Named(NamedKey::ArrowDown) => {
                    if !state.items.is_empty() {
                        state.selected = (state.selected + 1).min(state.items.len() - 1);
                    }
                    completion_action = 1;
                }
                Key::Named(NamedKey::ArrowUp) => {
                    state.selected = state.selected.saturating_sub(1);
                    completion_action = 1;
                }
                Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Tab) => {
                    completion_action = 2;
                }
                Key::Named(NamedKey::Escape) => {
                    completion_action = 3;
                }
                Key::Character(_) if !ctrl => {
                    completion_action = 4;
                }
                Key::Named(NamedKey::Space) if !ctrl => {
                    completion_action = 4;
                }
                _ => {}
            }
        }
        match completion_action {
            1 => {
                if let Some(state) = &self.completion {
                    if let Some(item) = state.items.get(state.selected) {
                        let detail = if !item.detail.is_empty() {
                            item.detail.clone()
                        } else {
                            plain_documentation(&item.documentation)
                        };
                        let label = item.label.clone();
                        if !detail.is_empty() {
                            self.show_status(&format!("{label}  {detail}"));
                        }
                    }
                }
                self.window.request_redraw();
                return true;
            }
            2 => {
                self.accept_completion();
                self.window.request_redraw();
                return true;
            }
            3 => {
                self.completion = None;
                self.completion_deadline = None;
                self.window.request_redraw();
                return true;
            }
            4 => {
                self.completion = None;
                self.completion_deadline = None;
            }
            _ => {}
        }

        // Ctrl 组合键
        if ctrl {
            if let Key::Named(NamedKey::Space) = &key_event.logical_key {
                self.trigger_completion();
                return true;
            }
            if let Key::Named(NamedKey::Tab) = &key_event.logical_key {
                self.cycle_tab(if shift { -1 } else { 1 });
                return true;
            }
            if let Key::Character(c) = &key_event.logical_key {
                match c.to_lowercase().as_str() {
                    "z" if shift => {
                        if self.editor.redo() {
                            self.is_modified = true;
                            self.update_title();
                            self.show_status("重做");
                            return true;
                        }
                        self.show_status("没有可重做的操作");
                        return true;
                    }
                    "z" => {
                        if self.editor.undo() {
                            self.is_modified = true;
                            self.update_title();
                            self.show_status("撤销");
                            return true;
                        }
                        self.show_status("没有可撤销的操作");
                        return true;
                    }
                    "y" => {
                        if self.editor.redo() {
                            self.is_modified = true;
                            self.update_title();
                            self.show_status("重做");
                            return true;
                        }
                        self.show_status("没有可重做的操作");
                        return true;
                    }
                    "a" => {
                        self.editor.select_all();
                        self.show_status(&format!("已选择 {} 个字符", self.editor.rope.len()));
                        return true;
                    }
                    "c" => {
                        self.clipboard = self.editor.get_selected_text();
                        if !self.clipboard.is_empty() {
                            self.show_status(&format!("已复制 {} 个字符", self.clipboard.chars().count()));
                        }
                        return true;
                    }
                    "x" => {
                        self.clipboard = self.editor.get_selected_text();
                        self.editor.delete_selection();
                        self.is_modified = true;
                        self.update_title();
                        if !self.clipboard.is_empty() {
                            self.show_status(&format!("已剪切 {} 个字符", self.clipboard.chars().count()));
                        }
                        return true;
                    }
                    "v" => {
                        if !self.clipboard.is_empty() {
                            let text = self.clipboard.clone();
                            self.editor.insert_text_multi(&text);
                            self.is_modified = true;
                            self.update_title();
                            self.show_status(&format!("已粘贴 {} 个字符", text.chars().count()));
                            return true;
                        }
                        self.show_status("剪贴板为空");
                        return true;
                    }
                    "s" => {
                        let _ = self.save_file();
                        return true;
                    }
                    "o" if shift => {
                        if let Some(path) = FileDialog::new().pick_folder() {
                            self.open_folder(path);
                        }
                        return true;
                    }
                    "o" => {
                        let _ = self.open_file();
                        return true;
                    }
                    "b" => {
                        self.sidebar.visible = !self.sidebar.visible;
                        self.window.request_redraw();
                        return true;
                    }
                    "f" if shift => {
                        self.start_project_search();
                        return true;
                    }
                    "n" => {
                        self.new_file();
                        return true;
                    }
                    "w" => {
                        self.close_tab();
                        return true;
                    }
                    "f" => {
                        if shift {
                            self.format_document();
                        } else {
                            self.toggle_find();
                        }
                        return true;
                    }
                    "p" => {
                        if shift {
                            self.palette = Some(PaletteState {
                                query: String::new(),
                                selected: 0,
                            });
                        }
                        return true;
                    }
                    "h" if shift => {
                        self.show_hover_at_cursor();
                        return true;
                    }
                    "h" => {
                        self.toggle_replace();
                        return true;
                    }
                    "g" => {
                        if self.editor.is_find_mode {
                            self.find_next();
                        } else {
                            self.goto_line = Some(String::new());
                            self.show_status("跳转到行：输入行号，Enter 确认 / Esc 取消");
                            self.window.request_redraw();
                        }
                        return true;
                    }
                    "t" if shift => {
                        self.terminal_new();
                        return true;
                    }
                    ch if shift && ch.chars().all(|c| c.is_ascii_digit()) => {
                        if let Ok(index) = ch.parse::<usize>() {
                            self.terminal_switch(index.saturating_sub(1));
                        }
                        return true;
                    }
                    "t" => {
                        self.toggle_theme();
                        return true;
                    }
                    "/" => {
                        self.editor.toggle_line_comment("# ");
                        self.is_modified = true;
                        self.update_title();
                        return true;
                    }
                    "m" if shift => {
                        self.toggle_problems();
                        return true;
                    }
                    "k" if shift => {
                        self.open_quick_fixes();
                        return true;
                    }
                    "i" if shift => {
                        self.show_signature_help();
                        return true;
                    }
                    "l" if shift => {
                        self.select_all_occurrences();
                        return true;
                    }
                    "d" => {
                        let line_num = self.editor.cursor.line + 1;
                        self.editor.delete_line();
                        self.is_modified = true;
                        self.update_title();
                        self.show_status(&format!("已删除第 {} 行", line_num));
                        return true;
                    }
                    "`" => {
                        self.toggle_panel();
                        return true;
                    }
                    "." => {
                        self.open_quick_fixes();
                        return true;
                    }
                    " " if shift => {
                        self.show_signature_help();
                        return true;
                    }
                    " " => {
                        self.trigger_completion();
                        return true;
                    }
                    _ => {}
                }
            }
        }

        match &key_event.logical_key {
            Key::Named(named) => match named {
                NamedKey::Backspace => {
                    self.editor.delete_backward();
                    self.is_modified = true;
                    self.update_title();
                    self.report_cursor();
                    true
                }
                NamedKey::Delete => {
                    if self.sidebar.visible && self.sidebar.selected.is_some() {
                        self.start_delete()
                    } else {
                        self.editor.delete_forward();
                        self.is_modified = true;
                        self.update_title();
                        self.report_cursor();
                        true
                    }
                }
                NamedKey::ArrowLeft => {
                    self.move_horizontal(-1, shift);
                    if shift {
                        self.editor.extend_extra_horizontal(-1);
                    } else {
                        self.move_extras_horizontal(-1);
                    }
                    self.report_cursor();
                    true
                }
                NamedKey::ArrowRight => {
                    self.move_horizontal(1, shift);
                    if shift {
                        self.editor.extend_extra_horizontal(1);
                    } else {
                        self.move_extras_horizontal(1);
                    }
                    self.report_cursor();
                    true
                }
                NamedKey::ArrowUp => {
                    let moved = self.move_vertical(-1, shift);
                    if shift {
                        self.editor.extend_extra_vertical(-1);
                    } else {
                        self.move_extras_vertical(-1);
                    }
                    self.report_cursor();
                    moved
                }
                NamedKey::ArrowDown => {
                    let moved = self.move_vertical(1, shift);
                    if shift {
                        self.editor.extend_extra_vertical(1);
                    } else {
                        self.move_extras_vertical(1);
                    }
                    self.report_cursor();
                    moved
                }
                NamedKey::PageUp => {
                    let n = self.visible_lines().saturating_sub(1).max(1);
                    let mut moved = false;
                    for _ in 0..n {
                        if self.move_vertical(-1, shift) {
                            moved = true;
                        } else {
                            break;
                        }
                    }
                    self.report_cursor();
                    moved
                }
                NamedKey::PageDown => {
                    let n = self.visible_lines().saturating_sub(1).max(1);
                    let mut moved = false;
                    for _ in 0..n {
                        if self.move_vertical(1, shift) {
                            moved = true;
                        } else {
                            break;
                        }
                    }
                    self.report_cursor();
                    moved
                }
                NamedKey::Home => {
                    let pos = self.editor.rope.line_start(self.editor.cursor.pos);
                    if shift {
                        self.editor.move_cursor_with_selection(pos);
                    } else {
                        self.editor.move_cursor_to(pos);
                    }
                    true
                }
                NamedKey::End => {
                    let pos = self.editor.rope.line_end(self.editor.cursor.pos);
                    if shift {
                        self.editor.move_cursor_with_selection(pos);
                    } else {
                        self.editor.move_cursor_to(pos);
                    }
                    true
                }
                NamedKey::Enter => {
                    let indent = self
                        .editor
                        .current_line_text()
                        .chars()
                        .take_while(|c| *c == ' ')
                        .collect::<String>();
                    self.editor.insert_text_multi(&format!("\n{indent}"));
                    self.is_modified = true;
                    self.update_title();
                    true
                }
                NamedKey::Tab => {
                    self.editor.indent();
                    self.is_modified = true;
                    self.update_title();
                    true
                }
                NamedKey::Space
                    if self.modifiers.control_key() && self.modifiers.shift_key() =>
                {
                    self.show_signature_help();
                    true
                }
                NamedKey::Space if self.modifiers.control_key() => {
                    self.trigger_completion();
                    true
                }
                NamedKey::Space => {
                    self.editor.insert_text_multi(" ");
                    self.is_modified = true;
                    self.update_title();
                    true
                }
                NamedKey::F5 => {
                    self.run_current_file();
                    true
                }
                NamedKey::F8 => {
                    self.toggle_diagnostics();
                    true
                }
                NamedKey::F9 => {
                    self.toggle_breakpoint();
                    true
                }
                NamedKey::F2 => self.start_rename(),
                NamedKey::F6 => {
                    self.toggle_terminal();
                    true
                }
                NamedKey::F12 => {
                    self.goto_definition();
                    true
                }
                NamedKey::Escape => {
                    if !self.editor.extra_cursors().is_empty() {
                        self.editor.clear_extra_cursors();
                        self.show_status("已清除多光标");
                        self.window.request_redraw();
                        return true;
                    }
                    if self.editor.is_find_mode {
                        self.editor.is_find_mode = false;
                        self.show_status("退出查找模式");
                        return true;
                    }
                    false
                }
                _ => false,
            },
            Key::Character(ch) => {
                // AltGr（Ctrl+Alt）是字符输入，不是快捷键
                if ctrl && alt {
                    if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                        self.editor.insert_text_multi(ch);
                        self.is_modified = true;
                        self.update_title();
                        return true;
                    }
                }
                if ctrl {
                    return false;
                }
                let text = ch.as_str();
                if !text.is_empty() && !text.chars().any(|c| c.is_control()) {
                    // 多光标下每个光标都要插入；`insert_text_multi` 在没有额外
                    // 光标时退化为普通单点插入，并记成一步撤销。
                    self.editor.insert_text_multi(text);
                    self.is_modified = true;
                    self.update_title();
                    // 输入 `.` 时自动请求成员补全（前缀过滤在结果回来时做）。
                    if text == "." && self.lsp.client.is_some() && self.editor.file_path.is_some() {
                        self.trigger_completion();
                    } else {
                        // 普通标识符输入：2+ 字符后 250ms 防抖触发一次。
                        self.schedule_completion();
                    }
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    // ── 运行 / 输出面板 ─────────────────────────────────────────

    pub fn toggle_panel(&mut self) {
        self.panel.visible = !self.panel.visible;
        if !self.panel.visible {
            self.terminal.focused = false;
        }
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    pub fn run_current_file(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件（Ctrl+S）再运行");
            return;
        };
        let program = self.python_interpreter();
        let args = vec![path.display().to_string()];
        {
            let mut output = self.panel.output.lock().unwrap();
            output.clear();
            output.push(OutputLine {
                kind: LineKind::Info,
                text: format!("$ {program} {}", path.display()),
            });
            output.push(OutputLine {
                kind: LineKind::Info,
                text: "运行中…".to_string(),
            });
        }
        self.panel.done.store(false, Ordering::SeqCst);
        self.panel.running = true;
        self.panel.visible = true;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.terminal.focused = false;
        self.panel.title = format!("运行 {}    F5 重跑 / Ctrl+` 关闭", self.editor.file_name);
        runner::spawn_capture(
            program,
            args,
            self.panel.output.clone(),
            self.panel.done.clone(),
            "python".to_string(),
        );
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    pub fn panel_running(&self) -> bool {
        self.panel.running
    }

    // ── LSP ─────────────────────────────────────────────────────

    fn poll_backup(&mut self) {
        if self.last_backup.elapsed() < std::time::Duration::from_secs(2) {
            return;
        }
        self.last_backup = std::time::Instant::now();
        if self.is_modified {
            let _ = crate::backup::write(
                self.editor.file_path.as_deref(),
                &self.editor.file_name,
                self.editor.rope.as_str(),
            );
        }
    }

    fn poll_lsp(&mut self) {
        self.poll_find();
        self.poll_backup();
        self.poll_debug_events();
        if let Some(deadline) = self.completion_deadline {
            if std::time::Instant::now() >= deadline {
                self.completion_deadline = None;
                if self.completion.is_none()
                    && self.completion_rx.is_none()
                    && self.lsp.client.is_some()
                {
                    self.trigger_completion();
                }
            }
        }
        if let Some(receiver) = self.acceptance_rx.take() {
            let mut finished = None;
            loop {
                match receiver.try_recv() {
                    Ok(AcceptanceEvent::Line(kind, text)) => {
                        if let Ok(mut output) = self.panel.output.lock() {
                            output.push(OutputLine { kind, text });
                        }
                    }
                    Ok(AcceptanceEvent::Finished {
                        scheme_id,
                        outcomes,
                    }) => {
                        finished = Some((scheme_id, outcomes));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                }
            }
            if let Some((scheme_id, outcomes)) = finished {
                self.finish_acceptance(scheme_id, outcomes);
            } else if self.acceptance_running {
                self.acceptance_rx = Some(receiver);
            }
        }
        self.poll_external_changes();
        if let Some(client) = self.lsp.client.clone() {
            if !client.is_alive() {
                self.lsp.client = None;
                self.lsp.awaiting_diagnostics = false;
                if let Some(root) = self.lsp.root.clone() {
                    self.lsp.receiver = Some(crate::lsp::start_default_with_python(
                        root.clone(),
                        crate::envdetect::active(&root),
                    ));
                    self.lsp.status = "LSP 重启中".to_string();
                    self.show_status("LSP 服务端已退出，正在自动重启");
                } else {
                    self.lsp.status = "LSP 已退出".to_string();
                    self.show_status("LSP 服务端已退出");
                }
                return;
            }
        }
        if let Some(receiver) = self.lsp.receiver.take() {
            match receiver.try_recv() {
                Ok(Ok(client)) => {
                    self.lsp.status = format!("LSP {}", client.server);
                    self.lsp.client = Some(client);
                    self.lsp.last_opened = None;
                }
                Ok(Err(err)) => {
                    self.lsp.status = "LSP 不可用".to_string();
                    eprintln!("LSP 启动失败: {err}");
                }
                Err(TryRecvError::Empty) => {
                    self.lsp.receiver = Some(receiver);
                }
                Err(TryRecvError::Disconnected) => {
                    self.lsp.status = "LSP 不可用".to_string();
                }
            }
        }

        if let Some(client) = self.lsp.client.clone() {
            let Some(path) = self.editor.file_path.clone() else {
                return;
            };
            let text = self.editor.rope.to_string();
            if self.lsp.last_opened.as_deref() != Some(path.as_path()) {
                client.did_open(&path, &text);
                self.lsp.last_opened = Some(path);
                self.lsp.last_synced = text;
                self.lsp.awaiting_diagnostics = true;
            } else if text != self.lsp.last_synced {
                client.did_change(&path, &text);
                self.lsp.last_synced = text;
                self.lsp.awaiting_diagnostics = true;
            }

            let version = client.diagnostics_version();
            if version != self.lsp.last_diag_version {
                self.lsp.last_diag_version = version;
                self.lsp.awaiting_diagnostics = false;
            }
        }
    }

    pub fn lsp_awaiting(&self) -> bool {
        self.lsp.awaiting_diagnostics
    }

    pub fn toggle_diagnostics(&mut self) {
        if self.panel.visible && self.lsp.show_diagnostics {
            self.panel.visible = false;
            self.lsp.show_diagnostics = false;
        } else {
            self.panel.visible = true;
            self.lsp.show_diagnostics = true;
            self.panel.title = "诊断".to_string();
        }
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    pub fn toggle_problems(&mut self) {
        if self.panel.visible && self.problems_panel {
            self.panel.visible = false;
            self.problems_panel = false;
        } else {
            self.panel.visible = true;
            self.problems_panel = true;
            self.lsp.show_diagnostics = false;
        }
        self.window.request_redraw();
    }

    pub fn goto_definition(&mut self) {
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 不可用：安装 pyright 或设置 MYNOVA_LSP");
            return;
        };
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件再跳转");
            return;
        };
        let locations = client.definition(&path, self.editor.cursor.line, self.editor.cursor.col);
        let Some((file, line, col)) = locations.first().cloned() else {
            self.show_status("没有找到定义");
            return;
        };
        if let Err(err) = self.open_path(file) {
            self.show_status(&format!("打开定义失败: {err}"));
            return;
        }
        let start = self.editor.rope.line_start_of(line);
        let end = self.editor.rope.line_end_of(line);
        self.editor.move_cursor_to((start + col).min(end));
        self.ensure_cursor_visible();
        self.show_status("跳转到定义");
        self.window.request_redraw();
    }

    fn lsp_short_status(&self) -> String {
        if let Some(client) = &self.lsp.client {
            format!("LSP {} · {} 诊断", client.server, client.total_diagnostics())
        } else if self.lsp.receiver.is_some() {
            "LSP 启动中".to_string()
        } else {
            "LSP 不可用".to_string()
        }
    }

    /// 光标前的标识符前缀（字母/数字/下划线），用于补全过滤。
    fn completion_prefix(&self) -> String {
        identifier_prefix(&self.editor)
    }

    /// 输入标识符后 250ms 防抖触发补全（前缀至少 2 个字符）。
    fn schedule_completion(&mut self) {
        if self.lsp.client.is_none()
            || self.editor.file_path.is_none()
            || self.completion.is_some()
            || self.completion_rx.is_some()
        {
            self.completion_deadline = None;
            return;
        }
        if self.completion_prefix().chars().count() < 2 {
            self.completion_deadline = None;
            return;
        }
        self.completion_deadline = Some(
            std::time::Instant::now() + std::time::Duration::from_millis(250),
        );
        self.window.request_redraw();
    }

    /// 自动补全是否在防抖等待（事件循环用 WaitUntil 唤醒）。
    pub fn completion_auto_pending(&self) -> bool {
        self.completion_deadline.is_some()
    }

    pub fn trigger_completion(&mut self) {
        let Some(client) = self.lsp.client.clone() else {
            self.show_status("LSP 不可用：安装 pyright 或设置 MYNOVA_LSP");
            return;
        };
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("先保存文件再补全");
            return;
        };
        let line = self.editor.cursor.line;
        let col = self.editor.cursor.col;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let items = client.completion(&path, line, col);
            let _ = sender.send(items);
        });
        self.completion_rx = Some(receiver);
        self.show_status("请求补全…");
        self.window.request_redraw();
    }

    /// Tab 跳到下一个 snippet 占位符；最后一个之后收起跳转状态。
    fn advance_snippet(&mut self) {
        if self.snippet_nav.is_empty() {
            return;
        }
        self.snippet_index += 1;
        if self.snippet_index < self.snippet_nav.len() {
            let (start, end) = self.snippet_nav[self.snippet_index];
            self.editor.move_cursor_to(end);
            self.editor.selection.start = start;
            self.editor.selection.end = end;
        } else {
            let (_, end) = *self.snippet_nav.last().unwrap();
            self.editor.selection.start = end;
            self.editor.selection.end = end;
            self.editor.move_cursor_to(end);
            self.snippet_nav.clear();
            self.snippet_index = 0;
        }
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    fn accept_completion(&mut self) {
        self.completion_deadline = None;
        let Some(state) = self.completion.take() else {
            return;
        };
        let Some(item) = state.items.get(state.selected).cloned() else {
            return;
        };
        // 替换光标前的标识符片段
        let mut start = self.editor.cursor.pos;
        while start > 0 {
            let ch = self.editor.rope.char_at(start - 1);
            if ch.is_alphanumeric() || ch == '_' {
                start -= 1;
            } else {
                break;
            }
        }
        self.editor.selection.start = start;
        self.editor.selection.end = self.editor.cursor.pos;
        // 服务器没给 snippet、但 insert_text 是 `name()` 时，用 detail 签名补参数占位符。
        let raw_insert = if !item.insert_text.contains("${")
            && item.insert_text.ends_with("()")
            && !item.detail.is_empty()
        {
            match signature_placeholders(&item.detail) {
                Some(params) => format!(
                    "{}({})",
                    &item.insert_text[..item.insert_text.len() - 2],
                    params
                ),
                None => item.insert_text.clone(),
            }
        } else {
            item.insert_text.clone()
        };
        let (inserted, placeholders) = expand_completion_text(&raw_insert);
        self.editor.insert_text(&inserted);
        let end = self.editor.cursor.pos;
        let begin = end.saturating_sub(inserted.chars().count());
        self.snippet_nav = placeholders
            .iter()
            .map(|(start, end)| (begin + start, begin + end))
            .collect();
        self.snippet_index = 0;
        if let Some((range_start, range_end)) = self.snippet_nav.first().copied() {
            self.editor.move_cursor_to(range_start);
            self.editor.selection.start = range_start;
            self.editor.selection.end = range_end;
        } else {
            self.editor.move_cursor_to(end);
        }
        self.is_modified = true;
        self.update_title();
    }

    pub fn completion_pending(&self) -> bool {
        self.completion_rx.is_some()
    }

    pub fn lsp_starting(&self) -> bool {
        self.lsp.receiver.is_some()
    }

    // ── 终端（PTY） ────────────────────────────────────────────


    fn run_terminal_command(&mut self) {
        if let Some(pty) = &self.terminal.pty {
            let command = self.terminal.input.clone();
            let payload = if command.is_empty() {
                "\r".to_string()
            } else {
                format!("{command}\r")
            };
            pty.send(&payload);
            self.terminal.input.clear();
            self.window.request_redraw();
            return;
        }
        let command = self.terminal.input.trim().to_string();
        if command.is_empty() {
            return;
        }
        if let Ok(mut history) = self.terminal.history.lock() {
            history.push(OutputLine {
                kind: LineKind::Info,
                text: format!("> {command}"),
            });
        }
        self.terminal.input.clear();
        let (program, args) = runner::shell_command(&command);
        self.terminal.done.store(false, Ordering::SeqCst);
        self.terminal.running = true;
        runner::spawn_capture(
            program,
            args,
            self.terminal.history.clone(),
            self.terminal.done.clone(),
            "sh".to_string(),
        );
    }


    fn refresh_folds(&mut self) {
        if self.editor.rope.len() == self.fold_text_len {
            return;
        }
        self.fold_text_len = self.editor.rope.len();
        self.fold_ranges = mynova_core::folding::python_fold_ranges(&self.editor.rope.to_string());
        let valid: std::collections::HashSet<usize> =
            self.fold_ranges.iter().map(|r| r.start_line).collect();
        self.folded.retain(|line| valid.contains(line));
    }

    fn visible_line_indices(&self) -> Vec<usize> {
        let total = self.editor.rope.line_count();
        (0..total)
            .filter(|line| {
                !self.fold_ranges.iter().any(|r| {
                    self.folded.contains(&r.start_line) && *line > r.start_line && *line <= r.end_line
                })
            })
            .collect()
    }

    fn toggle_fold_at_cursor(&mut self) {
        let line = self.editor.cursor.line;
        self.refresh_folds();
        let Some(range) = self
            .fold_ranges
            .iter()
            .find(|r| r.start_line <= line && line <= r.end_line)
            .cloned()
        else {
            self.show_status("当前行不在可折叠块内");
            return;
        };
        self.toggle_fold_range(range);
    }

    /// 折叠/展开"起始于该行"的块（行号槽点击用，0-based 行号）。
    fn toggle_fold_start(&mut self, line: usize) {
        self.refresh_folds();
        let Some(range) = self
            .fold_ranges
            .iter()
            .find(|r| r.start_line == line)
            .cloned()
        else {
            self.show_status("该行不是可折叠块起始行");
            return;
        };
        self.toggle_fold_range(range);
    }

    /// 真正的折叠状态切换：命令、菜单、行号槽点击都走这里。
    fn toggle_fold_range(&mut self, range: mynova_core::folding::FoldRange) {
        if !self.folded.remove(&range.start_line) {
            self.folded.insert(range.start_line);
            self.show_status("已折叠");
        } else {
            self.show_status("已展开");
        }
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

    fn visible_lines(&self) -> usize {
        self.renderer.visible_lines_with(self.panel.visible)
    }

    fn line_color(&self, kind: LineKind) -> [u8; 3] {
        match kind {
            LineKind::Info => [120, 180, 120],
            LineKind::Stdout => self.theme.fg,
            LineKind::Stderr => [230, 160, 80],
            LineKind::Error => [235, 90, 90],
        }
    }

    // ── 渲染 ────────────────────────────────────────────────────

    pub fn notebook_watching(&self) -> bool {
        self.notebook_doc.is_some()
    }

    pub fn build_frame(&mut self) -> Result<Frame> {
        self.poll_lsp();
        self.poll_notebook_file();
        self.poll_notebook_ipc();
        self.poll_plugin();
        self.poll_llm();
        self.poll_generate();
        self.poll_inline_preview();
        self.poll_update();
        self.maybe_record_debug_snapshot();
        self.load_theme_json();
        self.update_ts_spans();
        if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
            eprintln!(
                "GUI panel={} term_active={} pty={} diag={}",
                self.panel.visible,
                self.terminal.active,
                self.terminal.pty.is_some(),
                self.lsp.show_diagnostics
            );
        }
        if let Some(receiver) = self.completion_rx.take() {
            match receiver.try_recv() {
                Ok(items) => {
                    // 前缀过滤：只保留与光标前标识符同前缀的条目。
                    let prefix = self.completion_prefix();
                    let filtered: Vec<lsp::CompletionItem> = if prefix.is_empty() {
                        items
                    } else {
                        let prefix = prefix.to_lowercase();
                        items
                            .into_iter()
                            .filter(|item| {
                                item.label.to_lowercase().starts_with(&prefix)
                                    || item.insert_text.to_lowercase().starts_with(&prefix)
                            })
                            .collect()
                    };
                    if filtered.is_empty() {
                        self.show_status("没有匹配当前前缀的补全");
                    } else {
                        let filtered = normalize_completion_items(filtered);
                        self.completion = Some(CompletionState {
                            items: filtered,
                            selected: 0,
                        });
                    }
                }
                Err(TryRecvError::Empty) => self.completion_rx = Some(receiver),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        if self.terminal.running && self.terminal.done.load(Ordering::SeqCst) {
            self.terminal.running = false;
        }
        self.refresh_folds();
        let total = self.editor.rope.line_count();
        let visible = self.visible_lines().max(1);
        let vis = self.visible_line_indices();
        let first = self.editor.scroll_offset.min(vis.len().saturating_sub(1));
        let last = (first + visible).min(vis.len());

        let mut lines = Vec::with_capacity(last.saturating_sub(first));
        for &index in &vis[first..last] {
            let start = self.editor.rope.line_start_of(index);
            let end = self.editor.rope.line_end_of(index);
            let text = self.editor.rope.slice(start, end);
            lines.push(LineItem {
                number: index + 1,
                start_char: start,
                spans: self.highlight_line(index, &text),
                hint: self.inlay_hint(&text),
            });
        }

        let selection = if self.editor.selection.is_empty() {
            None
        } else {
            Some(self.editor.selection.get_range())
        };

        let mut matches: Vec<(usize, usize)> = if self.editor.is_find_mode {
            self.editor
                .find_results
                .iter()
                .map(|result| (result.start, result.end))
                .collect()
        } else {
            Vec::new()
        };
        if !self.editor.is_find_mode
            && self.editor.rope.len() <= 200_000
            && !self.editor.rope.is_empty()
        {
            if let Some((left, right)) =
                self.cached_bracket_pair()
            {
                matches.push((left, left + 1));
                matches.push((right, right + 1));
            }
        }

        let language = if self.is_python() { "Python" } else { "Plain Text" };
        let top_bar = if let Some(input) = &self.scheme_acceptance_input {
            format!("验收命令（逗号分隔）: {input}    Enter 确认 / Esc 取消")
        } else if let Some(input) = &self.scheme_goal_input {
            format!("方案目标: {input}    Enter 确认 / Esc 取消")
        } else if let Some(input) = &self.scheme_title_input {
            format!("重命名方案: {input}    Enter 确认 / Esc 取消")
        } else if let Some(input) = &self.rename_symbol_input {
            format!("重命名符号: {input}    Enter 确认 / Esc 取消")
        } else if let Some((_, input)) = &self.rename_target {
            format!("重命名: {input}    Enter 确认 / Esc 取消")
        } else if let Some(input) = &self.goto_line {
            format!("跳转到行: {input}    Enter 确认 / Esc 取消")
        } else if self.editor.is_find_mode {
            let total = self.editor.find_results.len();
            let current = if total == 0 {
                0
            } else {
                self.editor.current_find_index + 1
            };
            if self.replace_active {
                if self.replace_confirm {
                    format!(
                        "确认全部替换 {} 处？  Enter 确认  /  Esc 取消",
                        self.editor.find_results.len()
                    )
                } else {
                    let marker = if self.replace_focus { "替换>" } else { "查找>" };
                    format!(
                        "{marker} 查找: {}  |  替换: {}   {current}/{total}   Tab 切换  Enter 替换  Shift+Enter 上一个  Ctrl+Enter 全部",
                        self.editor.find_query, self.replace_query
                    )
                }
            } else if self.editor.find_query.is_empty() {
                format!("查找：键入内容    {language}")
            } else {
                format!(
                    "查找: {}    {}/{}    {language}",
                    self.editor.find_query, current, total
                )
            }
        } else {
            let path = self
                .editor
                .file_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| self.editor.file_name.clone());
            format!("{path}    {language}")
        };

        let status = self.build_status();

        let sidebar_view = self.sidebar_view();
        if self.panel.running && self.panel.done.load(Ordering::SeqCst) {
            self.panel.running = false;
            if let Ok(mut output) = self.panel.output.lock() {
                output.retain(|line| line.text != "运行中…");
            }
        }
        let panel_view = self.panel_view();

        let completion_pos = if self.completion.is_some() {
            let line_text = self.editor.current_line_text();
            let row = self
                .editor
                .cursor
                .line
                .saturating_sub(self.editor.scroll_offset);
            Some(self.renderer.caret_point(
                &line_text,
                self.editor.cursor.col,
                row,
                total,
                self.editor_sidebar_width(),
                self.scroll_x,
            ))
        } else {
            None
        };
        let completion_view = match (&self.completion, completion_pos) {
            (Some(state), Some((x, y))) => Some(CompletionView {
                items: state
                    .items
                    .iter()
                    .map(|item| {
                        if item.detail.is_empty() {
                            item.label.clone()
                        } else {
                            let detail: String = item.detail.chars().take(40).collect();
                            format!("{}  {}", item.label, detail)
                        }
                    })
                    .collect(),
                selected: state.selected,
                x,
                y,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            }),
            _ => None,
        };

        let terminal_view = self.terminal_view();
        let terminal_secondary_view = self.terminal_secondary_view();

        let modal_view = self.modal_view();

        let completion_view = if let Some(palette) = &self.palette {
            let mut items: Vec<String> = palette_commands(&palette.query)
                .iter()
                .map(|name| name.to_string())
                .collect();
            if items.is_empty() {
                items.push("（没有匹配的命令）".to_string());
            }
            let selected = palette.selected.min(items.len().saturating_sub(1));
            Some(CompletionView {
                items,
                selected,
                x: 220.0,
                y: 120.0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else {
            completion_view
        };

        let submenu_view = if let Some(open) = self.menu_open {
            if self.menu_sub {
                submenu_for(open, self.menu_item).map(|children| {
                    let labels: Vec<String> =
                        MENUS.iter().map(|(name, _)| name.to_string()).collect();
                    let width = self.renderer.size().width as f32;
                    let rects = menu_label_rects(&labels, width);
                    let parent_x = rects
                        .get(open)
                        .map(|(x, _)| *x)
                        .unwrap_or(4.0)
                        .min((width - 214.0).max(4.0));
                    let right_x = parent_x + 210.0;
                    let x = if right_x + 214.0 <= width {
                        right_x
                    } else {
                        (parent_x - 210.0).max(4.0)
                    };
                    let y = TOP_BAR_HEIGHT + 2.0 + 3.0 + self.menu_item as f32 * 24.0;
                    ContextMenuView {
                        items: children.iter().map(|item| item.to_string()).collect(),
                        shortcuts: children
                            .iter()
                            .map(|item| shortcut_hint(item).to_string())
                            .collect(),
                        disabled: children
                            .iter()
                            .map(|item| self.menu_item_disabled(item))
                            .collect(),
                        selected: self.menu_sub_item.min(children.len().saturating_sub(1)),
                        x,
                        y,
                        bg: self.theme.gutter_bg,
                        fg: self.theme.fg,
                        selected_bg: self.theme.selection,
                    }
                })
            } else {
                None
            }
        } else {
            None
        };

        let context_view = if let Some(index) = self.menu_open {
            let labels: Vec<String> = MENUS.iter().map(|(name, _)| name.to_string()).collect();
            let width = self.renderer.size().width as f32;
            let rects = menu_label_rects(&labels, width);
            let x = rects
                .get(index)
                .map(|(x, _)| *x)
                .unwrap_or(4.0)
                .min((width - 144.0).max(4.0));
            Some(ContextMenuView {
                items: MENUS[index]
                    .1
                    .iter()
                    .map(|item| {
                        if *item == "切换保存时格式化" && self.format_on_save {
                            format!("✓ {item}")
                        } else {
                            item.to_string()
                        }
                    })
                    .collect(),
                shortcuts: MENUS[index]
                    .1
                    .iter()
                    .map(|item| shortcut_hint(item).to_string())
                    .collect(),
                disabled: MENUS[index]
                    .1
                    .iter()
                    .map(|item| self.menu_item_disabled(item))
                    .collect(),
                selected: self.menu_item.min(MENUS[index].1.len().saturating_sub(1)),
                x,
                y: TOP_BAR_HEIGHT + 2.0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else {
            self.context_menu.as_ref().map(|menu| ContextMenuView {
                items: self.context_items.clone(),
                shortcuts: Vec::new(),
                disabled: Vec::new(),
                selected: menu.selected,
                x: menu.x,
                y: menu.y,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        };

        let frame = Frame {
            bg: self.theme.bg,
            fg: self.theme.fg,
            gutter_bg: self.theme.gutter_bg,
            selection_bg: self.theme.selection,
            line_highlight: self.theme.line_highlight,
            cursor_color: self.theme.cursor,
            status_bg: self.theme.status_bg,
            status_fg: self.theme.status_fg,
            top_bar,
            top_bar_bg: self.theme.gutter_bg,
            top_bar_fg: self.theme.status_fg,
            match_bg: if self.is_dark() {
                [200, 170, 60]
            } else {
                [230, 180, 60]
            },
            tabs: if self.editor.is_find_mode {
                Vec::new()
            } else {
                self.tab_titles()
            },
            hover: self.hover.as_ref().map(|(lines, x, y)| mynova_gpu::HoverView {
                x: *x,
                y: *y,
                lines: lines.clone(),
            }),
            minimap: self.minimap_view(),
            breadcrumbs: self.breadcrumb_items(),
            active_tab: if self.active >= self.tab_scroll
                && self.active < self.tab_scroll + self.tab_capacity()
            {
                Some(self.active - self.tab_scroll)
            } else {
                None
            },
            tab_active_bg: self.theme.line_highlight,
            sidebar: sidebar_view,
            sidebar_width: self.visible_sidebar_width(),
            sidebar_right: self.sidebar_right,
            panel: if terminal_view.is_some() || self.agent_diff_side {
                None
            } else {
                panel_view
            },
            side_diff: if self.agent_diff.is_some() && self.agent_diff_side {
                self.side_diff_view()
            } else {
                None
            },
            panel_image: self.notebook_image.clone(),
            completion: completion_view,
            scroll_x: self.scroll_x,
            context_menu: context_view,
            submenu: submenu_view,
            h_scrollbar: self.h_scrollbar_geometry().map(
                |(track_x, track_w, thumb_x, thumb_w)| HScrollbar {
                    track_x,
                    track_w,
                    thumb_x,
                    thumb_w,
                },
            ),
            terminal: terminal_view.clone(),
            terminal_secondary: terminal_secondary_view,
            modal: modal_view,
            status,
            total_lines: total,
            lines,
            selection,
            matches,
            cursor: Some(self.editor.cursor.pos),
            extra_selections: self.editor.extra_selections(),
            activity_bar: Some(ActivityBarView {
                items: vec![
                    "☰".to_string(),
                    "⌕".to_string(),
                    "▶".to_string(),
                    "◇".to_string(),
                    "⚙".to_string(),
                ],
                active: Some(self.activity_active),
            }),
            clip_right: {
                let width = self.renderer.size().width as f32;
                let sidebar_right_w = if self.sidebar_right {
                    self.visible_sidebar_width()
                } else {
                    0.0
                };
                let right_edge = width - self.right_dock_width() - sidebar_right_w;
                let has_right_dock = self.right_panel_visible || sidebar_right_w > 0.0;
                let base = if has_right_dock {
                    right_edge - 4.0
                } else {
                    right_edge
                };
                if self.editor.rope.line_count() >= 30 {
                    Some(base - 64.0)
                } else if has_right_dock {
                    Some(base)
                } else {
                    None
                }
            },
            fold_starts: self
                .fold_ranges
                .iter()
                .map(|range| range.start_line + 1)
                .collect(),
            folded_starts: self
                .fold_ranges
                .iter()
                .filter(|range| self.folded.contains(&range.start_line))
                .map(|range| range.start_line + 1)
                .collect(),
            breakpoints: self
                .editor
                .file_path
                .as_ref()
                .map(|path| self.debug.breakpoints.lines_for(path))
                .unwrap_or_default(),
            right_rail: Some(RightRailView {
                items: vec![
                    "◧".to_string(),
                    "◎".to_string(),
                    "✦".to_string(),
                    "⚙".to_string(),
                ],
                active: Some(0),
            }),
            right_panel: if self.right_panel_visible && self.menu_open.is_none() {
                let title = match self.content_mode {
                    ContentMode::Info => "Content".to_string(),
                    ContentMode::Outline => "Content · 大纲".to_string(),
                    ContentMode::Search => "Content · 搜索".to_string(),
                };
                Some(RightPanelView {
                    title,
                    lines: self.content_lines(),
                })
            } else {
                None
            },
            menu_bar: Some(MenuBarView {
                items: MENUS.iter().map(|(name, _)| name.to_string()).collect(),
                active: self.menu_open,
            }),
            extra_cursors: self
                .editor
                .extra_cursors()
                .iter()
                .map(|cursor| cursor.pos)
                .collect(),
            preedit: if self.preedit.is_empty() {
                None
            } else {
                Some(self.preedit.clone())
            },
            debug_line: self.debug.frames.first().map(|frame| frame.line),
        };

        if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
            eprintln!(
                "FRAME terminal={} panel={} rows={} size={:?}",
                frame.terminal.is_some(),
                frame.panel.is_some(),
                frame.terminal.as_ref().map(|t| t.rows.len()).unwrap_or(0),
                self.renderer.size()
            );
        }
        if std::env::var_os("MYNOVA_DEBUG_START").is_some() {
            static FIRST: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !FIRST.swap(true, std::sync::atomic::Ordering::Relaxed) {
                if let Ok(boot) = std::env::var("MYNOVA_BOOT_MS") {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    if let Ok(start) = boot.parse::<u128>() {
                        eprintln!("BOOT first render +{}ms", now.saturating_sub(start));
                    }
                }
            }
        }
        if std::env::var_os("MYNOVA_DEBUG_STATE").is_some() {
            // E2E 用的机器可读状态：每一帧一行 JSON，写 stderr。
            // 断言"画面"而不是"日志口径"：gutter/lines 都是本帧真正送去绘制的内容。
            let gutter: Vec<usize> = frame.lines.iter().take(40).map(|line| line.number).collect();
            let mut cursor_lines = vec![self.editor.cursor.line];
            cursor_lines.extend(
                self.editor
                    .extra_cursors()
                    .iter()
                    .map(|cursor| cursor.line),
            );
            let lines: Vec<String> = frame
                .lines
                .iter()
                .take(6)
                .map(|line| {
                    let text: String = line.spans.iter().map(|span| span.text.as_str()).collect();
                    text.chars().take(80).collect()
                })
                .collect();
            let (fold_left, fold_right) = self
                .renderer
                .fold_marker_bounds(self.editor_sidebar_width());
            let state = serde_json::json!({
                "gutter": gutter,
                "cursors": cursor_lines,
                "lines": lines,
                "folded": self.folded.len(),
                "fold_starts": frame.fold_starts,
                "folded_starts": frame.folded_starts,
                "total_lines": frame.total_lines,
                "git": self.git_summary.clone().unwrap_or_default(),
                "modified": self.is_modified,
                "commit_modal": self.git_commit_modal,
                "settings": {
                    "open": self.settings_modal,
                    "selected": self.settings_selected,
                    "format_on_save": self.format_on_save,
                    "sidebar_right": self.sidebar_right,
                },
                "extra_selections": self.editor.extra_selections().len(),
                "layout": {
                    "top": EDITOR_TOP,
                    "pad_top": 8.0,
                    "line_h": self.renderer.body_line_height(),
                    "fold": [fold_left, fold_right],
                    "text_left": self.renderer.text_origin_x(
                        self.editor_sidebar_width(),
                        frame.total_lines,
                    ) - self.scroll_x,
                    "char_w": self.renderer.char_advance('a'),
                },
                "view": {
                    "client": [
                        self.renderer.size().width,
                        self.renderer.size().height,
                    ],
                    "clip_right": frame.clip_right.map(|value| value as f64),
                },
                "frame_vertices": self.renderer.last_vertex_count(),
                "python_envs": self
                    .python_envs
                    .iter()
                    .map(|env| env.label.clone())
                    .collect::<Vec<_>>(),
                "python_env": self
                    .python_envs
                    .get(self.python_env_index)
                    .map(|env| env.label.clone()),
                "sidebar": {
                    "root": self.sidebar.root.as_ref().map(|path| path.to_string_lossy().to_string()),                    "rows": self
                        .sidebar
                        .entries
                        .iter()
                        .take(80)
                        .map(|entry| entry.name.clone())
                        .collect::<Vec<_>>(),
                    "selected": self.sidebar.selected,
                    "right": self.sidebar_right,
                    "width": self.visible_sidebar_width(),
                    "x": self.sidebar_x(),
                },
                "tabs": self
                    .tabs
                    .iter()
                    .enumerate()
                    .map(|(index, tab)| {
                        if index == self.active {
                            self.editor.file_name.clone()
                        } else {
                            tab.name.clone()
                        }
                    })
                    .collect::<Vec<_>>(),
                "right_panel": {
                    "visible": self.right_panel_visible && self.menu_open.is_none(),
                    "mode": self.content_mode.as_str(),
                    "lines": self.content_lines(),
                },
                "find": {
                    "total": self.editor.find_results.len(),
                    "current": self.editor.current_find_index,
                    "pending": self.find_pending.is_some(),
                },
                "search": {
                    "hits": self.sidebar.search_hits.len(),
                    "scanned": self.search_index.last_stats().0,
                    "cached": self.search_index.last_stats().1,
                    "case_sensitive": self.search_case_sensitive,
                    "whole_word": self.search_whole_word,
                    "regex": self.search_regex,
                    "max_hits": self.search_max_hits,
                },
                "debug": {
                    "active": self.debug.active,
                    "snapshots": self.debug.snapshots.len(),
                    "timeline": self.debug.timeline,
                    "status": self.debug.status,
                    "stopped_at": self.debug.frames.first().map(|frame| frame.location()),
                    "highlight_line": self.debug.frames.first().map(|frame| frame.line),
                    "frames": self.debug.frames.len(),
                    "frame_names": self
                        .debug
                        .frames
                        .iter()
                        .take(6)
                        .map(|frame| frame.name.clone())
                        .collect::<Vec<_>>(),
                    "variables": &self.debug.variables,
                    "threads": self
                        .debug
                        .threads
                        .iter()
                        .map(|(id, name)| format!("{name} ({id})"))
                        .collect::<Vec<_>>(),
                    "thread_id": self.debug.thread_id,
                    "eval_result": self.eval_result,
                    "exception_filters": self.exception_filters,
                    "thread_selected": self.debug.thread_selected,
                    "conditions": self
                        .editor
                        .file_path
                        .as_ref()
                        .map(|path| {
                            let mut map = serde_json::Map::new();
                            for line in self.debug.breakpoints.lines_for(path) {
                                if let Some(condition) =
                                    self.debug.breakpoints.condition_for(path, line)
                                {
                                    map.insert(line.to_string(), serde_json::json!(condition));
                                }
                            }
                            serde_json::Value::Object(map)
                        })
                        .unwrap_or(serde_json::Value::Null),
                    "breakpoints": self
                        .editor
                        .file_path
                        .as_ref()
                        .map(|path| self.debug.breakpoints.lines_for(path))
                        .unwrap_or_default(),
                },
                "breadcrumbs": frame.breadcrumbs.clone(),
                "custom_theme": self.custom_theme_loaded,
                "theme_bg": self.theme.bg,
                "inlay_hints": frame.lines.iter().filter(|line| line.hint.is_some()).count(),
                "terminal_split": self.terminal_secondary.is_some(),
                "terminal_secondary_rows": frame.terminal_secondary.as_ref().map(|view| {
                    view.rows
                        .iter()
                        .map(|row| row.iter().map(|(text, _, _)| text.clone()).collect::<String>())
                        .collect::<Vec<String>>()
                }).unwrap_or_default(),
                "terminal": {
                    "active": self.terminal_active + 1,
                    "total": self.terminal_sessions.len() + 1,
                    "rows": terminal_view.as_ref().map(|view| {
                        view.rows
                            .iter()
                            .map(|row| row.iter().map(|(text, _, _)| text.clone()).collect::<String>())
                            .collect::<Vec<String>>()
                    }).unwrap_or_default(),
                },
                "panel": {
                    "visible": frame.panel.is_some(),
                    "title": frame.panel.as_ref().map(|panel| panel.title.clone()),
                    "lines": frame
                        .panel
                        .as_ref()
                        .map(|panel| {
                            panel
                                .lines
                                .iter()
                                .take(12)
                                .map(|line| line.text.clone())
                                .collect::<Vec<String>>()
                        })
                        .unwrap_or_default(),
                },
                "wasm": {
                    "value": self.wasm_value,
                    "logs": &self.wasm_logs,
                    "visible": self.wasm_lines.is_some(),
                },
                "notebook": {
                    "cells": self.notebook_cells,
                    "outputs": &self.notebook_outputs,
                    "visible": self.notebook_lines.is_some(),
                    "doc": self
                        .notebook_doc
                        .as_ref()
                        .map(|doc| doc.to_string_lossy().to_string()),
                    "sidecar": self.notebook_doc.as_ref().map(|doc| {
                        mynova_notebook::sidecar_path(doc)
                            .to_string_lossy()
                            .to_string()
                    }),
                    "selected": self.notebook_selected,
                    "count": self
                        .notebook_cell_list
                        .as_ref()
                        .map(|cells| cells.len())
                        .unwrap_or(0),
                    "ipc_port": self.notebook_ipc_port,
                    "image": self
                        .notebook_image
                        .as_ref()
                        .map(|image| [image.width, image.height]),
                },
                "remote": {
                    "target": self.remote_target,
                    "connected": self.remote_connected,
                    "stdout": self.remote_stdout,
                    "visible": self.remote_lines.is_some(),
                },
                "ime": {
                    "preedit": self.preedit,
                },
                "about": self.about_modal,
                "palette": self.palette.is_some(),
                "encoding": crate::fileio::encoding_label(self.editor.encoding),
                "shortcuts": self.shortcuts_modal,
                "status": frame.status,
            });
            eprintln!("STATE {state}");
        }
        Ok(frame)
    }

    pub fn render(&mut self) -> Result<()> {
        let frame = self.build_frame()?;
        let result = self.renderer.render(&frame);
        if result.is_ok() && !self.ready_emitted {
            self.ready_emitted = true;
            println!("MYNOVA_READY 1");
        }
        result
    }

    pub fn snapshot_to(&mut self, path: &std::path::Path) -> Result<()> {
        self.renderer
            .wait_for_cjk(std::time::Duration::from_secs(2));
        let frame = self.build_frame()?;
        let size = self.renderer.size();
        let pixels = self.renderer.render_offscreen(&frame, size.width, size.height)?;
        mynova_gpu::save_png(path, &pixels, size.width, size.height)?;
        Ok(())
    }

    fn is_dark(&self) -> bool {
        self.theme.bg[0] < 100
    }

    /// 无扩展名的新文件默认按 Python 处理。
    fn is_python(&self) -> bool {
        self.editor
            .file_path
            .as_ref()
            .and_then(|path| path.extension())
            .map(|ext| ext.eq_ignore_ascii_case("py"))
            .unwrap_or(true)
    }

    fn syntax_color(&self, kind: TokenKind) -> [u8; 3] {
        let index = match kind {
            TokenKind::Builtin => Some(0),
            TokenKind::Keyword => Some(1),
            TokenKind::String => Some(2),
            TokenKind::Comment => Some(3),
            TokenKind::Number => Some(4),
            TokenKind::Function => Some(5),
            TokenKind::Decorator => Some(6),
            TokenKind::Plain => None,
        };
        if let Some(index) = index {
            if let Some(color) = self.custom_syntax[index] {
                return color;
            }
        }
        let dark = self.is_dark();
        match kind {
            TokenKind::Plain => self.theme.fg,
            TokenKind::Keyword => {
                if dark { [197, 134, 192] } else { [175, 0, 219] }
            }
            TokenKind::String => {
                if dark { [206, 145, 120] } else { [163, 21, 21] }
            }
            TokenKind::Comment => {
                if dark { [106, 153, 85] } else { [0, 128, 0] }
            }
            TokenKind::Number => {
                if dark { [181, 206, 168] } else { [9, 134, 88] }
            }
            TokenKind::Builtin => {
                if dark { [78, 201, 176] } else { [38, 127, 153] }
            }
            TokenKind::Function => {
                if dark { [220, 220, 170] } else { [121, 94, 38] }
            }
            TokenKind::Decorator => {
                if dark { [79, 193, 255] } else { [4, 81, 165] }
            }
        }
    }

    fn inlay_hint(&self, text: &str) -> Option<String> {
        if !self.inlay_hints || !self.is_python() {
            return None;
        }
        let line = text.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("def ") || line.starts_with("class ") {
            return None;
        }
        let (lhs, rhs) = line.split_once('=')?;
        if rhs.starts_with('=') || lhs.contains("==") {
            return None;
        }
        let name = lhs.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.')
        {
            return None;
        }
        let value = rhs.split('#').next().unwrap_or("").trim();
        if value.is_empty() {
            return None;
        }
        let ty = if value.starts_with('"') || value.starts_with('\'') || value.starts_with("f\"") {
            "str"
        } else if value == "True" || value == "False" {
            "bool"
        } else if value == "None" {
            "None"
        } else if value.parse::<i64>().is_ok() || value.parse::<f64>().is_ok() {
            "number"
        } else if value.starts_with('[') {
            "list"
        } else if value.starts_with('{') {
            "dict"
        } else if value.starts_with('(') {
            "tuple"
        } else {
            return None;
        };
        Some(format!(": {ty}"))
    }

    fn update_ts_spans(&mut self) {
        let lang = if self.is_python() {
            "python"
        } else {
            match self
                .editor
                .file_path
                .as_ref()
                .and_then(|path| path.extension())
                .and_then(|ext| ext.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "json" => "json",
                "toml" => "toml",
                "md" | "markdown" => "markdown",
                _ => "",
            }
        };
        if lang.is_empty() {
            self.ts_spans.clear();
            self.ts_text.clear();
            return;
        }
        let text = self.editor.rope.to_string();
        if text == self.ts_text && !self.ts_spans.is_empty() {
            return;
        }
        match crate::treesitter_hl::highlight(&text, lang) {
            Some(spans) => {
                self.ts_spans = spans;
                self.ts_text = text;
            }
            None => {
                self.ts_spans.clear();
                self.ts_text = text;
            }
        }
    }

    fn highlight_line(&self, line_index: usize, text: &str) -> Vec<Span> {
        if text.is_empty() {
            return Vec::new();
        }
        if let Some(spans) = self.ts_spans.get(line_index) {
            if !spans.is_empty() {
                let chars: Vec<char> = text.chars().collect();
                let mut out = Vec::new();
                let mut cursor = 0usize;
                for (start, end, kind) in spans {
                    let start = (*start).min(chars.len());
                    let end = (*end).min(chars.len());
                    if start > cursor {
                        out.push(Span::new(
                            chars[cursor..start].iter().collect::<String>(),
                            self.theme.fg,
                        ));
                    }
                    if end > start {
                        out.push(Span::new(
                            chars[start..end].iter().collect::<String>(),
                            self.syntax_color(*kind),
                        ));
                        cursor = end;
                    }
                }
                if cursor < chars.len() {
                    out.push(Span::new(
                        chars[cursor..].iter().collect::<String>(),
                        self.theme.fg,
                    ));
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
        if !self.is_python() {
            return vec![Span::new(text, self.theme.fg)];
        }
        syntax::highlight_python(text)
            .into_iter()
            .map(|token| Span::new(token.text, self.syntax_color(token.kind)))
            .collect()
    }

    /// 保证光标所在行/列在可视区域内（滚动跟随）。
    pub fn ensure_cursor_visible(&mut self) {
        let visible = self.visible_lines().max(1);
        let line = self.editor.cursor.line;
        let vis = self.visible_line_indices();
        let position = vis
            .iter()
            .position(|&l| l == line)
            .unwrap_or_else(|| vis.len().saturating_sub(1));
        if position < self.editor.scroll_offset {
            self.editor.scroll_offset = position;
        } else if position >= self.editor.scroll_offset + visible {
            self.editor.scroll_offset = position + 1 - visible;
        }

        // 横向：光标列超出文本区时滚动
        let total = self.editor.rope.line_count();
        let start = self.editor.rope.line_start(self.editor.cursor.pos);
        let end = self.editor.rope.line_end(self.editor.cursor.pos);
        let line_text = self.editor.rope.slice(start, end);
        let prefix: String = line_text.chars().take(self.editor.cursor.col).collect();
        let prefix_w = self.renderer.measure_text(&prefix);
        let origin = self
            .renderer
            .text_origin_x(self.editor_sidebar_width(), total);
        let panel_w = if self.right_panel_visible {
            RIGHT_PANEL_WIDTH
        } else {
            0.0
        } + if self.sidebar_right {
            self.visible_sidebar_width()
        } else {
            0.0
        };
        let area_w = (self.renderer.size().width as f32 - origin - panel_w - 24.0).max(80.0);
        if prefix_w - self.scroll_x > area_w {
            self.scroll_x = prefix_w - area_w;
        } else if prefix_w < self.scroll_x {
            self.scroll_x = prefix_w;
        }
        self.scroll_x = self.scroll_x.max(0.0);
    }

    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }
}

/// 鼠标 x 相对文本起点的偏移 → 字符列（落在字符左半边算该字符之前）。
fn column_at_x(advances: &[f32], x: f32) -> usize {
    if x <= 0.0 {
        return 0;
    }
    let mut accumulated = 0.0;
    for (index, width) in advances.iter().enumerate() {
        if x < accumulated + width / 2.0 {
            return index;
        }
        accumulated += width;
    }
    advances.len()
}

/// 双击选词：返回 (start, end) 字符下标；点在非单词字符上返回空区间。
fn word_bounds(text: &str, col: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let col = col.min(chars.len() - 1);
    let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
    if !is_word(chars[col]) {
        return (col, col);
    }
    let mut start = col;
    let mut end = col;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    (start, end)
}

/// 拖动水平滚动条：由鼠标位置算出目标 scroll_x。
fn scroll_for_drag(
    track_x: f32,
    track_w: f32,
    thumb_w: f32,
    grab: f32,
    x: f32,
    max_scroll: f32,
) -> f32 {
    let ratio = ((x - track_x - grab) / (track_w - thumb_w).max(1.0)).clamp(0.0, 1.0);
    ratio * max_scroll.max(0.0)
}

/// 从终端视口的若干行里取出选区文本（按字符列，行尾自动截断）。
#[allow(dead_code)]
fn selection_text(
    lines: &[String],
    start: (usize, usize),
    end: (usize, usize),
) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let (r0, c0) = start;
    let (r1, c1) = end;
    let last = r1.min(lines.len().saturating_sub(1));
    let mut out = String::new();
    for row in r0..=last {
        let chars: Vec<char> = lines[row].chars().collect();
        let begin = if row == r0 { c0.min(chars.len()) } else { 0 };
        let finish = if row == r1 {
            (c1 + 1).min(chars.len())
        } else {
            chars.len()
        };
        if finish > begin {
            out.extend(&chars[begin..finish]);
        }
        if row < last {
            out.push('\n');
        }
    }
    out.trim_end_matches('\n').to_string()
}

/// 光标处/前一个字符的括号配对（字符下标，0-based）。
fn matching_brackets(text: &str, pos: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let is_bracket = |ch: char| matches!(ch, '(' | ')' | '[' | ']' | '{' | '}');
    let index = if pos < chars.len() && is_bracket(chars[pos]) {
        pos
    } else if pos > 0 && is_bracket(chars[pos - 1]) {
        pos - 1
    } else {
        return None;
    };
    let found = chars[index];
    let pair_of = |ch: char| match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        ')' => '(',
        ']' => '[',
        '}' => '{',
        _ => ch,
    };
    let open_side = matches!(found, '(' | '[' | '{');
    let mut stack = vec![found];
    if open_side {
        for i in index + 1..chars.len() {
            let ch = chars[i];
            if matches!(ch, '(' | '[' | '{') {
                stack.push(ch);
            } else if matches!(ch, ')' | ']' | '}') {
                let Some(top) = stack.pop() else { return None };
                if pair_of(top) != ch {
                    return None;
                }
                if stack.is_empty() {
                    return Some((index, i));
                }
            }
        }
    } else {
        for i in (0..index).rev() {
            let ch = chars[i];
            if matches!(ch, ')' | ']' | '}') {
                stack.push(ch);
            } else if matches!(ch, '(' | '[' | '{') {
                let Some(top) = stack.pop() else { return None };
                if pair_of(top) != ch {
                    return None;
                }
                if stack.is_empty() {
                    return Some((i, index));
                }
            }
        }
    }
    None
}

/// 文件磁盘 mtime 是否与打开时记录的不一致。
fn external_change(path: &std::path::Path, expected: std::time::SystemTime) -> bool {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .map(|modified| modified != expected)
        .unwrap_or(false)
}

fn parse_goto_line(input: &str, line_count: usize) -> Option<usize> {
    let number: usize = input.trim().parse().ok()?;
    if number == 0 || line_count == 0 {
        return None;
    }
    Some((number - 1).min(line_count - 1))
}

const MENUS: &[(&str, &[&str])] = &[
    ("文件", &["新建文件", "打开文件", "保存", "另存为", "关闭标签"]),
    (
        "编辑",
        &[
            "撤销",
            "重做",
            "复制",
            "剪切",
            "粘贴",
            "全选",
            "跳转到行",
            "重命名符号",
            "格式化文档",
        ],
    ),
    ("查找", &["查找", "替换", "与磁盘比较", "逐块对比", "冲突块"]),
    (
        "视图",
        &["切换主题", "终端", "诊断", "大纲", "清空崩溃备份", "设置", "切换右侧面板", "折叠/展开当前块"],
    ),
    (
        "方案",
        &["方案列表", "新建方案", "编辑方案 ▸", "验收 ▸"],
    ),
    ("帮助", &["关于 MyNova"]),
];

const PALETTE_COMMANDS: &[&str] = &[
    "新建文件",
    "打开文件",
    "保存",
    "另存为",
    "查找",
    "替换",
    "项目搜索：区分大小写",
    "项目搜索：全词匹配",
    "项目搜索：正则",
    "项目搜索：命中上限",
    "跳转到行",
    "切换主题",
    "终端",
    "终端：左右分屏",
    "终端：切换分屏焦点",
    "诊断",
    "问题",
    "AI 提案",
    "Agent 看板",
    "反馈 Bug",
    "检查更新",
    "打开下载页",
    "插件：运行",
    "插件：扫描",
    "调试：时间轴",
    "关闭标签",
    "关于 MyNova",
    "与磁盘比较",
    "方案列表",
    "导出方案",
    "导出目录",
    "新建方案",
    "运行记录",
    "删除运行记录",
    "导出运行记录",
    "三路合并",
    "冲突块",
    "大纲",
    "清除多光标",
    "格式化文档",
    "编码：UTF-8",
    "编码：GBK",
    "编码：UTF-16",
    "重命名符号",
    "逐块对比",
    "重命名方案",
    "提取函数",
    "自动导入",
    "项目重命名调用",
    "项目重命名符号",
    "AI：解释选中",
    "AI：生成应用",
    "AI：离线生成应用",
    "AI：预览生成页面",
    "AI：模板列表",
    "AI：校验当前 HTML",
    "AI：保存为多文件项目",
    "AI：继续修改生成",
    "AI：内置预览",
    "编辑方案目标",
    "编辑验收命令",
    "运行方案验收",
    "清空崩溃备份",
    "重新加载文件",
    "设置",
    "切换右侧面板",
    "内容面板：大纲",
    "内容面板：搜索",
    "侧栏：刷新",
    "侧栏：新建文件",
    "侧栏：新建文件夹",
    "Git 提交",
    "折叠/展开当前块",
    "调试开始",
    "调试继续",
    "调试单步",
    "调试停止",
    "键盘快捷键",
    "调试：条件断点",
    "调试：清除条件断点",
    "调试：求值",
    "调试：重启",
    "调试：异常过滤器",
    "调试：附加",
    "WASM 沙箱",
    "Notebook 演示",
    "Notebook：打开",
    "Notebook：另存为 .py",
    "Notebook：导出 .ipynb",
    "Notebook：保存回源文件",
    "Notebook：新增代码 cell",
    "Notebook：删除选中 cell",
    "Notebook：上移 cell",
    "Notebook：下移 cell",
    "Notebook：编辑选中 cell",
    "Notebook：查看已有输出",
    "Notebook：打开图片输出",
    "Notebook：图片缩略图",
    "Notebook：图片内嵌",
    "Notebook：启动本地内核服务",
    "Notebook：关闭本地内核服务",
    "Notebook：编辑原始 JSON",
    "SSH 演示",
    "SSH：读取远程文件",
    "IME 预编辑演示",
    "取消方案验收",
    "切换方案状态",
    "保存并格式化",
    "切换保存时格式化",
    "添加光标向下",
    "添加光标向上",
];

fn apply_rename_edits(text: &str, edits: &[crate::lsp::RenameEdit]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return text.to_string();
    }
    let mut offsets = Vec::with_capacity(lines.len() + 1);
    offsets.push(0usize);
    for line in &lines {
        let previous = *offsets.last().unwrap();
        offsets.push(previous + line.chars().count() + 1);
    }
    let mut spans: Vec<(usize, usize, String)> = edits
        .iter()
        .map(|edit| {
            let start_line = edit.start_line.min(lines.len() - 1);
            let end_line = edit.end_line.min(lines.len() - 1);
            let start = offsets[start_line]
                + crate::lsp::utf16_to_chars(lines[start_line], edit.start_character);
            let end = offsets[end_line]
                + crate::lsp::utf16_to_chars(lines[end_line], edit.end_character);
            (start, end, edit.new_text.clone())
        })
        .collect();
    spans.sort_by(|a, b| b.0.cmp(&a.0));
    let mut chars: Vec<char> = text.chars().collect();
    for (start, end, new_text) in spans {
        if start <= end && end <= chars.len() {
            chars.splice(start..end, new_text.chars());
        }
    }
    chars.into_iter().collect()
}

fn format_text(text: &str) -> Option<(String, String)> {
    for (program, args) in formatter_candidates() {
        let mut command = std::process::Command::new(&program);
        command
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let Ok(mut child) = command.spawn() else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
        let Ok(output) = child.wait_with_output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let formatted = String::from_utf8_lossy(&output.stdout).to_string();
        if !formatted.trim().is_empty() {
            return Some((program, formatted));
        }
    }
    None
}

fn submenu_for(menu: usize, item: usize) -> Option<&'static [&'static str]> {
    if menu == 4 {
        match item {
            2 => Some(&["编辑方案目标", "编辑验收命令"]),
            3 => Some(&["运行方案验收", "取消方案验收"]),
            _ => None,
        }
    } else {
        None
    }
}

fn shortcut_hint(item: &str) -> &'static str {
    match item {
        "新建文件" => "Ctrl+N",
        "打开文件" => "Ctrl+O",
        "保存" => "Ctrl+S",
        "另存为" => "Ctrl+Shift+S",
        "关闭标签" => "Ctrl+W",
        "撤销" => "Ctrl+Z",
        "重做" => "Ctrl+Shift+Z",
        "复制" => "Ctrl+C",
        "剪切" => "Ctrl+X",
        "粘贴" => "Ctrl+V",
        "全选" => "Ctrl+A",
        "跳转到行" => "Ctrl+G",
        "重命名符号" => "F2",
        "格式化文档" => "Ctrl+Shift+F",
        "查找" => "Ctrl+F",
        "替换" => "Ctrl+H",
        "切换主题" => "Ctrl+T",
        "终端" => "F6",
        "诊断" => "F8",
        _ => "",
    }
}

fn formatter_candidates() -> Vec<(String, Vec<String>)> {
    vec![
        ("black".to_string(), vec!["-q".to_string(), "-".to_string()]),
        (
            "python".to_string(),
            vec!["-m".to_string(), "black".to_string(), "-q".to_string(), "-".to_string()],
        ),
        ("ruff".to_string(), vec!["format".to_string(), "-".to_string()]),
    ]
}

const PALETTE_ALIASES: &[(&str, &str)] = &[
        ("compare with disk", "与磁盘比较"),
        ("search case", "项目搜索：区分大小写"),
        ("search whole word", "项目搜索：全词匹配"),
        ("search regex", "项目搜索：正则"),
        ("search limit", "项目搜索：命中上限"),
        ("schemes", "方案列表"),
        ("export scheme", "导出方案"),
        ("exports", "导出目录"),
        ("new scheme", "新建方案"),
        ("runs", "运行记录"),
        ("delete run", "删除运行记录"),
        ("export run", "导出运行记录"),
        ("about", "关于 MyNova"),
        ("shortcuts", "键盘快捷键"),
        ("merge", "三路合并"),
        ("conflicts", "冲突块"),
        ("outline", "大纲"),
        ("clear cursors", "清除多光标"),
        ("format", "格式化文档"),
        ("rename symbol", "重命名符号"),
        ("extract function", "提取函数"),
        ("auto import", "自动导入"),
        ("rename callsites", "项目重命名调用"),
        ("rename symbols ast", "项目重命名符号"),
    ("ai explain", "AI：解释选中"),
    ("ai generate", "AI：生成应用"),
    ("ai offline", "AI：离线生成应用"),
    ("preview app", "AI：预览生成页面"),
    ("template list", "AI：模板列表"),
    ("check html", "AI：校验当前 HTML"),
    ("multi file", "AI：保存为多文件项目"),
    ("ai iterate", "AI：继续修改生成"),
    ("preview inline", "AI：内置预览"),
        ("hunks", "逐块对比"),
        ("rename scheme", "重命名方案"),
        ("edit scheme goal", "编辑方案目标"),
        ("edit scheme acceptance", "编辑验收命令"),
        ("run acceptance", "运行方案验收"),
        ("clear backups", "清空崩溃备份"),
        ("reload file", "重新加载文件"),
        ("settings", "设置"),
        ("toggle right panel", "切换右侧面板"),
    ("debug timeline", "调试：时间轴"),
    ("agent board", "Agent 看板"),
    ("rename symbol", "重命名符号"),
    ("extract function", "提取函数"),
    ("auto import", "自动导入"),
    ("rename callsites", "项目重命名调用"),
    ("rename symbols ast", "项目重命名符号"),
    ("ai explain", "AI：解释选中"),
    ("ai generate", "AI：生成应用"),
    ("ai offline", "AI：离线生成应用"),
    ("preview app", "AI：预览生成页面"),
    ("template list", "AI：模板列表"),
    ("check html", "AI：校验当前 HTML"),
    ("multi file", "AI：保存为多文件项目"),
    ("ai iterate", "AI：继续修改生成"),
    ("preview inline", "AI：内置预览"),
    ("feedback", "反馈 Bug"),
    ("check update", "检查更新"),
    ("open downloads", "打开下载页"),
    ("plugin run", "插件：运行"),
    ("plugin scan", "插件：扫描"),
    ("agent proposals", "AI 提案"),
    ("terminal split", "终端：左右分屏"),
    ("terminal focus", "终端：切换分屏焦点"),
        ("content outline", "内容面板：大纲"),
        ("content search", "内容面板：搜索"),
        ("tree refresh", "侧栏：刷新"),
        ("tree new file", "侧栏：新建文件"),
        ("tree new dir", "侧栏：新建文件夹"),
        ("git commit", "Git 提交"),
        ("fold toggle", "折叠/展开当前块"),
        ("debug start", "调试开始"),
        ("debug continue", "调试继续"),
        ("debug step", "调试单步"),
        ("debug stop", "调试停止"),
        ("breakpoint condition", "调试：条件断点"),
        ("breakpoint clear condition", "调试：清除条件断点"),
        ("debug evaluate", "调试：求值"),
        ("debug restart", "调试：重启"),
        ("debug exceptions", "调试：异常过滤器"),
        ("debug attach", "调试：附加"),
        ("wasm sandbox", "WASM 沙箱"),
        ("notebook demo", "Notebook 演示"),
        ("notebook open", "Notebook：打开"),
        ("notebook save py", "Notebook：另存为 .py"),
        ("notebook export ipynb", "Notebook：导出 .ipynb"),
        ("notebook save back", "Notebook：保存回源文件"),
        ("notebook add cell", "Notebook：新增代码 cell"),
        ("notebook delete cell", "Notebook：删除选中 cell"),
        // e2e 里 `delete` 会被当成 DELETE 键，给测试留一个纯文本别名。
        ("notebook remove cell", "Notebook：删除选中 cell"),
        ("notebook move up", "Notebook：上移 cell"),
        ("notebook move down", "Notebook：下移 cell"),
        ("notebook edit cell", "Notebook：编辑选中 cell"),
        ("notebook show outputs", "Notebook：查看已有输出"),
        ("notebook images", "Notebook：打开图片输出"),
        ("notebook thumbs", "Notebook：图片缩略图"),
        ("notebook inline image", "Notebook：图片内嵌"),
        ("notebook serve", "Notebook：启动本地内核服务"),
        ("notebook stop serve", "Notebook：关闭本地内核服务"),
        ("notebook edit", "Notebook：编辑原始 JSON"),
        ("ssh demo", "SSH 演示"),
        ("ssh read", "SSH：读取远程文件"),
        ("ime demo", "IME 预编辑演示"),
        ("cancel acceptance", "取消方案验收"),
        ("cycle scheme", "切换方案状态"),
        ("format and save", "保存并格式化"),
        ("encoding utf8", "编码：UTF-8"),
        ("encoding gbk", "编码：GBK"),
        ("encoding utf16", "编码：UTF-16"),
        ("format on save", "切换保存时格式化"),
        ("add cursor", "添加光标向下"),
];

fn palette_commands(query: &str) -> Vec<&'static str> {
    let query = query.to_lowercase();
    let mut names: Vec<&'static str> = PALETTE_COMMANDS
        .iter()
        .copied()
        .filter(|name| query.is_empty() || name.to_lowercase().contains(&query))
        .collect();
    for (alias, command) in PALETTE_ALIASES {
        if !query.is_empty() && alias.contains(&query) {
            if let Some(found) = PALETTE_COMMANDS.iter().copied().find(|name| name == command) {
                if !names.contains(&found) {
                    names.push(found);
                }
            }
        }
    }
    names
}

/// 去重并按 label 排序（同 label 用 detail 稳定排序），弹层列表更可预测。
fn completion_kind_weight(kind: u8) -> u8 {
    match kind {
        2 | 3 => 0, // 方法/函数
        4 | 7 | 9 => 1, // 构造/类/关键字
        5 | 6 => 2, // 字段/变量
        _ => 3,
    }
}

fn normalize_completion_items(mut items: Vec<lsp::CompletionItem>) -> Vec<lsp::CompletionItem> {
    items.sort_by(|a, b| {
        completion_kind_weight(a.kind)
            .cmp(&completion_kind_weight(b.kind))
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
            .then_with(|| a.detail.cmp(&b.detail))
    });
    items.dedup_by(|a, b| a.label == b.label && a.insert_text == b.insert_text);
    items
}

/// 展开 LSP snippet：去掉 `${1:label}`/`${1|a,b|}`/`$1`/`$0` 标记，
/// 返回 (纯文本, 占位符区间列表)；区间是插入文本内的字符范围，Tab 依次跳转。
fn expand_completion_text(raw: &str) -> (String, Vec<(usize, usize)>) {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut placeholders: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                if let Some(close) = (i + 2..chars.len()).find(|&j| chars[j] == '}') {
                    let inner: String = chars[i + 2..close].iter().collect();
                    let (number, label) = if let Some((number, tail)) = inner.split_once(':') {
                        (number, tail.split('|').next().unwrap_or("").to_string())
                    } else if let Some((number, choices)) = inner.split_once('|') {
                        let label = choices.trim_end_matches('|').split(',').next().unwrap_or("");
                        (number, label.to_string())
                    } else {
                        (inner.as_str(), String::new())
                    };
                    if number.chars().all(|ch| ch.is_ascii_digit()) {
                        if number == "0" {
                            let at = out.chars().count();
                            placeholders.push((at, at));
                        } else {
                            let start = out.chars().count();
                            out.push_str(&label);
                            let end = out.chars().count();
                            placeholders.push((start, end));
                        }
                        i = close + 1;
                        continue;
                    }
                }
            } else if i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let number: String = chars[i + 1..j].iter().collect();
                if number == "0" {
                    let at = out.chars().count();
                    placeholders.push((at, at));
                } else {
                    let start = out.chars().count();
                    out.push_str("");
                    let end = out.chars().count();
                    placeholders.push((start, end));
                }
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    (out, placeholders)
}
/// 从 `detail` 的签名里提取参数名，生成 `${1:p1}, ${2:p2}` 占位符文本。
/// 例：`def compute(value: int, count: int = 1)` → `${1:value}, ${2:count}`。
fn signature_placeholders(detail: &str) -> Option<String> {
    let start = detail.find('(')?;
    let end = detail.rfind(')')?;
    if end <= start + 1 {
        return None;
    }
    let inner = &detail[start + 1..end];
    let mut slots = Vec::new();
    for part in inner.split(',') {
        let part = part.trim().trim_start_matches('*');
        if part.is_empty() || part == "self" || part == "cls" {
            continue;
        }
        let (declared, default) = match part.split_once('=') {
            Some((declared, default)) => (declared, default.trim()),
            None => (part, ""),
        };
        let name = declared
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches('?');
        if name.is_empty() || !name.chars().next().is_some_and(|ch| ch.is_alphabetic() || ch == '_')
        {
            continue;
        }
        // 有默认值时把默认值作为占位符文本，Tab 时可直接保留默认。
        let label = if default.is_empty() { name } else { default };
        slots.push(label.to_string());
    }
    if slots.is_empty() {
        return None;
    }
    Some(
        slots
            .iter()
            .enumerate()
            .map(|(index, label)| format!("${{{}:{}}}", index + 1, label))
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// 文档首行的纯文本（去掉 Markdown 标记/链接语法），用于状态栏。
fn plain_documentation(doc: &str) -> String {
    let first = doc.lines().next().unwrap_or("").trim();
    let mut text = String::new();
    let mut i = 0;
    let chars: Vec<char> = first.chars().collect();
    while i < chars.len() {
        match chars[i] {
            '*' | '_' | '`' | '#' | '>' => {}
            '[' => {
                if let Some(close) = (i + 1..chars.len()).find(|&j| chars[j] == ']') {
                    text.extend(chars[i + 1..close].iter());
                    i = close + 1;
                    if i < chars.len() && chars[i] == '(' {
                        if let Some(end) = (i + 1..chars.len()).find(|&j| chars[j] == ')') {
                            i = end + 1;
                        }
                    }
                    continue;
                }
                text.push('[');
            }
            other => text.push(other),
        }
        i += 1;
    }
    text.trim().to_string()
}

/// 光标前的标识符前缀（字母/数字/下划线）；补全过滤用。
fn identifier_prefix(editor: &mynova_core::Editor) -> String {
    let mut start = editor.cursor.pos;
    while start > 0 {
        let ch = editor.rope.char_at(start - 1);
        if ch.is_alphanumeric() || ch == '_' {
            start -= 1;
        } else {
            break;
        }
    }
    editor.rope.slice(start, editor.cursor.pos)
}

/// 调试适配器候选：优先 `MYNOVA_DAP`（"program arg1 arg2"），否则 `python -m debugpy.adapter`。
fn debug_adapter_candidates() -> Vec<(String, Vec<String>)> {
    if let Ok(value) = std::env::var("MYNOVA_DAP") {
        let mut parts = value.split_whitespace();
        if let Some(program) = parts.next() {
            return vec![(program.to_string(), parts.map(str::to_string).collect())];
        }
    }
    vec![(
        "python".to_string(),
        vec!["-m".to_string(), "debugpy.adapter".to_string()],
    )]
}

/// 侧栏拖宽范围。
/// 文件树里的短图标（ASCII 安全，内置像素字体也能显示）。
fn shifted_digit(ch: &str) -> Option<usize> {
    Some(match ch {
        "!" | "1" => 1,
        "@" | "2" => 2,
        "#" | "3" => 3,
        "$" | "4" => 4,
        "%" | "5" => 5,
        "^" | "6" => 6,
        "&" | "7" => 7,
        "*" | "8" => 8,
        "(" | "9" => 9,
        _ => return None,
    })
}
fn file_icon(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "py" => "Py",
        "rs" => "Rs",
        "md" => "M",
        "json" => "{}",
        "toml" => "T",
        "yml" | "yaml" => "Y",
        "html" | "htm" => "<>",
        "js" | "ts" => "JS",
        "txt" => "Tx",
        "png" | "jpg" | "jpeg" | "gif" | "webp" => "Im",
        _ => "·",
    }
}

fn file_type_color(path: &std::path::Path) -> [u8; 3] {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "py" => [92, 160, 233],
        "rs" => [222, 130, 80],
        "md" => [160, 120, 220],
        "json" | "toml" | "yml" | "yaml" => [200, 180, 90],
        "html" | "htm" => [230, 110, 100],
        "js" | "ts" => [220, 200, 80],
        _ => [130, 130, 130],
    }
}

fn clamp_sidebar_width(x: f32) -> f32 {
    x.clamp(170.0, 420.0)
}

/// 拖动分隔线后的新侧栏宽度：左侧取鼠标到活动栏右边的距离；
/// 右侧取窗口右边（减去右侧工具窗）到鼠标的距离。
fn sidebar_width_after_drag(sidebar_right: bool, x: f32, window_w: f32, right_dock_w: f32) -> f32 {
    if sidebar_right {
        clamp_sidebar_width(window_w - right_dock_w - x)
    } else {
        clamp_sidebar_width(x - ACTIVITY_BAR_WIDTH)
    }
}

/// 设置模态的按钮数：0 切换主题 / 1 格式化保存 / 2 侧栏位置 / 3 关闭。
const SETTINGS_BUTTONS: usize = 4;

/// 设置模态的键盘导航：在 `0..SETTINGS_BUTTONS` 内循环，越界输入先夹紧。
fn setting_step(selected: usize, forward: bool) -> usize {
    let selected = selected.min(SETTINGS_BUTTONS - 1);
    if forward {
        (selected + 1) % SETTINGS_BUTTONS
    } else {
        (selected + SETTINGS_BUTTONS - 1) % SETTINGS_BUTTONS
    }
}

/// 鼠标是否落在侧栏分隔线上（±4px）；`edge_x` 是分隔线的绝对 x 坐标。
fn sidebar_divider_hit(edge_x: f32, x: f32) -> bool {
    (x - edge_x).abs() <= 4.0
}

#[cfg(test)]
mod tests {
    use super::{
        backup_diff_file, clamp_sidebar_width, column_at_x, diff_lock_owner, external_change,
        identifier_prefix, matching_brackets, parse_goto_line, scroll_for_drag, selection_text,
        setting_step, sidebar_divider_hit, sidebar_width_after_drag, word_bounds, ACTIVITY_BAR_WIDTH,
    };

    #[test]
    fn completion_snippet_strips_placeholders() {
        let (text, ranges) = super::expand_completion_text("print(${1:value})$0");
        assert_eq!(text, "print(value)");
        assert_eq!(ranges, vec![(6, 11), (12, 12)]);

        let (text, ranges) = super::expand_completion_text("${1:name}(${2:args})");
        assert_eq!(text, "name(args)");
        assert_eq!(ranges, vec![(0, 4), (5, 9)]);

        let (text, ranges) = super::expand_completion_text("${1|a,b|}");
        assert_eq!(text, "a");
        assert_eq!(ranges, vec![(0, 1)]);

        let (text, ranges) = super::expand_completion_text("plain");
        assert_eq!(text, "plain");
        assert!(ranges.is_empty());
    }

    #[test]
    fn signature_placeholders_from_detail() {
        assert_eq!(
            super::signature_placeholders("def compute(value: int, count: int = 1) -> int")
                .as_deref(),
            Some("${1:value}, ${2:1}")
        );
        assert_eq!(
            super::signature_placeholders("def method(self, x, *args)").as_deref(),
            Some("${1:x}, ${2:args}")
        );
        assert_eq!(super::signature_placeholders("class Foo"), None);
        assert_eq!(super::signature_placeholders("def f()"), None);
    }

    #[test]
    fn completion_items_are_sorted_and_deduped() {
        let item = |label: &str, detail: &str, kind: u8| super::lsp::CompletionItem {
            label: label.to_string(),
            insert_text: label.to_string(),
            detail: detail.to_string(),
            documentation: String::new(),
            kind,
        };
        let items = vec![
            item("b", "", 6),
            item("a", "x", 3),
            item("a", "x", 3),
            item("A", "y", 3),
        ];
        let normalized = super::normalize_completion_items(items);
        let labels: Vec<&str> = normalized.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, vec!["a", "A", "b"]);
    }

    #[test]
    fn documentation_markdown_is_stripped() {
        assert_eq!(
            super::plain_documentation("**bold** `code` [link](http://x)"),
            "bold code link"
        );
        assert_eq!(super::plain_documentation("# 标题\n第二行"), "标题");
    }

    #[test]
    fn every_alias_target_exists_in_palette() {
        for (alias, command) in super::PALETTE_ALIASES {
            assert!(
                super::PALETTE_COMMANDS.contains(command),
                "别名 {alias} -> {command} 不在命令面板列表里"
            );
        }
    }

    #[test]
    fn identifier_prefix_stops_at_non_word_chars() {
        let mut editor = mynova_core::Editor::new();
        editor.set_text("foo.bar_baz + 1");
        editor.cursor.pos = 11;
        assert_eq!(identifier_prefix(&editor), "bar_baz");
        editor.cursor.pos = 4;
        assert_eq!(identifier_prefix(&editor), "");
        editor.cursor.pos = 3;
        assert_eq!(identifier_prefix(&editor), "foo");
    }

    #[test]
    fn external_change_detects_mtime_mismatch() {
        let dir = std::env::temp_dir().join(format!("mynova-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, "x").unwrap();
        let mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert!(!external_change(&path, mtime));
        assert!(external_change(
            &path,
            mtime - std::time::Duration::from_secs(5)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bracket_matching_handles_nesting_and_cursor_sides() {
        assert_eq!(matching_brackets("a(b)c", 1), Some((1, 3)));
        assert_eq!(matching_brackets("a(b)c", 2), Some((1, 3)));
        assert_eq!(matching_brackets("a(b)c", 3), Some((1, 3)));
        assert_eq!(matching_brackets("{[x]}", 0), Some((0, 4)));
        assert_eq!(matching_brackets("(a]b)", 0), None);
        assert_eq!(matching_brackets("abc", 1), None);
    }

    #[test]
    fn goto_line_parses_and_clamps() {
        assert_eq!(parse_goto_line("1", 10), Some(0));
        assert_eq!(parse_goto_line("10", 10), Some(9));
        assert_eq!(parse_goto_line("999", 10), Some(9));
        assert_eq!(parse_goto_line("0", 10), None);
        assert_eq!(parse_goto_line("", 10), None);
        assert_eq!(parse_goto_line("abc", 10), None);
    }

    #[test]
    fn selection_text_copies_single_and_multi_line() {
        let lines = vec![
            "hello world".to_string(),
            "second line".to_string(),
            "third".to_string(),
        ];
        assert_eq!(selection_text(&lines, (0, 0), (0, 4)), "hello");
        assert_eq!(
            selection_text(&lines, (0, 6), (1, 5)),
            "world\nsecond"
        );
        assert_eq!(selection_text(&lines, (1, 0), (2, 99)), "second line\nthird");
        assert_eq!(selection_text(&lines, (2, 0), (2, 99)), "third");
        assert_eq!(selection_text(&[], (0, 0), (0, 5)), "");
    }

    #[test]
    fn sidebar_drag_sequence_hits_and_clamps() {
        let mut width = 230.0;
        // 分隔线（活动栏右侧 + 侧栏宽）上按下
        let edge = ACTIVITY_BAR_WIDTH + width;
        assert!(sidebar_divider_hit(edge, edge + 2.0));
        assert!(sidebar_divider_hit(edge, edge - 3.0));
        assert!(!sidebar_divider_hit(edge, edge + 30.0));
        // 拖到 300 -> 宽度 300
        width = clamp_sidebar_width(300.0);
        assert_eq!(width, 300.0);
        // 继续拖到屏幕外 -> 夹到 420
        width = clamp_sidebar_width(900.0);
        assert_eq!(width, 420.0);
        // 反向拖回 -> 夹到 170
        width = clamp_sidebar_width(20.0);
        assert_eq!(width, 170.0);
        assert!(sidebar_divider_hit(ACTIVITY_BAR_WIDTH + width, ACTIVITY_BAR_WIDTH + width + 3.0));
    }

    #[test]
    fn sidebar_drag_width_uses_left_or_right_side() {
        // 左侧：x 到活动栏右边的距离；右侧：窗口右边减右侧工具窗后再减 x。
        assert_eq!(sidebar_width_after_drag(false, 44.0 + 300.0, 1000.0, 294.0), 300.0);
        assert_eq!(sidebar_width_after_drag(true, 1000.0 - 294.0 - 300.0, 1000.0, 294.0), 300.0);
        // 同一套 170..420 夹紧。
        assert_eq!(sidebar_width_after_drag(true, 1000.0 - 294.0 - 900.0, 1000.0, 294.0), 420.0);
        assert_eq!(sidebar_width_after_drag(true, 1000.0 - 294.0 - 20.0, 1000.0, 294.0), 170.0);
        assert_eq!(sidebar_width_after_drag(false, 0.0, 1000.0, 294.0), 170.0);
    }

    #[test]
    fn scroll_for_drag_maps_track_to_range() {
        // 轨道 100..500，thumb 100 宽，抓在 thumb 中间
        assert_eq!(scroll_for_drag(100.0, 400.0, 100.0, 50.0, 100.0, 900.0), 0.0);
        assert_eq!(scroll_for_drag(100.0, 400.0, 100.0, 50.0, 500.0, 900.0), 900.0);
        // 拖到 track 的 5/6 位置
        let near_end = scroll_for_drag(100.0, 400.0, 100.0, 50.0, 400.0, 900.0);
        assert!((near_end - 750.0).abs() < 0.1);
        // 拖到轨道中点
        let mid = scroll_for_drag(100.0, 400.0, 100.0, 50.0, 300.0, 900.0);
        assert!((mid - 450.0).abs() < 0.1);
        // 超出范围夹紧
        assert_eq!(scroll_for_drag(100.0, 400.0, 100.0, 50.0, -500.0, 900.0), 0.0);
    }

    #[test]
    fn sidebar_width_is_clamped() {
        assert_eq!(clamp_sidebar_width(50.0), 170.0);
        assert_eq!(clamp_sidebar_width(230.0), 230.0);
        assert_eq!(clamp_sidebar_width(9999.0), 420.0);
    }

    #[test]
    fn word_bounds_selects_ascii_word() {
        assert_eq!(word_bounds("foo bar", 5), (4, 7));
        assert_eq!(word_bounds("foo bar", 0), (0, 3));
        assert_eq!(word_bounds("foo bar", 3), (3, 3));
    }

    #[test]
    fn word_bounds_handles_underscore_and_chinese() {
        assert_eq!(word_bounds("_x1", 1), (0, 3));
        assert_eq!(word_bounds("中文 测试", 0), (0, 2));
        assert_eq!(word_bounds("", 0), (0, 0));
    }

    #[test]
    fn column_at_x_picks_nearest_boundary() {
        let widths = [10.0, 10.0, 10.0];
        assert_eq!(column_at_x(&widths, -5.0), 0);
        assert_eq!(column_at_x(&widths, 0.0), 0);
        assert_eq!(column_at_x(&widths, 4.9), 0);
        assert_eq!(column_at_x(&widths, 5.1), 1);
        assert_eq!(column_at_x(&widths, 24.9), 2);
        assert_eq!(column_at_x(&widths, 25.1), 3);
        assert_eq!(column_at_x(&widths, 9999.0), 3);
    }

    #[test]
    fn column_at_x_handles_wide_chars() {
        let widths = [10.0, 20.0, 10.0]; // ASCII、CJK、ASCII
        assert_eq!(column_at_x(&widths, 9.0), 1);
        assert_eq!(column_at_x(&widths, 21.0), 2);
        assert_eq!(column_at_x(&widths, 31.0), 2);
        assert_eq!(column_at_x(&widths, 35.0), 3);
    }
    #[test]
    fn applies_rename_edits_with_chinese() {
        use crate::lsp::RenameEdit;
        let text = "foo = 1\n中文 foo\n";
        let edits = vec![
            RenameEdit { path: std::path::PathBuf::from("a.py"), start_line: 0, start_character: 0, end_line: 0, end_character: 3, new_text: "bar".to_string() },
            RenameEdit { path: std::path::PathBuf::from("a.py"), start_line: 1, start_character: 3, end_line: 1, end_character: 6, new_text: "bar".to_string() },
        ];
        assert_eq!(super::apply_rename_edits(text, &edits), "bar = 1\n中文 bar\n");
    }

    #[test]
    fn setting_step_cycles_four_buttons_both_ways() {
        // 前进：0→1→2→3→0；后退：0→3→2→1→0。
        assert_eq!(setting_step(0, true), 1);
        assert_eq!(setting_step(1, true), 2);
        assert_eq!(setting_step(2, true), 3);
        assert_eq!(setting_step(3, true), 0);
        assert_eq!(setting_step(0, false), 3);
        assert_eq!(setting_step(3, false), 2);
        assert_eq!(setting_step(2, false), 1);
        assert_eq!(setting_step(1, false), 0);
        // 越界输入先夹紧到最后一个按钮，不会 panic/绕圈。
        assert_eq!(setting_step(9, true), 0);
        assert_eq!(setting_step(9, false), 2);
    }
    #[test]
    fn diff_lock_owner_reads_active_lock() {
        let root = std::env::temp_dir().join(format!("mynova-lock-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".mynova").join("agent")).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let text = format!(
            r#"{{"locks":[{{"path":"a.py","owner":"agent","expires_at":{}}}]}}"#,
            now + 60
        );
        std::fs::write(root.join(".mynova").join("agent").join("locks.json"), text).unwrap();
        assert_eq!(diff_lock_owner(&root, "a.py").as_deref(), Some("agent"));
        assert_eq!(diff_lock_owner(&root, "b.py"), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn diff_backup_copies_file() {
        let root = std::env::temp_dir().join(format!("mynova-backup-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        let target = root.join("src").join("a.py");
        std::fs::write(&target, "old\n").unwrap();
        backup_diff_file(&root, &target).unwrap();
        let backups: Vec<_> = walkdir(&root.join(".mynova").join("diff"));
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read_to_string(&backups[0]).unwrap(), "old\n");
        let _ = std::fs::remove_dir_all(root);
    }

    fn walkdir(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walkdir(&path));
            } else {
                out.push(path);
            }
        }
        out
    }

}
// 终端面板相关方法拆到独立文件（include! 保持同一模块作用域）。
include!("gui_terminal.rs");
// 调试面板相关方法拆到独立文件（include! 保持同一模块作用域）。
include!("gui_debug.rs");
// 项目搜索/侧栏搜索相关方法拆到独立文件（include! 保持同一模块作用域）。
include!("gui_search.rs");
// Content 面板相关方法拆到独立文件（include! 保持同一模块作用域）。
include!("gui_content.rs");
// 模态框组装拆到独立文件（include! 保持同一模块作用域）。
include!("gui_modals.rs");
// 底部面板组装拆到独立文件（include! 保持同一模块作用域）。
include!("gui_panels.rs");
