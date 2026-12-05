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
    STATUS_BAR_HEIGHT, TAB_START_X, TAB_WIDTH, TOP_BAR_HEIGHT, TREE_ROW_HEIGHT,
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
        Self {
            status: "LSP 启动中…".to_string(),
            client: None,
            receiver: Some(lsp::start_default(root.clone())),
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
    pub is_modified: bool,
    /// 当前编辑器"上次保存/打开时"的文本；用于撤销回保存点时清掉 `*`。
    pub saved_text: Option<String>,
    pub status_message: String,
    pub status_timer: u32,
    pub clipboard: String,
    pub modifiers: ModifiersState,
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub cursor_pos: (f32, f32),
    pub sidebar: Sidebar,
    /// 项目搜索的内容缓存（跨查询复用，mtime 失效）。
    pub search_index: explorer::SearchIndex,
    pub panel: BottomPanel,
    pub lsp: LspState,
    pub debug: DebugUi,
    /// WASM 沙箱面板内容（`None` 表示没跑过）。
    pub wasm_lines: Option<Vec<String>>,
    pub wasm_value: Option<i32>,
    pub wasm_logs: Vec<String>,
    /// Notebook 面板内容（`None` 表示没跑过）。
    pub notebook_lines: Option<Vec<String>>,
    pub notebook_cells: usize,
    pub notebook_outputs: Vec<String>,
    /// SSH 面板内容（`None` 表示没跑过）。
    pub remote_lines: Option<Vec<String>>,
    pub remote_target: String,
    pub remote_connected: bool,
    pub remote_stdout: String,
    pub completion: Option<CompletionState>,
    pub completion_rx: Option<Receiver<Vec<lsp::CompletionItem>>>,
    /// 自动补全的防抖截止时间（输入 2+ 个标识符字符后 250ms 触发）。
    pub completion_deadline: Option<std::time::Instant>,
    /// snippet 占位符区间（绝对字符位置），Tab 依次跳转。
    pub snippet_nav: Vec<(usize, usize)>,
    pub snippet_index: usize,
    pub terminal: TerminalState,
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
            }],
            active: 0,
            cursor_pos: (0.0, 0.0),
            sidebar: Sidebar::new(),
            search_index: explorer::SearchIndex::new(),
            panel: BottomPanel::new(),
            lsp: LspState::new(),
            debug: DebugUi::new(),
            wasm_lines: None,
            wasm_value: None,
            wasm_logs: Vec::new(),
            notebook_lines: None,
            notebook_cells: 0,
            notebook_outputs: Vec::new(),
            remote_lines: None,
            remote_target: String::new(),
            remote_connected: false,
            remote_stdout: String::new(),
            completion: None,
            completion_rx: None,
            completion_deadline: None,
            snippet_nav: Vec::new(),
            snippet_index: 0,
            terminal: TerminalState::new(),
            mouse_anchor: None,
            mouse_dragging: false,
            drag_anchor_col: 0,
            alt_drag: None,
            scroll_x: 0.0,
            context_menu: None,
            context_items: Vec::new(),
            context_kind: 0,
            tab_drag: None,
            condition_input: None,
            eval_input: None,
            eval_result: None,
            exception_filters: false,
            last_click: None,
            click_count: 0,
            sidebar_width: 230.0,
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
            "诊断" => self.toggle_diagnostics(),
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
            "重命名符号" => self.rename_symbol_input = Some(String::new()),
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
            "SSH 演示" => self.run_ssh_demo(),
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
        if self.tabs.len() <= 1 {
            self.editor = Editor::new();
            self.is_modified = false;
            self.tabs = vec![TabState {
                name: String::from("未命名"),
                path: None,
                editor: None,
                modified: false,
                saved: Some(String::new()),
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

    fn tab_titles(&self) -> Vec<String> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let (name, modified) = if index == self.active {
                    (&self.editor.file_name, self.is_modified)
                } else {
                    (&tab.name, tab.modified)
                };
                if modified {
                    format!("*{name}")
                } else {
                    name.clone()
                }
            })
            .collect()
    }

    /// 鼠标按下：侧栏、标签栏、编辑区。
    pub fn on_mouse_down(&mut self, x: f32, y: f32) -> bool {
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

        // 侧栏分隔线拖宽
        if self.sidebar.visible
            && y > TOP_BAR_HEIGHT
            && sidebar_divider_hit(x - ACTIVITY_BAR_WIDTH, self.sidebar_width)
        {
            self.sidebar_drag = true;
            return true;
        }

        // 侧栏优先：文件树/搜索结果行
        if self.sidebar.visible && x >= ACTIVITY_BAR_WIDTH && x < ACTIVITY_BAR_WIDTH + self.sidebar_width {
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
            let index = ((x - TAB_START_X) / TAB_WIDTH).floor();
            if index >= 0.0 {
                let index = index as usize;
                let width = self.renderer.size().width as f32;
                if index < titles.len()
                    && TAB_START_X + (index as f32 + 1.0) * TAB_WIDTH <= width
                {
                    // 标签右侧 20px 是关闭按钮；更左边是切换。
                    let close_left = TAB_START_X + index as f32 * TAB_WIDTH + TAB_WIDTH - 20.0;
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
        // 侧栏文件树右键：新建/重命名/删除/刷新
        if self.sidebar.visible
            && x >= ACTIVITY_BAR_WIDTH
            && x < ACTIVITY_BAR_WIDTH + self.sidebar_width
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
                } else {
                    self.run_context_action(index);
                }
            }
            return true;
        }
        self.context_menu = None;
        false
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
                    let to = target as usize;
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
            self.sidebar_width = clamp_sidebar_width(x - ACTIVITY_BAR_WIDTH);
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
        if y < TOP_BAR_HEIGHT || y >= content_bottom {
            return None;
        }
        if self.right_panel_visible
            && x >= self.renderer.size().width as f32 - RIGHT_PANEL_WIDTH
        {
            return None;
        }
        let total = self.editor.rope.line_count();
        let row = ((y - TOP_BAR_HEIGHT) / self.renderer.body_line_height()).floor() as usize;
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
            .text_origin_x(self.visible_sidebar_width(), total);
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

    /// 点击是否落在行号槽的折叠标记区；命中返回 0-based 行号。
    fn fold_gutter_hit(&self, x: f32, y: f32) -> Option<usize> {
        if y < TOP_BAR_HEIGHT || y >= self.content_bottom() {
            return None;
        }
        let (left, right) = self
            .renderer
            .fold_marker_bounds(self.visible_sidebar_width());
        if x < left - 2.0 || x > right + 2.0 {
            return None;
        }
        let row = ((y - TOP_BAR_HEIGHT) / self.renderer.body_line_height()).floor() as usize;
        let vis = self.visible_line_indices();
        vis.get(self.editor.scroll_offset + row).copied()
    }

    fn content_bottom(&self) -> f32 {
        let panel_h = if self.panel.visible { PANEL_HEIGHT } else { 0.0 };
        self.renderer.size().height as f32 - STATUS_BAR_HEIGHT - panel_h
    }

    fn terminal_panel_hovered(&self, x: f32, y: f32) -> bool {
        if !(self.panel.visible && self.terminal.active && self.terminal.pty.is_some()) {
            return false;
        }
        let top = self.content_bottom();
        let bottom = self.renderer.size().height as f32 - STATUS_BAR_HEIGHT;
        y >= top && y < bottom && x >= 0.0
    }

    /// 终端面板内的 (绝对行, 列)。绝对行 = history 起点开始计数。
    fn terminal_cell_at(&mut self, x: f32, y: f32) -> Option<(usize, usize)> {
        if !self.terminal_panel_hovered(x, y) {
            return None;
        }
        let top = self.content_bottom();
        let row = ((y - top - PANEL_TITLE_HEIGHT) / PANEL_LINE_HEIGHT).floor();
        if row < 0.0 {
            return None;
        }
        let row = row as usize;
        let (rows, _, start_abs, _) = self
            .terminal
            .pty
            .as_ref()?
            .snapshot(self.terminal.scroll_back);
        if row >= rows.len() {
            return None;
        }
        let advance = self.renderer.measure_text(" ").max(1.0);
        let col = ((x - 10.0) / advance).floor().max(0.0) as usize;
        Some((start_abs + row, col))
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

    fn terminal_view_cell(&mut self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (abs_row, col) = self.terminal_cell_at(x, y)?;
        let (_, _, start_abs, _) = self
            .terminal
            .pty
            .as_ref()?
            .snapshot(self.terminal.scroll_back);
        Some((abs_row.saturating_sub(start_abs), col))
    }

    fn copy_terminal_selection(&mut self) {
        let Some(((r0, c0), (r1, c1))) = self.terminal.selection else {
            return;
        };
        let text = self
            .terminal
            .pty
            .as_ref()
            .map(|pty| pty.absolute_text((r0, c0), (r1, c1)))
            .unwrap_or_default();
        if text.is_empty() {
            self.show_status("没有选中文本");
            return;
        }
        self.clipboard = text;
        self.show_status(&format!("已复制 {} 字符", self.clipboard.chars().count()));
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
            .text_origin_x(self.visible_sidebar_width(), total);
        let panel_w = if self.right_panel_visible { RIGHT_PANEL_WIDTH + RIGHT_RAIL_WIDTH } else { RIGHT_RAIL_WIDTH };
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
            .text_origin_x(self.visible_sidebar_width(), total);
        let panel_w = if self.right_panel_visible { RIGHT_PANEL_WIDTH + RIGHT_RAIL_WIDTH } else { RIGHT_RAIL_WIDTH };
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

    /// 按当前面板尺寸把 PTY 调成对应行列。
    fn resize_terminal(&mut self) {
        let Some(pty) = &self.terminal.pty else {
            return;
        };
        let rows = ((PANEL_HEIGHT - PANEL_TITLE_HEIGHT) / PANEL_LINE_HEIGHT)
            .floor()
            .max(2.0) as usize;
        let advance = self.renderer.measure_text(" ").max(1.0);
        let cols = ((self.renderer.size().width as f32 - 20.0) / advance)
            .floor()
            .max(20.0) as usize;
        pty.resize(rows, cols);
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
            _ => self.settings_modal = false,
        }
        self.window.request_redraw();
    }

    // ── 调试（DAP）──────────────────────────────────────────────

    /// F9：切换光标所在行的断点；调试中同步给适配器。
    fn breakpoint_arguments(&self, path: &std::path::Path) -> serde_json::Value {
        let lines = self.debug.breakpoints.lines_for(path);
        serde_json::json!({
            "source": { "path": path.to_string_lossy() },
            "breakpoints": lines
                .iter()
                .map(|line| {
                    let mut item = serde_json::json!({ "line": line });
                    if let Some(condition) = self.debug.breakpoints.condition_for(path, *line) {
                        item["condition"] = serde_json::json!(condition);
                    }
                    item
                })
                .collect::<Vec<_>>(),
        })
    }

    /// 调试中把当前文件断点（含条件）同步给适配器。
    fn sync_breakpoints_to_adapter(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            return;
        };
        let args = self.breakpoint_arguments(&path);
        if let Some(client) = self.debug.client.as_mut() {
            let _ = client.request(
                "setBreakpoints",
                args,
                std::time::Duration::from_millis(800),
            );
        }
    }

    fn start_condition_input(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法设置条件断点");
            return;
        };
        let line = self.editor.cursor.line + 1;
        if !self.debug.breakpoints.is_set(&path, line) {
            self.debug.breakpoints.toggle(&path, line);
        }
        let current = self.debug.breakpoints.condition_for(&path, line).unwrap_or_default();
        self.condition_input = Some((line, current));
        self.show_status("条件断点：输入表达式，Enter 确认 / Esc 取消");
        self.window.request_redraw();
    }

    /// 切换当前调试线程：重新请求该线程的 stackTrace。
    fn switch_debug_thread(&mut self) {
        let Some((id, name)) = self.debug.threads.get(self.debug.thread_selected).cloned() else {
            return;
        };
        let result = match self.debug.client.as_mut() {
            Some(client) => client.request(
                "stackTrace",
                serde_json::json!({ "threadId": id }),
                std::time::Duration::from_secs(2),
            ),
            None => return,
        };
        match result {
            Ok(stack) => {
                self.debug.frames = mynova_debug::parse_stack_frames(&stack);
                self.debug.variables.clear();
                self.debug.thread_id = Some(id);
                self.debug.status = format!("已切换线程：{name} ({id})");
            }
            Err(err) => self.debug.status = format!("切换线程失败：{err}"),
        }
        self.window.request_redraw();
    }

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

    fn show_exports_panel(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            self.show_status("先打开一个文件夹");
            return;
        };
        let dir = root.join(".mynova").join("exports");
        let mut files = Vec::new();
        if let Ok(read_dir) = std::fs::read_dir(&dir) {
            for entry in read_dir.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    files.push(name.to_string());
                }
            }
        }
        files.sort();
        self.export_files = files;
        self.show_exports = true;
        self.panel.visible = true;
        self.show_runs = false;
        self.show_schemes = false;
        self.show_outline = false;
        self.show_conflicts = false;
        self.diff_lines = None;
        self.lsp.show_diagnostics = false;
        self.terminal.active = false;
        self.show_status(&format!("导出目录：{} 个文件（Esc 关闭）", self.export_files.len()));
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

    fn commit_eval_input(&mut self) {
        let Some(expression) = self.eval_input.take() else {
            return;
        };
        if expression.trim().is_empty() {
            self.show_status("求值表达式为空");
            return;
        }
        let Some(frame_id) = self.debug.frames.first().map(|frame| frame.id) else {
            self.show_status("先暂停到某个断点再求值");
            return;
        };
        let result = match self.debug.client.as_mut() {
            Some(client) => client.request(
                "evaluate",
                serde_json::json!({
                    "expression": expression,
                    "frameId": frame_id,
                    "context": "repl",
                }),
                std::time::Duration::from_secs(5),
            ),
            None => return,
        };
        match result {
            Ok(body) => {
                let text = body
                    .get("result")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string();
                self.eval_result = Some(format!("{expression} = {text}"));
                self.show_status(&format!("求值：{expression} = {text}"));
            }
            Err(err) => {
                self.eval_result = Some(format!("{expression} 求值失败：{err}"));
                self.show_status(&format!("求值失败：{err}"));
            }
        }
        self.window.request_redraw();
    }

    fn toggle_exception_filters(&mut self) {
        self.exception_filters = !self.exception_filters;
        let filters = if self.exception_filters {
            vec!["raised"]
        } else {
            Vec::new()
        };
        if let Some(client) = self.debug.client.as_mut() {
            let _ = client.request(
                "setExceptionBreakpoints",
                serde_json::json!({ "filters": filters }),
                std::time::Duration::from_millis(800),
            );
        }
        self.show_status(&format!(
            "异常过滤器（raised）：{}",
            if self.exception_filters { "开" } else { "关" }
        ));
        self.window.request_redraw();
    }

    fn commit_condition_input(&mut self) {        let Some((line, input)) = self.condition_input.take() else {
            return;
        };
        let Some(path) = self.editor.file_path.clone() else {
            return;
        };
        self.debug.breakpoints.set_condition(&path, line, &input);
        self.sync_breakpoints_to_adapter();
        if input.trim().is_empty() {
            self.show_status(&format!("已清除第 {line} 行断点条件"));
        } else {
            self.show_status(&format!("第 {line} 行断点条件：{}", input.trim()));
        }
        self.window.request_redraw();
    }

    fn toggle_breakpoint(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法设置断点");
            return;
        };
        let line = self.editor.cursor.line + 1;
        let added = self.debug.breakpoints.toggle(&path, line);
        self.sync_breakpoints_to_adapter();
        if added {
            self.show_status(&format!("已设置断点：第 {line} 行"));
        } else {
            self.show_status(&format!("已移除断点：第 {line} 行"));
        }
        self.window.request_redraw();
    }

    /// 启动调试会话：initialize → setBreakpoints → launch → configurationDone。
    fn start_debug(&mut self) {
        let Some(path) = self.editor.file_path.clone() else {
            self.show_status("当前文件没有路径，无法调试");
            return;
        };
        self.stop_debug(false);
        let root = path
            .parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let mut last_error = String::from("没有可用的调试适配器（可用 MYNOVA_DAP 指定）");
        for (program, args) in debug_adapter_candidates() {
            let mut client = match mynova_debug::DapClient::spawn(&program, &args, &root) {
                Ok(client) => client,
                Err(err) => {
                    last_error = format!("{program}: {err}");
                    continue;
                }
            };
            let initialize = client.request(
                "initialize",
                serde_json::json!({
                    "clientID": "mynova",
                    "adapterID": "python",
                    "linesStartAt1": true,
                    "columnsStartAt1": true,
                    "pathFormat": "path",
                }),
                std::time::Duration::from_secs(5),
            );
            if let Err(err) = initialize {
                last_error = format!("{program}: {err}");
                continue;
            }
            // debugpy 要求先 launch（它会延迟 response），之后 setBreakpoints 才可用；
            // 所以 launch 用 send_request 发出去不等待，顺序：initialize → launch →
            // setBreakpoints → configurationDone。
            let launch = client.send_request(
                "launch",
                serde_json::json!({
                    "program": path.to_string_lossy(),
                    "cwd": root.to_string_lossy(),
                    "stopOnEntry": false,
                    "console": "internalConsole",
                }),
            );
            let breakpoints = self.breakpoint_arguments(&path);
            let _ = client.request(
                "setBreakpoints",
                breakpoints,
                std::time::Duration::from_secs(3),
            );
            if let Err(err) = launch {
                last_error = format!("{program}: launch 失败: {err}");
                continue;
            }
            let _ = client.request(
                "configurationDone",
                serde_json::json!({}),
                std::time::Duration::from_secs(3),
            );
            self.debug.client = Some(client);
            self.debug.active = true;
            self.debug.frames.clear();
            self.debug.variables.clear();
            self.debug.status = format!("调试中：{}", self.editor.file_name);
            self.panel.visible = true;
            self.lsp.show_diagnostics = false;
            self.terminal.active = false;
            self.show_status("调试已启动（F9 断点；命令面板 debug continue/step/stop）");
            self.window.request_redraw();
            return;
        }
        self.show_status(&last_error);
        self.window.request_redraw();
    }

    /// 附加到已有进程：`MYNOVA_DAP_ATTACH=<pid>` 或 `<host:port>`。
    fn start_debug_attach(&mut self) {
        let Some(target) = std::env::var("MYNOVA_DAP_ATTACH")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            self.show_status("设置 MYNOVA_DAP_ATTACH=<pid 或 host:port> 后再附加");
            return;
        };
        self.stop_debug(false);
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut last_error = String::from("没有可用的调试适配器（可用 MYNOVA_DAP 指定）");
        // `MYNOVA_DAP_TCP=host:port` 时直接用 TCP 连已监听的 DAP 端点（debugServer 模式）；
        // 否则按候选命令 spawn 子进程。见 HACKING 3.50 的 transport spike。
        enum AttachSource {
            Tcp { host: String, port: u16 },
            Spawn { program: String, args: Vec<String> },
        }
        let tcp = std::env::var("MYNOVA_DAP_TCP").ok().and_then(|value| {
            let (host, port) = value.split_once(':')?;
            Some((host.to_string(), port.parse::<u16>().ok()?))
        });
        let sources: Vec<AttachSource> = if let Some((host, port)) = tcp {
            vec![AttachSource::Tcp { host, port }]
        } else {
            debug_adapter_candidates()
                .into_iter()
                .map(|(program, args)| AttachSource::Spawn { program, args })
                .collect()
        };
        for source in sources {
            let label;
            let client_result;
            match source {
                AttachSource::Tcp { host, port } => {
                    label = format!("tcp {host}:{port}");
                    client_result = mynova_debug::DapClient::connect_tcp(&host, port)
                        .map_err(|err| err.to_string());
                }
                AttachSource::Spawn { program, args } => {
                    label = program.clone();
                    client_result = mynova_debug::DapClient::spawn(&program, &args, &root)
                        .map_err(|err| err.to_string());
                }
            }
            let mut client = match client_result {
                Ok(client) => client,
                Err(err) => {
                    last_error = format!("{label}: {err}");
                    continue;
                }
            };
            let initialize = client.request(
                "initialize",
                serde_json::json!({
                    "clientID": "mynova",
                    "adapterID": "python",
                    "linesStartAt1": true,
                    "columnsStartAt1": true,
                    "pathFormat": "path",
                }),
                std::time::Duration::from_secs(5),
            );
            if let Err(err) = initialize {
                last_error = format!("{label}: {err}");
                continue;
            }
            // attach 前把当前文件断点（含条件）缓存，attach 成功后再发给适配器。
            let pending_breakpoints = self.editor.file_path.clone().map(|path| {
                self.breakpoint_arguments(&path)
            });
            let attach_args = if let Ok(process_id) = target.trim().parse::<i64>() {
                serde_json::json!({ "processId": process_id })
            } else {
                let mut parts = target.splitn(2, ':');
                let host = parts.next().unwrap_or("").to_string();
                let port = parts.next().and_then(|value| value.parse::<u16>().ok());
                serde_json::json!({
                    "connect": { "host": host, "port": port },
                })
            };
            if let Err(err) = client.request(
                "attach",
                attach_args,
                std::time::Duration::from_secs(20),
            ) {
                last_error = format!("{label}: attach 失败: {err}");
                continue;
            }
            if let Some(breakpoints) = pending_breakpoints {
                let _ = client.request(
                    "setBreakpoints",
                    breakpoints,
                    std::time::Duration::from_secs(3),
                );
            }
            let _ = client.request(
                "configurationDone",
                serde_json::json!({}),
                std::time::Duration::from_secs(3),
            );
            self.debug.client = Some(client);
            self.debug.active = true;
            self.debug.frames.clear();
            self.debug.variables.clear();
            self.debug.threads.clear();
            self.debug.status = format!("已附加：{target}");
            self.panel.visible = true;
            self.lsp.show_diagnostics = false;
            self.terminal.active = false;
            self.show_status("调试已附加（debug continue/step/stop）");
            self.window.request_redraw();
            return;
        }
        self.show_status(&last_error);
        self.window.request_redraw();
    }

    fn debug_command(&mut self, command: &str, label: &str) {
        let Some(client) = self.debug.client.as_mut() else {
            self.show_status("调试未启动");
            return;
        };
        let result = client.request(
            command,
            serde_json::json!({}),
            std::time::Duration::from_secs(3),
        );
        self.debug.status = match result {
            Ok(_) => format!("已发送：{label}"),
            Err(err) => format!("{label}失败：{err}"),
        };
        self.window.request_redraw();
    }

    fn stop_debug(&mut self, notify: bool) {
        if let Some(mut client) = self.debug.client.take() {
            client.disconnect();
        }
        let was_active = self.debug.active;
        self.debug.active = false;
        self.debug.frames.clear();
        self.debug.variables.clear();
        self.debug.threads.clear();
        self.debug.status = "调试已停止".to_string();
        if notify && was_active {
            self.show_status("调试已停止");
        }
        self.window.request_redraw();
    }

    /// 每帧轮询 DAP 事件：stopped → 拉 stackTrace/scopes/variables；terminated → 收尾。
    pub fn poll_debug_events(&mut self) {
        let Some(mut client) = self.debug.client.take() else {
            return;
        };
        let mut terminated = false;
        let mut changed = false;
        while let Some(event) = client.poll_event() {
            changed = true;
            let name = event
                .get("event")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let body = event.get("body").cloned().unwrap_or(serde_json::Value::Null);
            match name {
                "stopped" => {
                    let reason = body
                        .get("reason")
                        .and_then(|value| value.as_str())
                        .unwrap_or("stop")
                        .to_string();
                    let thread_id = body
                        .get("threadId")
                        .and_then(|value| value.as_i64())
                        .unwrap_or(1);
                    self.debug.thread_id = Some(thread_id);
                    self.debug.thread_selected = self
                        .debug
                        .threads
                        .iter()
                        .position(|(id, _)| *id == thread_id)
                        .unwrap_or(0);
                    match client.request(
                        "stackTrace",
                        serde_json::json!({ "threadId": thread_id }),
                        std::time::Duration::from_secs(2),
                    ) {
                        Ok(stack) => {
                            let frames = mynova_debug::parse_stack_frames(&stack);
                            self.debug.status = match frames.first() {
                                Some(top) => format!("暂停：{}（{reason}）", top.location()),
                                None => format!("暂停（{reason}）"),
                            };
                            if let Some(top) = frames.first() {
                                let frame_id = top.id;
                                let mut variables = Vec::new();
                                let scopes = client.request(
                                    "scopes",
                                    serde_json::json!({ "frameId": frame_id }),
                                    std::time::Duration::from_secs(2),
                                );
                                if let Ok(scopes) = scopes {
                                    if let Some(reference) =
                                        mynova_debug::first_scope_reference(&scopes)
                                    {
                                        if let Ok(vars) = client.request(
                                            "variables",
                                            serde_json::json!({
                                                "variablesReference": reference
                                            }),
                                            std::time::Duration::from_secs(2),
                                        ) {
                                            variables = mynova_debug::format_variables(
                                                &mynova_debug::parse_variables(&vars),
                                            );
                                        }
                                    }
                                }
                                self.debug.variables = variables;
                            }
                            self.debug.frames = frames;
                            // 线程列表（DAP threads）；失败不影响暂停状态。
                            if let Ok(threads) = client.request(
                                "threads",
                                serde_json::json!({}),
                                std::time::Duration::from_secs(1),
                            ) {
                                self.debug.threads = threads
                                    .get("threads")
                                    .and_then(|value| value.as_array())
                                    .map(|items| {
                                        items
                                            .iter()
                                            .filter_map(|item| {
                                                Some((
                                                    item.get("id")?.as_i64()?,
                                                    item.get("name")?.as_str()?.to_string(),
                                                ))
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                self.debug.thread_selected = self
                                    .debug
                                    .threads
                                    .iter()
                                    .position(|(id, _)| Some(*id) == self.debug.thread_id)
                                    .unwrap_or(0);
                            }
                        }
                        Err(err) => self.debug.status = format!("stackTrace 失败：{err}"),
                    }
                }
                "continued" => {
                    self.debug.status = "已继续".to_string();
                    self.debug.frames.clear();
                    self.debug.variables.clear();
                }
                "output" => {
                    // debugpy 会先发 ptvsd/debugpy 的 telemetry，别把它刷进调试面板。
                    let category = body
                        .get("category")
                        .and_then(|value| value.as_str())
                        .unwrap_or("");
                    if category == "telemetry" {
                        continue;
                    }
                    if let Some(text) = body.get("output").and_then(|value| value.as_str()) {
                        self.debug.output.push(text.trim_end().to_string());
                        if self.debug.output.len() > 200 {
                            self.debug.output.remove(0);
                        }
                    }
                }
                "terminated" | "exited" => terminated = true,
                _ => {}
            }
        }
        if terminated {
            self.stop_debug(false);
            self.debug.status = "调试结束".to_string();
        } else {
            self.debug.client = Some(client);
        }
        // 没有事件就不重绘：否则每帧 request_redraw 会形成忙循环（实测一秒刷 200+ 条 STATE）。
        if changed {
            self.window.request_redraw();
        }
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
    fn run_notebook_demo(&mut self) {
        let mut lines: Vec<String> = Vec::new();
        let mut outputs: Vec<String> = Vec::new();
        let mut cells = 0usize;
        let result = (|| -> anyhow::Result<()> {
            let notebook = mynova_notebook::Notebook::parse(mynova_notebook::DEMO_NOTEBOOK)?;
            cells = notebook.cells.len();
            let python = std::env::var("MYNOVA_PYTHON").unwrap_or_else(|_| "python".to_string());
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
                self.notebook_lines = Some(lines);
                self.show_status("Notebook：代码单元执行完成");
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

    /// 右侧 Content 面板的行：文件信息 / 大纲 / 项目搜索结果。
    fn content_lines(&self) -> Vec<String> {
        match self.content_mode {
            ContentMode::Info => vec![
                format!("文件：{}", self.editor.file_name),
                format!("行数：{}", self.editor.rope.line_count()),
                format!(
                    "编码：{}",
                    crate::fileio::encoding_label(self.editor.encoding)
                ),
                self.lsp_short_status(),
                "◇ 大纲 · ⌕ 项目搜索".to_string(),
            ],
            ContentMode::Outline => {
                if self.outline_items.is_empty() {
                    vec![
                        "（当前文件没有可显示的大纲）".to_string(),
                        "打开 Python 文件后自动生成".to_string(),
                    ]
                } else {
                    self.outline_items
                        .iter()
                        .take(40)
                        .map(|item| {
                            let kind = match item.kind {
                                mynova_core::OutlineKind::Function => "def",
                                mynova_core::OutlineKind::Class => "class",
                            };
                            format!("{kind} {}  :{}", item.name, item.line + 1)
                        })
                        .collect()
                }
            }
            ContentMode::Search => {
                if self.sidebar.search_hits.is_empty() {
                    vec![
                        "（没有项目搜索结果）".to_string(),
                        "Ctrl+Shift+F 打开项目搜索".to_string(),
                    ]
                } else {
                    let mut lines = Vec::new();
                    for hit in self.sidebar.search_hits.iter().take(40) {
                        let file = hit
                            .path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_default();
                        lines.push(format!("{file}:{}  {}", hit.line, hit.text.trim()));
                        if let Some(before) = &hit.before {
                            lines.push(format!("  ↑ {before}"));
                        }
                        if let Some(after) = &hit.after {
                            lines.push(format!("  ↓ {after}"));
                        }
                    }
                    lines
                }
            }
        }
    }

    /// 右侧 Content 面板的行点击：大纲跳转，搜索结果打开命中文件。
    fn activate_content_row(&mut self, index: usize) {
        match self.content_mode {
            ContentMode::Outline => {
                if index < self.outline_items.len() {
                    self.outline_selected = index;
                    self.jump_outline();
                }
            }
            ContentMode::Search => {
                if index < self.sidebar.search_hits.len() {
                    self.open_search_hit(index);
                }
            }
            ContentMode::Info => {}
        }
        self.window.request_redraw();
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

    pub fn start_project_search(&mut self) {
        if self.sidebar.root.is_none() {
            self.show_status("先打开文件夹（Ctrl+Shift+O）");
            return;
        }
        self.sidebar.search_mode = true;
        self.sidebar.visible = true;
        self.sidebar.search_query.clear();
        self.sidebar.search_hits.clear();
        self.sidebar.search_selected = 0;
        self.show_status("项目搜索：输入后 Enter 打开命中");
        self.window.request_redraw();
    }

    fn update_project_search(&mut self) {
        let Some(root) = self.sidebar.root.clone() else {
            return;
        };
        let options = explorer::SearchOptions {
            case_sensitive: self.search_case_sensitive,
            whole_word: self.search_whole_word,
            regex: self.search_regex,
        };
        self.sidebar.search_hits = self.search_index.search_with(
            &root,
            &self.sidebar.search_query,
            self.search_max_hits,
            options,
        );
        if let Some(error) = self.search_index.last_error().map(str::to_string) {
            self.show_status(&error);
        }
        self.sidebar.search_selected = 0;
    }

    fn open_search_hit(&mut self, index: usize) {
        let Some(hit) = self.sidebar.search_hits.get(index).cloned() else {
            return;
        };
        if self.open_path(hit.path).is_err() {
            self.show_status("打开文件失败");
            return;
        }
        let line = hit.line.saturating_sub(1);
        let line_start = self.editor.rope.line_start_of(line);
        let line_end = self.editor.rope.line_end_of(line);
        let pos = (line_start + hit.col).min(line_end);
        self.editor.move_cursor_to(pos);
        self.ensure_cursor_visible();
        self.show_status("跳到命中行");
        self.window.request_redraw();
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

    /// 调试会话是否还活着：活着就要定期轮询 DAP 事件（否则 stopped/terminated 收不到）。
    pub fn debug_waiting(&self) -> bool {
        self.debug.client.is_some()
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
        if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
            eprintln!("KEY {:?} mods={:?}", key_event, self.modifiers);
        }
        if key_event.state != ElementState::Pressed {
            return false;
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

        if matches!(key_event.logical_key, Key::Named(NamedKey::F10)) {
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
        let program = runner::python_program();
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
                    self.lsp.receiver = Some(crate::lsp::start_default(root));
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

    pub fn toggle_terminal(&mut self) {
        if std::env::var_os("MYNOVA_DEBUG_KEYS").is_some() {
            eprintln!(
                "TOGGLE before active={} focused={} panel={} pty={}",
                self.terminal.active,
                self.terminal.focused,
                self.panel.visible,
                self.terminal.pty.is_some()
            );
        }
        if self.terminal.active && self.terminal.focused {
            self.terminal.focused = false;
            self.show_status("终端失去焦点");
        } else {
            self.terminal.active = true;
            self.terminal.focused = true;
            self.panel.visible = true;
            self.lsp.show_diagnostics = false;
            if self.terminal.pty.is_none() {
                match crate::pty::PtyTerminal::spawn() {
                    Ok(pty) => {
                        self.show_status(&format!("PTY 终端：{}", pty.shell));
                        self.terminal.pty = Some(pty);
                        self.resize_terminal();
                    }
                    Err(err) => {
                        self.show_status(&format!("PTY 不可用：{err}"));
                    }
                }
            } else {
                self.show_status("终端：输入命令，Enter 执行，Esc 退出");
            }
        }
        self.ensure_cursor_visible();
        self.window.request_redraw();
    }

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

    pub fn terminal_running(&self) -> bool {
        if self.terminal.active && self.terminal.pty.is_some() {
            return true;
        }
        self.terminal.running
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

    pub fn render(&mut self) -> Result<()> {
        self.poll_lsp();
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
                spans: self.highlight_line(&text),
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

        let modified = if self.is_modified { "*" } else { "" };
        let hint = if self.status_message.is_empty() {
            String::new()
        } else {
            format!("    {}", self.status_message)
        };
        let cursors = if self.editor.extra_cursors().is_empty() {
            String::new()
        } else {
            format!("    {} 光标", self.editor.extra_cursors().len() + 1)
        };
        let task = if self.acceptance_running {
            "    ⟳ 验收运行中…".to_string()
        } else if self.lsp_starting() {
            "    ⟳ LSP 启动中…".to_string()
        } else {
            String::new()
        };
        let git = self
            .git_summary
            .as_deref()
            .map(|summary| format!("    {summary}"))
            .unwrap_or_default();
        let status = format!(
            "{}{}  ({language} · {} · {})   |   行 {}，列 {}   |   {} 字符{}{}{}{}   |   {}",
            modified,
            self.editor.file_name,
            crate::fileio::encoding_label(self.editor.encoding),
            crate::fileio::line_ending_label(self.editor.line_ending),
            self.editor.cursor.line + 1,
            self.editor.cursor.col + 1,
            self.editor.rope.len(),
            hint,
            cursors,
            task,
            git,
            self.lsp_short_status()
        );

        let status = if self.status_suffix.is_empty() {
            status
        } else {
            format!("{status}    |    {}", self.status_suffix)
        };
        let status = if self.preedit.is_empty() {
            status
        } else {
            format!("{status}    输入: {}", self.preedit)
        };
        let status = if self.external_note.is_empty() {
            status
        } else {
            format!("{status}    |    {}", self.external_note)
        };

        let sidebar_view = if self.sidebar.visible {
            let (view_title, view_rows, view_selected) = if self.sidebar.search_mode {
                let title = if self.sidebar.search_query.is_empty() {
                    "搜索：键入内容".to_string()
                } else {
                    format!(
                        "搜索: {}  ({} 命中)",
                        self.sidebar.search_query,
                        self.sidebar.search_hits.len()
                    )
                };
                let rows = self
                    .sidebar
                    .search_hits
                    .iter()
                    .map(|hit| SidebarRow {
                        label: format!(
                            "{}:{}  {}",
                            hit.path
                                .file_name()
                                .map(|name| name.to_string_lossy().to_string())
                                .unwrap_or_default(),
                            hit.line,
                            hit.text
                        ),
                        depth: 0,
                        color: file_type_color(&hit.path),
                    })
                    .collect();
                (title, rows, Some(self.sidebar.search_selected))
            } else if let Some(root) = &self.sidebar.root {
                let title = root
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| root.display().to_string());
                let rows = self
                    .sidebar
                    .entries
                    .iter()
                    .map(|entry| SidebarRow {
                        label: entry.label(),
                        depth: entry.depth,
                        color: file_type_color(&entry.path),
                    })
                    .collect();
                (title, rows, self.sidebar.selected)
            } else {
                (
                    "资源管理器   Ctrl+Shift+O 打开文件夹".to_string(),
                    Vec::new(),
                    None,
                )
            };
            Some(SidebarView {
                title: view_title,
                rows: view_rows,
                selected: view_selected,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else {
            None
        };
        if self.panel.running && self.panel.done.load(Ordering::SeqCst) {
            self.panel.running = false;
            if let Ok(mut output) = self.panel.output.lock() {
                output.retain(|line| line.text != "运行中…");
            }
        }
        let panel_view = if self.panel.visible {
            if self.debug.active {
                let mut lines: Vec<PanelLine> = Vec::new();
                lines.push(PanelLine {
                    text: format!("状态：{}", self.debug.status),
                    color: self.theme.fg,
                });
                if let Some(path) = self.editor.file_path.as_ref() {
                    let file = path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    for line in self.debug.breakpoints.lines_for(path).into_iter().take(6) {
                        let condition = self
                            .debug
                            .breakpoints
                            .condition_for(path, line)
                            .map(|value| format!("  if {value}"))
                            .unwrap_or_default();
                        lines.push(PanelLine {
                            text: format!("● {file}:{line}{condition}"),
                            color: [220, 120, 120],
                        });
                    }
                }
                if let Some(result) = &self.eval_result {
                    lines.push(PanelLine {
                        text: format!("求值：{result}"),
                        color: [120, 200, 160],
                    });
                }
                for frame in self.debug.frames.iter().take(6) {
                    lines.push(PanelLine {
                        text: format!("  {}  {}", frame.location(), frame.name),
                        color: [120, 170, 230],
                    });
                }
                for (id, name) in self.debug.threads.iter().take(4) {
                    let marker = if Some(*id) == self.debug.thread_id {
                        "▸"
                    } else {
                        " "
                    };
                    lines.push(PanelLine {
                        text: format!("{marker}线程：{name} ({id})"),
                        color: if Some(*id) == self.debug.thread_id {
                            [235, 200, 120]
                        } else {
                            [190, 170, 220]
                        },
                    });
                }
                for variable in self.debug.variables.iter().take(8) {
                    lines.push(PanelLine {
                        text: format!("  {variable}"),
                        color: [200, 200, 160],
                    });
                }
                for line in self.debug.output.iter().rev().take(6) {
                    lines.push(PanelLine {
                        text: format!("  {line}"),
                        color: [160, 160, 160],
                    });
                }
                Some(PanelView {
                    title: "调试（DAP）  F9 断点 · debug continue/step/stop".to_string(),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if let Some(lines) = &self.wasm_lines {
                let mut panel_lines = Vec::new();
                for (index, text) in lines.iter().enumerate() {
                    let color = if index == 1 {
                        [200, 200, 160]
                    } else {
                        [150, 200, 150]
                    };
                    panel_lines.push(PanelLine {
                        text: format!("  {text}"),
                        color,
                    });
                }
                Some(PanelView {
                    title: "WASM 沙箱（fuel 上限 · 无 WASI · 只暴露 mynova.log）".to_string(),
                    lines: panel_lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if let Some(lines) = &self.notebook_lines {
                let mut panel_lines = Vec::new();
                for text in lines {
                    panel_lines.push(PanelLine {
                        text: format!("  {text}"),
                        color: [170, 200, 230],
                    });
                }
                Some(PanelView {
                    title: "Notebook（nbformat 4 · Python 内核）".to_string(),
                    lines: panel_lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if let Some(lines) = &self.remote_lines {
                let mut panel_lines = Vec::new();
                for text in lines {
                    panel_lines.push(PanelLine {
                        text: format!("  {text}"),
                        color: [180, 210, 180],
                    });
                }
                Some(PanelView {
                    title: "SSH（系统 OpenSSH 客户端）".to_string(),
                    lines: panel_lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if self.show_outline {
                let mut lines: Vec<PanelLine> = self
                    .outline_items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let marker = if index == self.outline_selected { ">" } else { " " };
                        let kind = match item.kind {
                            mynova_core::OutlineKind::Function => "def",
                            mynova_core::OutlineKind::Class => "class",
                        };
                        PanelLine {
                            text: format!("{marker} {kind} {}  (行 {})", item.name, item.line + 1),
                            color: if index == self.outline_selected {
                                self.theme.selection
                            } else {
                                self.theme.fg
                            },
                        }
                    })
                    .collect();
                if lines.is_empty() {
                    lines.push(PanelLine {
                        text: "没有可显示的大纲".to_string(),
                        color: self.theme.fg,
                    });
                }
                Some(PanelView {
                    title: format!(
                        "大纲 ({})  ↑↓ 选择  Enter 跳转  Esc 关闭",
                        self.outline_items.len()
                    ),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if self.show_conflicts {
                let mut lines: Vec<PanelLine> = self
                    .conflict_hunks
                    .iter()
                    .enumerate()
                    .map(|(index, hunk)| {
                        let selected = index == self.conflict_index;
                        let state = match self.conflict_choices.get(index).copied().flatten() {
                            Some(mynova_core::ConflictChoice::Ours) => "ours",
                            Some(mynova_core::ConflictChoice::Theirs) => "theirs",
                            Some(mynova_core::ConflictChoice::Both) => "both",
                            None => "待解决",
                        };
                        let trunc = |text: String| {
                            if text.chars().count() > 36 {
                                format!("{}…", text.chars().take(36).collect::<String>())
                            } else {
                                text
                            }
                        };
                        PanelLine {
                            text: format!(
                                "{} #{} [{}] ours: {} | theirs: {}",
                                if selected { ">" } else { " " },
                                index + 1,
                                state,
                                trunc(hunk.ours.join(" / ")),
                                trunc(hunk.theirs.join(" / "))
                            ),
                            color: if selected {
                                self.theme.selection
                            } else {
                                self.theme.fg
                            },
                        }
                    })
                    .collect();
                if lines.is_empty() {
                    lines.push(PanelLine {
                        text: "没有冲突".to_string(),
                        color: self.theme.fg,
                    });
                }
                Some(PanelView {
                    title: format!(
                        "冲突块 ({})  o=ours t=theirs b=both  ↑↓ 切换  Esc 关闭",
                        self.conflict_hunks.len()
                    ),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if let Some(segments) = &self.hunk_segments {
                let mut lines: Vec<PanelLine> = Vec::new();
                let mut index = 0usize;
                for segment in segments {
                    if let mynova_core::DiffSegment::Hunk { old, new } = segment {
                        let marker = if index == self.hunk_index { ">" } else { " " };
                        let state = if self
                            .hunk_choices
                            .get(index)
                            .copied()
                            .unwrap_or(true)
                        {
                            "缓冲"
                        } else {
                            "磁盘"
                        };
                        lines.push(PanelLine {
                            text: format!(
                                "{marker} #{}  旧 {} 行 / 新 {} 行  当前:{}",
                                index + 1,
                                old.len(),
                                new.len(),
                                state
                            ),
                            color: if index == self.hunk_index {
                                self.theme.selection
                            } else {
                                self.theme.fg
                            },
                        });
                        if index == self.hunk_index {
                            let preview = |items: &[String]| {
                                let joined = items.join(" ⏎ ");
                                if joined.chars().count() > 64 {
                                    format!("{}…", joined.chars().take(64).collect::<String>())
                                } else {
                                    joined
                                }
                            };
                            if !old.is_empty() {
                                lines.push(PanelLine {
                                    text: format!("      - {}", preview(old)),
                                    color: [220, 100, 100],
                                });
                            }
                            if !new.is_empty() {
                                lines.push(PanelLine {
                                    text: format!("      + {}", preview(new)),
                                    color: [90, 200, 120],
                                });
                            }
                        }
                        index += 1;
                    }
                }
                Some(PanelView {
                    title: format!(
                        "逐块对比 ({})  a=磁盘 b=缓冲  ↑↓  Enter 应用  ←/→ 全部  Esc 关闭",
                        self.hunk_choices.len()
                    ),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if self.show_exports {
                let lines: Vec<PanelLine> = if self.export_files.is_empty() {
                    vec![PanelLine {
                        text: "（导出目录为空：先执行「导出方案」或「导出运行记录」）".to_string(),
                        color: self.theme.fg,
                    }]
                } else {
                    self.export_files
                        .iter()
                        .map(|name| PanelLine {
                            text: name.clone(),
                            color: [120, 170, 230],
                        })
                        .collect()
                };
                Some(PanelView {
                    title: format!("导出目录 ({})  Esc 关闭", self.export_files.len()),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if let Some(diff) = &self.diff_lines {
                Some(PanelView {
                    title: "与磁盘比较  ← 接受磁盘版本 / → 保留编辑器版本 / Esc 关闭".to_string(),
                    lines: diff.clone(),
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if self.show_schemes {
                let selected = self.schemes.get(self.scheme_selected);
                if self.scheme_detail {
                    let (title, lines) = match selected {
                        Some(scheme) => {
                            let acceptance = if scheme.acceptance.is_empty() {
                                "（无）".to_string()
                            } else {
                                scheme.acceptance.join("; ")
                            };
                            let files = if scheme.files.is_empty() {
                                "（无）".to_string()
                            } else {
                                scheme.files.join("; ")
                            };
                            let recent = self
                                .sidebar
                                .root
                                .as_ref()
                                .map(|root| {
                                    crate::run::load_all(root)
                                        .into_iter()
                                        .filter(|run| run.scheme_id == scheme.id)
                                        .take(3)
                                        .map(|run| format!("{} {}", run.id, run.output))
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default();
                            (
                                format!("方案详情  {}  Esc 返回列表", scheme.id),
                                vec![
                                    PanelLine {
                                        text: format!("id: {}", scheme.id),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("title: {}", scheme.title),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("status: {}", scheme.status.as_str()),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("goal: {}", scheme.goal),
                                        color: [120, 200, 255],
                                    },
                                    PanelLine {
                                        text: format!("acceptance: {acceptance}"),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("files: {files}"),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("updated: {}", scheme.updated_at),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!(
                                            "recent runs: {}",
                                            if recent.is_empty() {
                                                "（无）".to_string()
                                            } else {
                                                recent.join(" | ")
                                            }
                                        ),
                                        color: [90, 200, 120],
                                    },
                                ],
                            )
                        }
                        None => (
                            "方案详情".to_string(),
                            vec![PanelLine {
                                text: "没有选中方案".to_string(),
                                color: self.theme.fg,
                            }],
                        ),
                    };
                    Some(PanelView {
                        title,
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                } else {
                    let mut lines: Vec<PanelLine> = self
                        .schemes
                        .iter()
                        .enumerate()
                        .map(|(index, scheme)| {
                            let marker = if index == self.scheme_selected { ">" } else { " " };
                            PanelLine {
                                text: format!(
                                    "{marker} [{}] {}",
                                    scheme.status.as_str(),
                                    scheme.title
                                ),
                                color: if index == self.scheme_selected {
                                    self.theme.selection
                                } else {
                                    self.theme.fg
                                },
                            }
                        })
                        .collect();
                    if lines.is_empty() {
                        lines.push(PanelLine {
                            text: "还没有方案：命令面板 → 新建方案".to_string(),
                            color: self.theme.fg,
                        });
                    }
                    Some(PanelView {
                        title: format!(
                            "方案 ({})  ↑↓ 选择  Enter 详情  Esc 关闭",
                            self.schemes.len()
                        ),
                        lines,
                        bg: self.theme.gutter_bg,
                        title_fg: self.theme.status_fg,
                    })
                }
            } else if self.show_runs {
                let (title, lines) = if self.run_detail {
                    match self.runs.get(self.run_selected) {
                        Some(run) => {
                            let scheme = if run.scheme_id.is_empty() {
                                "（无）".to_string()
                            } else {
                                run.scheme_id.clone()
                            };
                            (
                                format!("运行详情  {}  Esc 返回列表  Enter 打开方案", run.id),
                                vec![
                                    PanelLine {
                                        text: format!("id: {}", run.id),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("scheme: {scheme}"),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("status: {}", run.status),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("started: {}", run.started_at),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("finished: {}", run.finished_at),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!(
                                            "duration: {}s",
                                            run.finished_at.saturating_sub(run.started_at)
                                        ),
                                        color: self.theme.fg,
                                    },
                                    PanelLine {
                                        text: format!("output: {}", run.output),
                                        color: [90, 200, 120],
                                    },
                                ],
                            )
                        }
                        None => (
                            "运行详情".to_string(),
                            vec![PanelLine {
                                text: "没有选中运行".to_string(),
                                color: self.theme.fg,
                            }],
                        ),
                    }
                } else {
                    let mut lines: Vec<PanelLine> = self
                        .runs
                        .iter()
                        .enumerate()
                        .map(|(index, run)| {
                            let marker = if index == self.run_selected { ">" } else { " " };
                            PanelLine {
                                text: format!(
                                    "{marker} [{}] {}  {}",
                                    run.status, run.id, run.output
                                ),
                                color: if index == self.run_selected {
                                    self.theme.selection
                                } else {
                                    self.theme.fg
                                },
                            }
                        })
                        .collect();
                    if lines.is_empty() {
                        lines.push(PanelLine {
                            text: "还没有运行记录：先执行“与磁盘比较”".to_string(),
                            color: self.theme.fg,
                        });
                    }
                    (
                        format!(
                            "运行记录 ({})  ↑↓ 选择  Enter 详情  Esc 关闭",
                            self.runs.len()
                        ),
                        lines,
                    )
                };
                Some(PanelView {
                    title,
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if self.lsp.show_diagnostics {
                let mut lines: Vec<PanelLine> = Vec::new();
                if let Some(client) = &self.lsp.client {
                    if let Some(path) = self.editor.file_path.as_ref() {
                        for diagnostic in client.diagnostics_for(path) {
                            let (tag, color) = match diagnostic.severity {
                                1 => ("E", [235, 90, 90]),
                                2 => ("W", [230, 190, 80]),
                                _ => ("I", [120, 180, 120]),
                            };
                            lines.push(PanelLine {
                                text: format!(
                                    "{tag} 行 {}:{}  {}",
                                    diagnostic.line + 1,
                                    diagnostic.col + 1,
                                    diagnostic.message
                                ),
                                color,
                            });
                        }
                    }
                }
                if lines.is_empty() {
                    lines.push(PanelLine {
                        text: "没有诊断（或 LSP 尚未返回）".to_string(),
                        color: self.theme.fg,
                    });
                }
                Some(PanelView {
                    title: format!("诊断 ({})    F8 关闭", lines.len()),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else if self.terminal.active {
                let history = self
                    .terminal
                    .history
                    .lock()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let mut lines: Vec<PanelLine> = history
                    .iter()
                    .map(|line| PanelLine {
                        text: line.text.clone(),
                        color: self.line_color(line.kind),
                    })
                    .collect();
                lines.push(PanelLine {
                    text: format!("> {}", self.terminal.input),
                    color: [120, 200, 255],
                });
                let mode = if let Some(pty) = &self.terminal.pty {
                    if pty.alive() {
                        format!("PTY {}", pty.shell)
                    } else {
                        format!("PTY {}（已退出）", pty.shell)
                    }
                } else {
                    "命令面板".to_string()
                };
                Some(PanelView {
                    title: format!("终端（{mode}）  F6 聚焦/退出  Ctrl+` 关闭"),
                    lines,
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            } else {
                let lines = self
                    .panel
                    .output
                    .lock()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                Some(PanelView {
                    title: self.panel.title.clone(),
                    lines: lines
                        .iter()
                        .map(|line| PanelLine {
                            text: line.text.clone(),
                            color: self.line_color(line.kind),
                        })
                        .collect(),
                    bg: self.theme.gutter_bg,
                    title_fg: self.theme.status_fg,
                })
            }
        } else {
            None
        };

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
                self.visible_sidebar_width(),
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

        let terminal_view = if self.panel.visible
            && self.terminal.active
            && self.terminal.pty.is_some()
        {
            let pty = self.terminal.pty.as_ref().unwrap();
            let version = pty.screen_version();
            let offset = self.terminal.scroll_back;
            let shell = pty.shell.clone();
            let stale = self
                .term_cache
                .as_ref()
                .map(|cache| cache.version != version || cache.offset != offset)
                .unwrap_or(true);
            if stale {
                let (rows, caret, start_abs, bg) = pty.snapshot(offset);
                self.term_cache = Some(TermCache {
                    version,
                    offset,
                    rows: rows.into(),
                    caret,
                    start_abs,
                    bg,
                });
            }
            let cache = self.term_cache.as_ref().unwrap();
            let rows = cache.rows.clone();
            let caret = cache.caret;
            let start_abs = cache.start_abs;
            let bg = cache.bg;
            let selection_view = self
                .terminal
                .selection
                .and_then(|((r0, c0), (r1, c1))| {
                    let last = start_abs + rows.len().saturating_sub(1);
                    if rows.is_empty() || r1 < start_abs || r0 > last {
                        return None;
                    }
                    let v0 = r0.max(start_abs) - start_abs;
                    let v1 = r1.min(last) - start_abs;
                    let c_start = if r0 < start_abs { 0 } else { c0 };
                    let c_end = if r1 > last { usize::MAX / 2 } else { c1 };
                    Some(((v0, c_start), (v1, c_end)))
                });
            let hint = if self.terminal.scroll_back > 0 {
                format!(
                    "  回看 {} 行（Shift+PgDn 回到底部）",
                    self.terminal.scroll_back
                )
            } else {
                "  Shift+PgUp 回看".to_string()
            };
            Some(TerminalView {
                title: format!(
                    "终端（PTY {}）{}  F6 退出焦点  Ctrl+` 关闭",
                    shell, hint
                ),
                rows,
                caret,
                selection: selection_view,
                selection_color: self.theme.selection,
                bg,
                title_fg: self.theme.status_fg,
                caret_color: self.theme.cursor,
            })
        } else {
            None
        };

        let modal_view = if self.git_commit_modal {
            Some(ModalView {
                title: "Git 提交".to_string(),
                message: format!("提交信息：{}_", self.git_commit_message),
                buttons: vec!["提交".to_string(), "取消".to_string()],
                selected: 0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.settings_modal {
            Some(ModalView {
                title: "设置".to_string(),
                message: format!(
                    "主题：{}     保存时格式化：{}     ↑/↓ 选择   Enter 切换   Esc 关闭",
                    if self.is_dark() { "深色" } else { "浅色" },
                    if self.format_on_save { "开" } else { "关" }
                ),
                buttons: vec![
                    "切换主题".to_string(),
                    "格式化保存".to_string(),
                    "关闭".to_string(),
                ],
                selected: self.settings_selected.min(2),
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.clear_backup_confirm {
            Some(ModalView {
                title: "清空崩溃备份".to_string(),
                message: "删除所有自动备份文件？此操作不可撤销。".to_string(),
                buttons: vec!["清空".to_string(), "取消".to_string()],
                selected: 0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if let Some(entries) = &self.restore_prompt {
            Some(ModalView {
                title: format!("发现 {} 个未保存备份", entries.len()),
                message: format!(
                    "最近：{}（{}）",
                    entries[0].name,
                    entries[0]
                        .original
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "无路径".to_string())
                ),
                buttons: vec!["恢复最近".to_string(), "忽略".to_string()],
                selected: 0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.shortcuts_modal {
            Some(ModalView {
                title: "键盘快捷键".to_string(),
                message: "F9 断点 · Ctrl+S 保存 · Ctrl+F 查找 · Ctrl+Shift+F 项目搜索 · Ctrl+Shift+P 命令面板 · Alt+点击 多光标 · Tab snippet 跳转".to_string(),
                buttons: vec!["确定".to_string()],
                selected: 0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.about_modal {
            Some(ModalView {
                title: "关于 MyNova".to_string(),
                message: "MyNova 0.6.0 · Rust 单文件编辑器原型".to_string(),
                buttons: vec!["确定".to_string()],
                selected: 0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.delete_target.is_some() {
            Some(ModalView {
                title: "确认删除".to_string(),
                message: self
                    .delete_target
                    .as_ref()
                    .map(|path| format!("确定删除 {} ？", path.display()))
                    .unwrap_or_default(),
                buttons: vec!["删除".to_string(), "取消".to_string()],
                selected: 0,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.conflict_modal {
            Some(ModalView {
                title: "文件已被外部修改".to_string(),
                message: "覆盖会丢弃磁盘内容，重载会丢弃本地修改。".to_string(),
                buttons: vec!["覆盖".to_string(), "重载".to_string(), "取消".to_string()],
                selected: self.conflict_selected,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.close_confirm {
            Some(ModalView {
                title: "退出 MyNova".to_string(),
                message: format!(
                    "有 {} 个文件未保存，如何处理？",
                    self.modified_tab_count()
                ),
                buttons: vec![
                    "保存并退出".to_string(),
                    "不保存".to_string(),
                    "取消".to_string(),
                ],
                selected: self.close_selected,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else if self.replace_confirm {
            Some(ModalView {
                title: "全部替换".to_string(),
                message: format!(
                    "确认将 {} 处 \"{}\" 替换为 \"{}\" ？",
                    self.editor.find_results.len(),
                    self.editor.find_query,
                    self.replace_query
                ),
                buttons: vec!["确认".to_string(), "取消".to_string()],
                selected: self.confirm_selected,
                bg: self.theme.gutter_bg,
                fg: self.theme.fg,
                selected_bg: self.theme.selection,
            })
        } else {
            None
        };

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
            active_tab: Some(self.active),
            tab_active_bg: self.theme.line_highlight,
            sidebar: sidebar_view,
            sidebar_width: self.visible_sidebar_width(),
            panel: if terminal_view.is_some() {
                None
            } else {
                panel_view
            },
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
            terminal: terminal_view,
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
            clip_right: if self.right_panel_visible {
                Some(
                    self.renderer.size().width as f32
                        - RIGHT_PANEL_WIDTH
                        - RIGHT_RAIL_WIDTH
                        - 4.0,
                )
            } else {
                None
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
                .fold_marker_bounds(self.visible_sidebar_width());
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
                },
                "extra_selections": self.editor.extra_selections().len(),
                "layout": {
                    "top": TOP_BAR_HEIGHT,
                    "pad_top": 8.0,
                    "line_h": self.renderer.body_line_height(),
                    "fold": [fold_left, fold_right],
                    "text_left": self.renderer.text_origin_x(
                        self.visible_sidebar_width(),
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
                "sidebar": {
                    "root": self.sidebar.root.as_ref().map(|path| path.to_string_lossy().to_string()),
                    "rows": self
                        .sidebar
                        .entries
                        .iter()
                        .take(80)
                        .map(|entry| entry.name.clone())
                        .collect::<Vec<_>>(),
                    "selected": self.sidebar.selected,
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
                "shortcuts": self.shortcuts_modal,
                "status": frame.status,
            });
            eprintln!("STATE {state}");
        }
        self.renderer.render(&frame)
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

    fn highlight_line(&self, text: &str) -> Vec<Span> {
        if text.is_empty() {
            return Vec::new();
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
            .text_origin_x(self.visible_sidebar_width(), total);
        let panel_w = if self.right_panel_visible {
            RIGHT_PANEL_WIDTH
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
    "诊断",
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
    "重命名符号",
    "逐块对比",
    "重命名方案",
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
    "SSH 演示",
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
        ("hunks", "逐块对比"),
        ("rename scheme", "重命名方案"),
        ("edit scheme goal", "编辑方案目标"),
        ("edit scheme acceptance", "编辑验收命令"),
        ("run acceptance", "运行方案验收"),
        ("clear backups", "清空崩溃备份"),
        ("reload file", "重新加载文件"),
        ("settings", "设置"),
        ("toggle right panel", "切换右侧面板"),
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
        ("ssh demo", "SSH 演示"),
        ("ime demo", "IME 预编辑演示"),
        ("cancel acceptance", "取消方案验收"),
        ("cycle scheme", "切换方案状态"),
        ("format and save", "保存并格式化"),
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

/// 设置模态的按钮数：0 切换主题 / 1 格式化保存 / 2 关闭。
const SETTINGS_BUTTONS: usize = 3;

/// 设置模态的键盘导航：在 `0..SETTINGS_BUTTONS` 内循环，越界输入先夹紧。
fn setting_step(selected: usize, forward: bool) -> usize {
    let selected = selected.min(SETTINGS_BUTTONS - 1);
    if forward {
        (selected + 1) % SETTINGS_BUTTONS
    } else {
        (selected + SETTINGS_BUTTONS - 1) % SETTINGS_BUTTONS
    }
}

/// 鼠标是否落在侧栏分隔线上（±4px）。
fn sidebar_divider_hit(x: f32, sidebar_width: f32) -> bool {
    (x - sidebar_width).abs() <= 4.0
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_sidebar_width, column_at_x, external_change, identifier_prefix, matching_brackets,
        parse_goto_line, scroll_for_drag, selection_text, setting_step, sidebar_divider_hit,
        word_bounds,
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
        // 分隔线上按下
        assert!(sidebar_divider_hit(232.0, width));
        assert!(!sidebar_divider_hit(260.0, width));
        // 拖到 300 -> 宽度 300
        width = clamp_sidebar_width(300.0);
        assert_eq!(width, 300.0);
        // 继续拖到屏幕外 -> 夹到 420
        width = clamp_sidebar_width(900.0);
        assert_eq!(width, 420.0);
        // 反向拖回 -> 夹到 170
        width = clamp_sidebar_width(20.0);
        assert_eq!(width, 170.0);
        assert!(sidebar_divider_hit(width + 3.0, width));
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
    fn setting_step_cycles_three_buttons_both_ways() {
        // 前进：0→1→2→0；后退：0→2→1→0。
        assert_eq!(setting_step(0, true), 1);
        assert_eq!(setting_step(1, true), 2);
        assert_eq!(setting_step(2, true), 0);
        assert_eq!(setting_step(0, false), 2);
        assert_eq!(setting_step(2, false), 1);
        // 越界输入先夹紧到最后一个按钮，不会 panic/绕圈。
        assert_eq!(setting_step(9, true), 0);
        assert_eq!(setting_step(9, false), 1);
    }
}
