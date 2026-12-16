//! wgpu 文本/界面渲染器
//!
//! 每帧由 `GuiApp` 组装一个 [`Frame`]：可见行、选区、光标、状态栏。
//! 渲染器负责排版（行号槽、行高、字宽）并一次性提交顶点。
//!
//! 原型级限制：没有排版缓存；每帧重建可见行的顶点。

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use fontdue::{Font, FontSettings};
use winit::dpi::PhysicalSize;
use winit::window::Window;

const ATLAS_SIZE: u32 = 1024;
const BODY_PX: u32 = 24;
const SMALL_PX: u32 = 15;
const STATUS_H: f32 = 28.0;
const TOP_H: f32 = 34.0;
const BREADCRUMB_H: f32 = 22.0;
const TAB_W: f32 = 170.0;
const TAB_X: f32 = 6.0;
const PAD_TOP: f32 = 8.0;
const PAD_X: f32 = 6.0;
const GUTTER_PAD: f32 = 10.0;
/// 行号槽左侧给折叠标记（`+` / `-`）预留的宽度。
const FOLD_MARK_W: f32 = 12.0;
/// 正文文本在 `clip_right` 之外再多生成这么多像素的字形：
/// 边界上的半个字形交给 scissor 裁，再往右才跳过（纯性能优化，不是裁剪依据）。
const GLYPH_CLIP_SLACK: f32 = 32.0;
const TAB_SPACES: f32 = 4.0;
const SIDEBAR_W: f32 = 230.0;
/// 左侧活动栏宽度（IntelliJ 风格）。
const ACTIVITY_W: f32 = 44.0;
/// 右侧工具窗宽度。
const RIGHT_W: f32 = 260.0;
/// 最右侧图标栏宽度。
const RAIL_W: f32 = 34.0;
const SIDEBAR_TITLE_H: f32 = 30.0;
const TREE_ROW_H: f32 = 22.0;
const PANEL_H: f32 = 190.0;
const PANEL_TITLE_H: f32 = 24.0;
const PANEL_LINE_H: f32 = 17.0;
const PANEL_PX: u32 = 13;

/// 顶栏高度（标签栏/查找栏共用），鼠标命中测试需要。
pub const TOP_BAR_HEIGHT: f32 = TOP_H;
pub const EDITOR_TOP: f32 = TOP_H + BREADCRUMB_H;
/// 单个标签的固定宽度。
pub const TAB_WIDTH: f32 = TAB_W;
/// 标签条左侧起始 x。
pub const TAB_START_X: f32 = TAB_X;
/// 侧栏宽度。
pub const SIDEBAR_WIDTH: f32 = SIDEBAR_W;
/// 活动栏宽度。
pub const ACTIVITY_BAR_WIDTH: f32 = ACTIVITY_W;
/// 右侧工具窗宽度。
pub const RIGHT_PANEL_WIDTH: f32 = RIGHT_W;
pub const RIGHT_RAIL_WIDTH: f32 = RAIL_W;
/// 右侧 Content 面板第一行文本的 y 坐标（标题栏下方）。
pub const RIGHT_PANEL_LINES_TOP: f32 = TOP_H + 52.0;
/// 右侧 Content 面板行高。
pub const RIGHT_PANEL_LINE_H: f32 = 22.0;
/// 侧栏第一行文件树条目的 y 坐标。
pub const SIDEBAR_ROWS_TOP: f32 = TOP_H + SIDEBAR_TITLE_H;
/// 文件树单行高度。
pub const TREE_ROW_HEIGHT: f32 = TREE_ROW_H;
/// 状态栏高度。
pub const STATUS_BAR_HEIGHT: f32 = STATUS_H;
/// 底部输出面板高度。
pub const PANEL_HEIGHT: f32 = PANEL_H;

/// 侧栏/编辑区横向布局：返回 `(sidebar_x, editor_left, editor_right)`。
///
/// - `sidebar_right == false`：侧栏在活动栏右侧（默认布局），编辑区从侧栏右侧开始；
/// - `sidebar_right == true`：侧栏贴在编辑区右侧、右侧工具窗（`right_total`）左侧，编辑区从活动栏右侧开始。
/// - 没有侧栏（`has_sidebar == false`）时按「没有侧栏」处理，忽略 `sidebar_right`。
pub fn layout_columns(
    width: f32,
    sidebar_w: f32,
    has_sidebar: bool,
    sidebar_right: bool,
    right_total: f32,
) -> (f32, f32, f32) {
    let right_total = right_total.max(0.0);
    if has_sidebar && sidebar_right {
        let editor_right = (width - right_total - sidebar_w).max(ACTIVITY_W);
        (editor_right, ACTIVITY_W, editor_right)
    } else if has_sidebar {
        let editor_left = ACTIVITY_W + sidebar_w;
        (ACTIVITY_W, editor_left, (width - right_total).max(editor_left))
    } else {
        (ACTIVITY_W, ACTIVITY_W, (width - right_total).max(ACTIVITY_W))
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct ImageVertex {
    position: [f32; 2],
    uv: [f32; 2],
}

#[derive(Copy, Clone, Debug)]
struct Glyph {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    advance: f32,
    xmin: i32,
    ymin: i32,
}

/// 一段同色文本。
#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub color: [u8; 3],
}

impl Span {
    pub fn new(text: impl Into<String>, color: [u8; 3]) -> Self {
        Self {
            text: text.into(),
            color,
        }
    }
}

/// 可见的一行：行号、文档内起始字符下标、若干着色片段。
#[derive(Clone, Debug)]
pub struct LineItem {
    pub number: usize,
    pub start_char: usize,
    pub spans: Vec<Span>,
    pub hint: Option<String>,
}

impl LineItem {
    pub fn char_count(&self) -> usize {
        self.spans.iter().map(|s| s.text.chars().count()).sum()
    }
}

/// 侧栏里的一行（文件树或搜索结果）。
#[derive(Clone, Debug)]
pub struct SidebarRow {
    pub label: String,
    pub depth: usize,
    /// 行首色块（按文件类型）。
    pub color: [u8; 3],
}

/// 底部面板的一行输出。
#[derive(Clone, Debug)]
pub struct PanelLine {
    pub text: String,
    pub color: [u8; 3],
}

/// 底部面板内嵌图片（RGB，逐像素矩形绘制；仅小图用）。
#[derive(Clone, Debug)]
pub struct PanelImage {
    pub width: u32,
    pub height: u32,
    /// 行优先 RGB。
    pub pixels: Vec<[u8; 3]>,
}

/// 底部输出面板（运行结果/命令输出）。
pub struct PanelView {
    pub title: String,
    pub lines: Vec<PanelLine>,
    pub bg: [u8; 3],
    pub title_fg: [u8; 3],
}

pub struct SideDiffRow {
    pub left: String,
    pub right: String,
    pub left_color: [u8; 3],
    pub right_color: [u8; 3],
}

pub struct SideDiffView {
    pub title: String,
    pub rows: Vec<SideDiffRow>,
    pub scroll: usize,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub divider: [u8; 3],
}

pub struct HoverView {
    pub x: f32,
    pub y: f32,
    pub lines: Vec<String>,
}

pub struct MinimapView {
    pub colors: Vec<[u8; 3]>,
    pub total: usize,
    pub view_start: usize,
    pub view_end: usize,
}

/// 补全候选浮层。
pub struct CompletionView {
    pub items: Vec<String>,
    pub selected: usize,
    pub x: f32,
    pub y: f32,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub selected_bg: [u8; 3],
}

/// 右键上下文菜单。
pub struct ActivityBarView {
    pub items: Vec<String>,
    pub active: Option<usize>,
}

pub struct RightRailView {
    pub items: Vec<String>,
    pub active: Option<usize>,
}

pub struct RightPanelView {
    pub title: String,
    pub lines: Vec<String>,
}

pub struct MenuBarView {
    pub items: Vec<String>,
    pub active: Option<usize>,
}

pub struct ContextMenuView {
    pub items: Vec<String>,
    /// 与 items 对应，可为空；非空时在每行右侧画快捷键提示。
    pub shortcuts: Vec<String>,
    /// 与 items 对应；true 表示禁用（灰显）。
    pub disabled: Vec<bool>,
    pub selected: usize,
    pub x: f32,
    pub y: f32,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub selected_bg: [u8; 3],
}

/// 模态确认框（替换全部等高风险操作）。
pub struct ModalView {
    pub title: String,
    pub message: String,
    pub buttons: Vec<String>,
    pub selected: usize,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub selected_bg: [u8; 3],
}

/// 模态框几何（渲染与鼠标命中测试共用）。
#[derive(Clone, Copy, Debug)]
pub struct ModalGeometry {
    pub box_x: f32,
    pub box_y: f32,
    pub box_w: f32,
    pub box_h: f32,
}

/// 菜单标签宽度（与点击命中共享同一公式）。
pub fn menu_label_width(text: &str) -> f32 {
    14.0 + text.chars().count() as f32 * 9.0
}

/// 右对齐的菜单标签矩形 (x, width)。
pub fn menu_label_rects(items: &[String], width: f32) -> Vec<(f32, f32)> {
    let total: f32 = items.iter().map(|item| menu_label_width(item)).sum();
    let mut x = (width - total - 8.0).max(0.0);
    items
        .iter()
        .map(|item| {
            let w = menu_label_width(item);
            let rect = (x, w);
            x += w;
            rect
        })
        .collect()
}

pub fn modal_geometry(width: f32, height: f32) -> ModalGeometry {
    let box_w = 460.0f32.min(width - 60.0);
    let box_h = 160.0f32;
    ModalGeometry {
        box_x: (width - box_w) / 2.0,
        box_y: (height - box_h) / 2.0,
        box_w,
        box_h,
    }
}

impl ModalGeometry {
    pub fn button_rect(&self, index: usize) -> (f32, f32, f32, f32) {
        let width = 96.0;
        let height = 28.0;
        let x = self.box_x + 16.0 + index as f32 * (width + 16.0);
        let y = self.box_y + self.box_h - 44.0;
        (x, y, width, height)
    }
}

/// 水平滚动条几何（由 GUI 计算，渲染器只负责画）。
#[derive(Clone, Copy, Debug)]
pub struct HScrollbar {    pub track_x: f32,
    pub track_w: f32,
    pub thumb_x: f32,
    pub thumb_w: f32,
}

/// ANSI 终端视图：按行着色的文本 + 光标。
#[derive(Clone)]
pub struct TerminalView {
    pub title: String,
    pub rows: std::sync::Arc<[Vec<(String, [u8; 3], Option<[u8; 3]>)>]>,
    pub caret: Option<(usize, usize)>,
    /// 选区：((起始行, 起始列), (结束行, 结束列))，行列为视口坐标。
    pub selection: Option<((usize, usize), (usize, usize))>,
    pub selection_color: [u8; 3],
    pub bg: [u8; 3],
    pub title_fg: [u8; 3],
    pub caret_color: [u8; 3],
}

/// 终端面板标题栏高度（GUI 命中测试共用）。
pub const PANEL_TITLE_HEIGHT: f32 = PANEL_TITLE_H;
/// 终端面板行高（GUI 命中测试共用）。
pub const PANEL_LINE_HEIGHT: f32 = PANEL_LINE_H;

/// 侧栏视图模型。
pub struct SidebarView {
    pub title: String,
    pub rows: Vec<SidebarRow>,
    pub selected: Option<usize>,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub selected_bg: [u8; 3],
}

/// 一帧的完整绘制输入。
#[derive(Default)]
pub struct Frame {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub gutter_bg: [u8; 3],
    pub selection_bg: [u8; 3],
    pub line_highlight: [u8; 3],
    pub cursor_color: [u8; 3],
    pub status_bg: [u8; 3],
    pub status_fg: [u8; 3],
    pub top_bar: String,
    pub top_bar_bg: [u8; 3],
    pub top_bar_fg: [u8; 3],
    pub match_bg: [u8; 3],
    /// 标签页标题；为空时顶栏改画 `top_bar` 文本（查找栏/路径）。
    pub tabs: Vec<String>,
    pub breadcrumbs: Vec<String>,
    pub active_tab: Option<usize>,
    pub tab_active_bg: [u8; 3],
    pub sidebar: Option<SidebarView>,
    /// 侧栏宽度（像素）；`sidebar` 为 None 时忽略。
    pub sidebar_width: f32,
    /// 文件树侧栏是否显示在右侧（false = 默认左侧）。
    pub sidebar_right: bool,
    pub panel: Option<PanelView>,
    pub side_diff: Option<SideDiffView>,
    /// 面板内嵌图片（优先于文本行显示）。
    pub panel_image: Option<PanelImage>,
    pub completion: Option<CompletionView>,
    pub hover: Option<HoverView>,
    pub minimap: Option<MinimapView>,
    /// 横向滚动的像素偏移（0 = 行首）
    pub scroll_x: f32,
    pub context_menu: Option<ContextMenuView>,
    pub submenu: Option<ContextMenuView>,
    pub h_scrollbar: Option<HScrollbar>,
    pub terminal: Option<TerminalView>,
    pub terminal_secondary: Option<TerminalView>,
    pub modal: Option<ModalView>,
    pub status: String,
    pub total_lines: usize,
    pub lines: Vec<LineItem>,
    /// 文档字符范围
    pub selection: Option<(usize, usize)>,
    /// 查找命中的全部范围（文档字符下标）
    pub matches: Vec<(usize, usize)>,
    /// 文档字符下标
    pub cursor: Option<usize>,
    /// 额外光标（多光标）的文档字符下标
    pub extra_cursors: Vec<usize>,
    /// IME 预编辑串（画在主光标处；None/空串表示没有预编辑）
    pub preedit: Option<String>,
    /// 调试暂停的当前行（1-based）；画一层淡黄色高亮。
    pub debug_line: Option<usize>,
    /// 额外选区（文档字符范围）
    pub extra_selections: Vec<(usize, usize)>,
    /// 顶部菜单栏（右侧对齐）
    pub menu_bar: Option<MenuBarView>,
    pub activity_bar: Option<ActivityBarView>,
    pub right_panel: Option<RightPanelView>,
    pub right_rail: Option<RightRailView>,
    /// 正文文本裁剪右边界（None=不裁）。
    pub clip_right: Option<f32>,
    /// 可折叠块的起始行号（1-based；折叠标记只画在可见行上）。
    pub fold_starts: Vec<usize>,
    /// 已折叠块的起始行号（1-based），标记显示 `+`；否则显示 `-`。
    pub folded_starts: Vec<usize>,
    /// 当前文件的断点行号（1-based）：行号槽整行淡红底。
    pub breakpoints: Vec<usize>,
}

/// 把 RGBA8 像素写成 PNG（离屏快照用）。
pub fn save_png(
    path: &std::path::Path,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<()> {
    let file = std::fs::File::create(path)?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    Ok(())
}

pub struct Renderer {
    surface: Option<wgpu::Surface<'static>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    image_pipeline: wgpu::RenderPipeline,
    image_layout: wgpu::BindGroupLayout,
    image_sampler: wgpu::Sampler,
    image_texture: Option<wgpu::Texture>,
    image_bind_group: Option<wgpu::BindGroup>,
    image_key: u64,
    image_draw: Option<(f32, f32, f32, f32)>,
    atlas: wgpu::Texture,
    atlas_pixels: Vec<u8>,
    next_x: u32,
    clip_right: f32,
    /// `build_vertices` 里"正文层"占用的顶点区间（正文行循环之前/之后各记一次）。
    /// 渲染时只对这一段设 scissor，其余 UI（侧栏/顶栏/面板/状态栏/菜单）不受影响。
    body_range: (usize, usize),
    /// 上一帧总顶点数（长行压测/STATE 用）。
    last_vertices: usize,
    next_y: u32,
    row_height: u32,
    glyphs: HashMap<(char, u8), Glyph>,
    white_uv: [f32; 2],
    font: Font,
    fallback: Option<Font>,
    /// 是否尝试过懒加载 fallback（只试一次）。
    fallback_loaded: bool,
    /// 后台加载完成后热替换的中文字体（首帧先用 ASCII 字体）。
    cjk_font: Option<Font>,
    cjk_rx: Option<std::sync::mpsc::Receiver<Option<Font>>>,
    size: PhysicalSize<u32>,
}

impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self> {
        let step = std::time::Instant::now();
        let debug = std::env::var_os("MYNOVA_DEBUG_START").is_some();
        // 先用小字体出首帧；CJK 字体在后台解析，完成后热替换。
        let ascii_font = load_ascii_font()?;
        let (cjk_tx, cjk_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = cjk_tx.send(load_cjk_font());
        });
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window)
            .map_err(|e| anyhow!("创建窗口 surface 失败: {e}"))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| anyhow!("找不到可用的 GPU 适配器（显卡驱动 / 远程桌面会触发）"))?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("MyNova Device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .map_err(|e| anyhow!("请求 GPU 设备失败: {e}"))?;

        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| anyhow!("当前 GPU 不支持该窗口 surface"))?;
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&device, &config);
        if debug {
            eprintln!("BOOT gpu ready +{:?}", step.elapsed());
        }

        Self::assemble(
            device,
            queue,
            config,
            Some(surface),
            ascii_font,
            cjk_rx,
            width,
            height,
            debug,
            step,
        )
    }

    /// 无窗口离屏渲染：创建 headless device，不依赖 winit Surface。
    pub async fn new_headless(width: u32, height: u32) -> Result<Self> {
        let step = std::time::Instant::now();
        let debug = std::env::var_os("MYNOVA_DEBUG_START").is_some();
        let ascii_font = load_ascii_font()?;
        let (cjk_tx, cjk_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = cjk_tx.send(load_cjk_font());
        });
        let width = width.max(1);
        let height = height.max(1);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| anyhow!("找不到可用的 headless GPU 适配器"))?;
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("MyNova Headless Device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .map_err(|e| anyhow!("请求 headless GPU 设备失败: {e}"))?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: Vec::new(),
            desired_maximum_frame_latency: 2,
        };
        Self::assemble(
            device,
            queue,
            config,
            None,
            ascii_font,
            cjk_rx,
            width,
            height,
            debug,
            step,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        device: wgpu::Device,
        queue: wgpu::Queue,
        config: wgpu::SurfaceConfiguration,
        surface: Option<wgpu::Surface<'static>>,
        ascii_font: Font,
        cjk_rx: std::sync::mpsc::Receiver<Option<Font>>,
        width: u32,
        height: u32,
        debug: bool,
        step: std::time::Instant,
    ) -> Result<Self> {
        let font = ascii_font;
        if debug {
            eprintln!("BOOT fonts loaded +{:?}", step.elapsed());
        }

        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Glyph Atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Glyph Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Glyph Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glyph Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Text Shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Text Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Text Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // 图片管线：RGBA 纹理，与文本共用 bind group layout（texture + sampler）。
        let image_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Image Shader"),
            source: wgpu::ShaderSource::Wgsl(IMAGE_SHADER.into()),
        });
        let image_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Image Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let image_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Image Pipeline"),
            layout: Some(&image_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &image_shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ImageVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &image_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // 左上角 2×2 的纯白像素，供所有矩形（背景/选区/光标/状态栏）采样。
        let mut atlas_pixels = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];
        for y in 0..2 {
            for x in 0..2 {
                let idx = ((y * ATLAS_SIZE + x) * 4) as usize;
                atlas_pixels[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }

        if debug {
            eprintln!("BOOT pipeline ready +{:?}", step.elapsed());
        }
        let image_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Panel Image Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            surface,
            device,
            queue,
            config,
            clip_right: f32::MAX,
            body_range: (0, 0),
            last_vertices: 0,
            pipeline,
            bind_group,
            image_pipeline,
            image_layout: bind_group_layout,
            image_sampler,
            image_texture: None,
            image_bind_group: None,
            image_key: 0,
            image_draw: None,
            atlas,
            atlas_pixels,
            next_x: 4,
            next_y: 0,
            row_height: 0,
            glyphs: HashMap::new(),
            white_uv: [1.0 / ATLAS_SIZE as f32, 1.0 / ATLAS_SIZE as f32],
            font,
            fallback: None,
            fallback_loaded: false,
            cjk_font: None,
            cjk_rx: Some(cjk_rx),
            size: PhysicalSize::new(width, height),
        })
    }

    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width == 0 || new_size.height == 0 {
            return;
        }
        if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
            eprintln!("RESIZE {:?}", new_size);
        }
        self.size = new_size;
        self.config.width = new_size.width;
        self.config.height = new_size.height;
        if let Some(surface) = &self.surface {
            surface.configure(&self.device, &self.config);
        }
    }

    pub fn size(&self) -> PhysicalSize<u32> {
        self.size
    }

    /// 上一帧生成的顶点总数（长行压测/STATE 断言用）。
    pub fn last_vertex_count(&self) -> usize {
        self.last_vertices
    }

    /// 窗口里能放下的正文行数（已扣掉顶栏、状态栏与上下边距）。
    pub fn visible_lines(&self) -> usize {
        self.visible_lines_with(false)
    }

    /// 同上，但可额外扣掉底部输出面板。
    pub fn visible_lines_with(&self, bottom_panel: bool) -> usize {
        let panel = if bottom_panel { PANEL_H } else { 0.0 };
        let usable =
            (self.size.height as f32 - STATUS_H - EDITOR_TOP - 2.0 * PAD_TOP - panel).max(1.0);
        (usable / self.line_height(BODY_PX)).floor().max(1.0) as usize
    }

    /// 等待后台 CJK 字体加载（离屏快照首帧用；最多等 timeout）。
    pub fn wait_for_cjk(&mut self, timeout: std::time::Duration) {
        let deadline = std::time::Instant::now() + timeout;
        while self.cjk_font.is_none() && std::time::Instant::now() < deadline {
            self.poll_cjk_font();
            if self.cjk_rx.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.glyphs.clear();
    }

    /// 离屏渲染一帧，返回 RGBA8 像素（行优先、无 padding）。不依赖窗口/焦点。
    pub fn render_offscreen(
        &mut self,
        frame: &Frame,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        let width = width.max(1);
        let height = height.max(1);
        self.clip_right = frame.clip_right.unwrap_or(f32::MAX);
        self.poll_cjk_font();
        self.config.width = width;
        self.config.height = height;
        self.size = PhysicalSize::new(width, height);
        let vertices = self.build_vertices(frame);
        self.last_vertices = vertices.len();
        let (body_start, body_end) = self.body_range;
        let scissor = scissor_rect(self.clip_right, width, height);

        let mut image_buffer = None;
        if let Some((x0, y0, w, h)) = self.image_draw {
            if let Some(image) = &frame.panel_image {
                if image.width > 0 && image.height > 0 {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    image.width.hash(&mut hasher);
                    image.height.hash(&mut hasher);
                    image.pixels.hash(&mut hasher);
                    let key = hasher.finish();
                    if key != self.image_key || self.image_bind_group.is_none() {
                        let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
                        for pixel in &image.pixels {
                            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
                        }
                        let mips = build_image_mips(&image.pixels, image.width, image.height);
                        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("Panel Image"),
                            size: wgpu::Extent3d {
                                width: image.width,
                                height: image.height,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: mips.len() as u32,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        });
                        for (level, (level_w, level_h, rgba)) in mips.iter().enumerate() {
                            self.queue.write_texture(
                                wgpu::ImageCopyTexture {
                                    texture: &texture,
                                    mip_level: level as u32,
                                    origin: wgpu::Origin3d::ZERO,
                                    aspect: wgpu::TextureAspect::All,
                                },
                                rgba,
                                wgpu::ImageDataLayout {
                                    offset: 0,
                                    bytes_per_row: Some(level_w * 4),
                                    rows_per_image: Some(*level_h),
                                },
                                wgpu::Extent3d {
                                    width: *level_w,
                                    height: *level_h,
                                    depth_or_array_layers: 1,
                                },
                            );
                        }
                        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("Panel Image Bind Group"),
                            layout: &self.image_layout,
                            entries: &[
                                wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: wgpu::BindingResource::TextureView(&view),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 1,
                                    resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                                },
                            ],
                        });
                        self.image_texture = Some(texture);
                        self.image_bind_group = Some(bind_group);
                        self.image_key = key;
                    }
                    let wpx = width as f32;
                    let hpx = height as f32;
                    let clip = |x: f32, y: f32| [x / wpx * 2.0 - 1.0, 1.0 - y / hpx * 2.0];
                    let vertices = [
                        ImageVertex { position: clip(x0, y0), uv: [0.0, 0.0] },
                        ImageVertex { position: clip(x0 + w, y0), uv: [1.0, 0.0] },
                        ImageVertex { position: clip(x0 + w, y0 + h), uv: [1.0, 1.0] },
                        ImageVertex { position: clip(x0, y0), uv: [0.0, 0.0] },
                        ImageVertex { position: clip(x0 + w, y0 + h), uv: [1.0, 1.0] },
                        ImageVertex { position: clip(x0, y0 + h), uv: [0.0, 1.0] },
                    ];
                    let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Panel Image Vertex Buffer"),
                        size: (vertices.len() * std::mem::size_of::<ImageVertex>()) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    self.queue
                        .write_buffer(&buffer, 0, bytemuck::cast_slice(&vertices));
                    image_buffer = Some(buffer);
                }
            }
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Offscreen Frame"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Offscreen Encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Offscreen Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear_color(frame.bg)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            if !vertices.is_empty() {
                let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Offscreen Vertex Buffer"),
                    size: (vertices.len() * std::mem::size_of::<Vertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.queue
                    .write_buffer(&buffer, 0, bytemuck::cast_slice(&vertices));
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                let total = vertices.len() as u32;
                let body_start = (body_start as u32).min(total);
                let body_end = (body_end as u32).min(total);
                if body_start > 0 {
                    pass.draw(0..body_start, 0..1);
                }
                if body_end > body_start {
                    if let Some((x, y, w, h)) = scissor {
                        pass.set_scissor_rect(x, y, w, h);
                        pass.draw(body_start..body_end, 0..1);
                        pass.set_scissor_rect(0, 0, width, height);
                    } else {
                        pass.draw(body_start..body_end, 0..1);
                    }
                }
                if total > body_end {
                    pass.draw(body_end..total, 0..1);
                }
            }
            if let (Some(buffer), Some(bind_group)) =
                (image_buffer.as_ref(), self.image_bind_group.as_ref())
            {
                pass.set_pipeline(&self.image_pipeline);
                pass.set_bind_group(0, bind_group, &[]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..6, 0..1);
            }
        }
        let unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Offscreen Readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let slice = readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        receiver
            .recv()
            .map_err(|_| anyhow!("离屏 readback 回调丢失"))?
            .map_err(|err| anyhow!("离屏 readback 失败: {err}"))?;
        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            rgba.extend_from_slice(&mapped[start..start + unpadded as usize]);
        }
        drop(mapped);
        readback.unmap();
        Ok(rgba)
    }

    pub fn render(&mut self, frame: &Frame) -> Result<()> {        self.clip_right = frame.clip_right.unwrap_or(f32::MAX);
        self.poll_cjk_font();
        if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
            eprintln!(
                "RENDER {}x{} lines={} status_y={:.0}",
                self.config.width,
                self.config.height,
                frame.lines.len(),
                self.config.height as f32 - STATUS_H
            );
        }
        let vertices = self.build_vertices(frame);
        self.last_vertices = vertices.len();
        let (body_start, body_end) = self.body_range;
        let scissor = scissor_rect(self.clip_right, self.config.width, self.config.height);
        if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
            eprintln!(
                "SCISSOR body={}..{} clip={:.0} width={} height={} applied={}",
                body_start,
                body_end,
                self.clip_right,
                self.config.width,
                self.config.height,
                scissor.is_some()
            );
        }

        let mut image_buffer = None;
        if let Some((x0, y0, w, h)) = self.image_draw {
            if let Some(image) = &frame.panel_image {
                if image.width > 0 && image.height > 0 {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    image.width.hash(&mut hasher);
                    image.height.hash(&mut hasher);
                    image.pixels.hash(&mut hasher);
                    let key = hasher.finish();
                    if key != self.image_key || self.image_bind_group.is_none() {
                        let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
                        for pixel in &image.pixels {
                            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
                        }
                        let mips = build_image_mips(&image.pixels, image.width, image.height);
                        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("Panel Image"),
                            size: wgpu::Extent3d {
                                width: image.width,
                                height: image.height,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: mips.len() as u32,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        });
                        for (level, (level_w, level_h, rgba)) in mips.iter().enumerate() {
                            self.queue.write_texture(
                                wgpu::ImageCopyTexture {
                                    texture: &texture,
                                    mip_level: level as u32,
                                    origin: wgpu::Origin3d::ZERO,
                                    aspect: wgpu::TextureAspect::All,
                                },
                                rgba,
                                wgpu::ImageDataLayout {
                                    offset: 0,
                                    bytes_per_row: Some(level_w * 4),
                                    rows_per_image: Some(*level_h),
                                },
                                wgpu::Extent3d {
                                    width: *level_w,
                                    height: *level_h,
                                    depth_or_array_layers: 1,
                                },
                            );
                        }
                        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("Panel Image Bind Group"),
                            layout: &self.image_layout,
                            entries: &[
                                wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: wgpu::BindingResource::TextureView(&view),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 1,
                                    resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                                },
                            ],
                        });
                        self.image_texture = Some(texture);
                        self.image_bind_group = Some(bind_group);
                        self.image_key = key;
                    }
                    let wpx = self.config.width as f32;
                    let hpx = self.config.height as f32;
                    let clip = |x: f32, y: f32| [x / wpx * 2.0 - 1.0, 1.0 - y / hpx * 2.0];
                    let vertices = [
                        ImageVertex { position: clip(x0, y0), uv: [0.0, 0.0] },
                        ImageVertex { position: clip(x0 + w, y0), uv: [1.0, 0.0] },
                        ImageVertex { position: clip(x0 + w, y0 + h), uv: [1.0, 1.0] },
                        ImageVertex { position: clip(x0, y0), uv: [0.0, 0.0] },
                        ImageVertex { position: clip(x0 + w, y0 + h), uv: [1.0, 1.0] },
                        ImageVertex { position: clip(x0, y0 + h), uv: [0.0, 1.0] },
                    ];
                    let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Panel Image Vertex Buffer"),
                        size: (vertices.len() * std::mem::size_of::<ImageVertex>()) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    self.queue
                        .write_buffer(&buffer, 0, bytemuck::cast_slice(&vertices));
                    image_buffer = Some(buffer);
                }
            }
        }

        let Some(surface) = self.surface.as_ref() else {
            return Err(anyhow!("headless 渲染器没有窗口 surface"));
        };
        let surface_texture = match surface.get_current_texture() {
            Ok(texture) => texture,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                surface.configure(&self.device, &self.config);
                surface
                    .get_current_texture()
                    .context("重新获取 surface 纹理失败")?
            }
            Err(err) => return Err(anyhow!("获取 surface 纹理失败: {err}")),
        };

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Frame Encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Frame Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear_color(frame.bg)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            if !vertices.is_empty() {
                let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Frame Vertex Buffer"),
                    size: (vertices.len() * std::mem::size_of::<Vertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.queue
                    .write_buffer(&buffer, 0, bytemuck::cast_slice(&vertices));

                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                let total = vertices.len() as u32;
                let body_start = (body_start as u32).min(total);
                let body_end = (body_end as u32).min(total);
                // 1) 正文之前：顶栏/菜单/活动栏/侧栏/行号槽底色（不裁）
                if body_start > 0 {
                    pass.draw(0..body_start, 0..1);
                }
                // 2) 正文层：只在这一段设 scissor，右边界裁在右侧面板/图标栏之前
                if body_end > body_start {
                    if let Some((x, y, w, h)) = scissor {
                        pass.set_scissor_rect(x, y, w, h);
                        pass.draw(body_start..body_end, 0..1);
                        pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                    } else {
                        pass.draw(body_start..body_end, 0..1);
                    }
                }
                // 3) 正文之后：滚动条/底面板/终端/状态栏/模态/菜单/补全（不裁）
                if total > body_end {
                    pass.draw(body_end..total, 0..1);
                }
                if let (Some(buffer), Some(bind_group)) =
                    (image_buffer.as_ref(), self.image_bind_group.as_ref())
                {
                    pass.set_pipeline(&self.image_pipeline);
                    pass.set_bind_group(0, bind_group, &[]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, 0..1);
                }
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        surface_texture.present();
        Ok(())
    }

    // ── 排版 ────────────────────────────────────────────────────

    fn line_height(&self, px: u32) -> f32 {
        self.font
            .horizontal_line_metrics(px as f32)
            .map(|m| m.new_line_size)
            .unwrap_or(px as f32 * 1.25)
    }

    fn ascent(&self, px: u32) -> f32 {
        self.font
            .horizontal_line_metrics(px as f32)
            .map(|m| m.ascent)
            .unwrap_or(px as f32 * 0.8)
    }

    fn poll_cjk_font(&mut self) {
        let Some(rx) = &self.cjk_rx else { return };
        match rx.try_recv() {
            Ok(Some(font)) => {
                self.cjk_font = Some(font);
                self.cjk_rx = None;
                self.glyphs.clear();
                if std::env::var_os("MYNOVA_DEBUG_START").is_some() {
                    eprintln!("BOOT cjk font ready");
                }
            }
            Ok(None) => self.cjk_rx = None,
            Err(_) => {}
        }
    }

    fn glyph(&mut self, original: char, px: u32) -> Option<Glyph> {
        self.poll_cjk_font();
        let mut ch = original;
        if !ch.is_ascii() {
            let cjk_has = self
                .cjk_font
                .as_ref()
                .map(|f| f.lookup_glyph_index(ch) != 0)
                .unwrap_or(false);
            if !cjk_has && self.font.lookup_glyph_index(ch) == 0 {
                if let Some(mapped) = fallback_punctuation(ch) {
                    ch = mapped;
                }
            }
        }
        let key = (ch, px as u8);
        if let Some(glyph) = self.glyphs.get(&key) {
            return Some(*glyph);
        }

        if self.fallback.is_none() && !self.fallback_loaded {
            self.fallback_loaded = true;
            self.fallback = load_fallback_font();
        }
        let use_cjk = !ch.is_ascii()
            && self
                .cjk_font
                .as_ref()
                .map(|f| f.lookup_glyph_index(ch) != 0)
                .unwrap_or(false);
        let (metrics, bitmap) = if use_cjk {
            self.cjk_font.as_ref().unwrap().rasterize(ch, px as f32)
        } else if self.font.lookup_glyph_index(ch) == 0 {
            match &self.fallback {
                Some(fallback) => fallback.rasterize(ch, px as f32),
                None => self.font.rasterize(ch, px as f32),
            }
        } else {
            self.font.rasterize(ch, px as f32)
        };
        let mut glyph = Glyph {
            x: 0,
            y: 0,
            w: metrics.width as u32,
            h: metrics.height as u32,
            advance: metrics.advance_width,
            xmin: metrics.xmin,
            ymin: metrics.ymin,
        };

        if glyph.w == 0 || glyph.h == 0 {
            self.glyphs.insert(key, glyph);
            return Some(glyph);
        }

        if self.next_x + glyph.w + 1 > ATLAS_SIZE {
            self.next_x = 0;
            self.next_y += self.row_height + 1;
            self.row_height = 0;
        }
        if self.next_y + glyph.h + 1 > ATLAS_SIZE {
            // 图集满：清空后重新排版（LRU 的简化版），保证新字还能画出来
            self.atlas_pixels.fill(0);
            self.glyphs.clear();
            self.next_x = 4;
            self.next_y = 0;
            self.row_height = 0;
            self.upload_atlas();
        }

        let (gx, gy) = (self.next_x, self.next_y);
        for row in 0..glyph.h {
            for col in 0..glyph.w {
                let coverage = bitmap[(row * glyph.w + col) as usize];
                let idx = (((gy + row) * ATLAS_SIZE + gx + col) * 4) as usize;
                self.atlas_pixels[idx] = coverage;
                self.atlas_pixels[idx + 1] = coverage;
                self.atlas_pixels[idx + 2] = coverage;
                self.atlas_pixels[idx + 3] = coverage;
            }
        }

        self.upload_atlas();

        glyph.x = gx;
        glyph.y = gy;
        self.next_x += glyph.w + 1;
        self.row_height = self.row_height.max(glyph.h);
        self.glyphs.insert(key, glyph);
        Some(glyph)
    }

    fn upload_atlas(&mut self) {
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.atlas,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.atlas_pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE * 4),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
        );
    }

    fn x_at_col(&mut self, line: &LineItem, text_x: f32, col: usize) -> f32 {
        let mut x = text_x;
        let mut walked = 0usize;
        'walk: for span in &line.spans {
            for ch in span.text.chars() {
                if walked >= col {
                    break 'walk;
                }
                x += self.advance_of(ch, BODY_PX);
                walked += 1;
            }
        }
        x
    }

    fn advance_of(&mut self, ch: char, px: u32) -> f32 {
        if ch == '\t' {
            self.glyph(' ', px).map(|g| g.advance).unwrap_or(px as f32 * 0.3) * TAB_SPACES
        } else {
            self.glyph(ch, px)
                .map(|g| g.advance)
                .unwrap_or(px as f32 * 0.6)
        }
    }

    pub fn text_width(&mut self, text: &str, px: u32) -> f32 {
        text.chars().map(|ch| self.advance_of(ch, px)).sum()
    }

    /// 文本宽度（正文字号），用于横向滚动与补全定位。
    pub fn measure_text(&mut self, text: &str) -> f32 {
        self.text_width(text, BODY_PX)
    }

    /// 正文字体行高（鼠标命中和光标定位共用）。
    pub fn body_line_height(&self) -> f32 {
        self.line_height(BODY_PX)
    }

    /// 行号槽宽度：正文绘制、光标定位、鼠标命中共用同一公式。
    /// 额外预留 `FOLD_MARK_W` 给折叠标记，避免标记压到行号。
    fn gutter_width(&mut self, total_lines: usize) -> f32 {
        let space = self
            .glyph(' ', BODY_PX)
            .map(|glyph| glyph.advance)
            .unwrap_or(BODY_PX as f32 * 0.3);
        let digits = total_lines.max(1).to_string().len().max(2);
        GUTTER_PAD * 2.0 + FOLD_MARK_W + digits as f32 * space
    }

    /// 行号槽内折叠标记的横向范围（左, 右）；GUI 点击命中测试共用。
    pub fn fold_marker_bounds(&self, sidebar_width: f32) -> (f32, f32) {
        fold_marker_bounds_at(sidebar_width)
    }

    /// 正文文本区左上角 x 坐标（含侧栏、行号槽）。
    pub fn text_origin_x(&mut self, sidebar_width: f32, total_lines: usize) -> f32 {
        let gutter_w = self.gutter_width(total_lines);
        ACTIVITY_W + sidebar_width.max(0.0) + gutter_w + PAD_X
    }

    /// 正文字体下一个字符的步进（用于把鼠标 x 换算成列号）。
    pub fn char_advance(&mut self, ch: char) -> f32 {
        self.advance_of(ch, BODY_PX)
    }

    /// 按像素宽度截断，避免标签文字画到下一条标签上。
    fn fit_text(&mut self, text: &str, px: u32, max_width: f32) -> String {
        let mut out = String::new();
        let mut width = 0.0;
        for ch in text.chars() {
            let advance = self.advance_of(ch, px);
            if width + advance > max_width {
                break;
            }
            out.push(ch);
            width += advance;
        }
        out
    }

    /// 光标在屏幕上的位置（用于补全浮层定位）。返回 (x, 行底 y)。
    pub fn caret_point(
        &mut self,
        line_text: &str,
        col: usize,
        row_in_view: usize,
        total_lines: usize,
        sidebar_width: f32,
        scroll_x: f32,
    ) -> (f32, f32) {
        let gutter_w = self.gutter_width(total_lines);
        let sidebar_w = sidebar_width.max(0.0);
        let prefix: String = line_text.chars().take(col).collect();
        let x = ACTIVITY_W + sidebar_w + gutter_w + PAD_X + self.text_width(&prefix, BODY_PX) - scroll_x;
        let line_h = self.line_height(BODY_PX);
        let y = EDITOR_TOP + PAD_TOP + row_in_view as f32 * line_h + line_h;
        (x, y)
    }

    fn build_vertices(&mut self, frame: &Frame) -> Vec<Vertex> {
        self.image_draw = None;
        let width = self.config.width as f32;
        let height = self.config.height as f32;
        let panel_h = if frame.panel.is_some() || frame.side_diff.is_some() || frame.terminal.is_some() {
            PANEL_H
        } else {
            0.0
        };
        let content_bottom = (height - STATUS_H - panel_h).max(1.0);
        let line_h = self.line_height(BODY_PX);
        let ascent = self.ascent(BODY_PX);
        let gutter_w = self.gutter_width(frame.total_lines);
        let sidebar_w = if frame.sidebar.is_some() {
            frame.sidebar_width
        } else {
            0.0
        };
        let right_total = (if frame.right_panel.is_some() { RIGHT_W } else { 0.0 })
            + (if frame.right_rail.is_some() { RAIL_W } else { 0.0 });
        let (sidebar_x, editor_left, _editor_right) = layout_columns(
            width,
            sidebar_w,
            frame.sidebar.is_some(),
            frame.sidebar_right,
            right_total,
        );
        let gutter_x = editor_left;
        let text_left = editor_left + gutter_w + 1.0;
        let text_x = editor_left + gutter_w + PAD_X - frame.scroll_x.max(0.0);

        let mut vertices = Vec::new();

        // 顶栏：有标签时画标签页；否则画 top_bar（路径或查找栏）
        self.push_rect(
            0.0,
            0.0,
            width,
            TOP_H,
            self.color(frame.top_bar_bg, 1.0),
            &mut vertices,
        );
        let top_baseline = TOP_H / 2.0 + self.ascent(SMALL_PX) / 2.0;
        if frame.tabs.is_empty() {
            self.push_text(
                &frame.top_bar,
                10.0,
                top_baseline,
                SMALL_PX,
                self.color(frame.top_bar_fg, 1.0),
                &mut vertices,
            );
        } else {
            let mut x = TAB_X;
            for (index, title) in frame.tabs.iter().enumerate() {
                if x + TAB_W > width {
                    break;
                }
                let is_active = frame.active_tab == Some(index);
                if is_active {
                    self.push_rect(
                        x,
                        3.0,
                        TAB_W - 2.0,
                        TOP_H - 6.0,
                        self.color(frame.tab_active_bg, 1.0),
                        &mut vertices,
                    );
                }
                let label = self.fit_text(title, SMALL_PX, TAB_W - 20.0);
                let color = if is_active {
                    self.color(frame.top_bar_fg, 1.0)
                } else {
                    self.color(dim(frame.top_bar_fg), 1.0)
                };
                self.push_text(
                    &label,
                    x + 10.0,
                    top_baseline,
                    SMALL_PX,
                    color,
                    &mut vertices,
                );
                // 标签右侧的关闭按钮（点击区在 gui.rs 里按同样的几何判定）。
                self.push_text(
                    "×",
                    x + TAB_W - 16.0,
                    top_baseline,
                    SMALL_PX,
                    self.color(dim(frame.top_bar_fg), 0.9),
                    &mut vertices,
                );
                x += TAB_W;
            }
        }

        if let Some(menu) = &frame.menu_bar {
            let rects = menu_label_rects(&menu.items, width);
            for (index, (x, w)) in rects.iter().enumerate() {
                if menu.active == Some(index) {
                    self.push_rect(
                        *x,
                        0.0,
                        *w,
                        TOP_H,
                        self.color(frame.tab_active_bg, 1.0),
                        &mut vertices,
                    );
                }
                self.push_text(
                    &menu.items[index],
                    *x + 7.0,
                    top_baseline,
                    SMALL_PX,
                    self.color(frame.top_bar_fg, 1.0),
                    &mut vertices,
                );
            }
        }

        if !frame.breadcrumbs.is_empty() {
            // 面包屑条：文件 > class > def，占 TOP_H..EDITOR_TOP
            self.push_rect(
                0.0,
                TOP_H,
                width,
                BREADCRUMB_H,
                self.color(frame.gutter_bg, 1.0),
                &mut vertices,
            );
            let baseline = TOP_H + BREADCRUMB_H / 2.0 + self.ascent(SMALL_PX) / 2.0;
            let mut x = editor_left + 10.0;
            for (index, segment) in frame.breadcrumbs.iter().enumerate() {
                if index > 0 {
                    let sep = "  >  ";
                    self.push_text(
                        sep,
                        x,
                        baseline,
                        SMALL_PX,
                        self.color(dim(frame.fg), 1.0),
                        &mut vertices,
                    );
                    x += self.text_width(sep, SMALL_PX);
                }
                let label = self.fit_text(segment, SMALL_PX, 260.0);
                self.push_text(
                    &label,
                    x,
                    baseline,
                    SMALL_PX,
                    self.color(frame.fg, 1.0),
                    &mut vertices,
                );
                x += self.text_width(&label, SMALL_PX);
            }
        }

        if let Some(bar) = &frame.activity_bar {
            self.push_rect(
                0.0,
                TOP_H,
                ACTIVITY_W,
                content_bottom - TOP_H,
                self.color(frame.top_bar_bg, 1.0),
                &mut vertices,
            );
            for (index, item) in bar.items.iter().enumerate() {
                let y = TOP_H + 14.0 + index as f32 * 40.0;
                if bar.active == Some(index) {
                    self.push_rect(
                        4.0,
                        y - 10.0,
                        ACTIVITY_W - 8.0,
                        32.0,
                        self.color(frame.selection_bg, 0.5),
                        &mut vertices,
                    );
                }
                self.push_text(
                    item,
                    14.0,
                    y + self.ascent(SMALL_PX) / 2.0,
                    SMALL_PX,
                    self.color(frame.top_bar_fg, 1.0),
                    &mut vertices,
                );
            }
        }

        // 侧栏（文件树/搜索结果）
        if let Some(sidebar) = &frame.sidebar {
            self.push_rect(
                sidebar_x,
                TOP_H,
                sidebar_w,
                content_bottom - TOP_H,
                self.color(sidebar.bg, 1.0),
                &mut vertices,
            );
            let title = self.fit_text(&sidebar.title, SMALL_PX, sidebar_w - 16.0);
            let title_baseline = TOP_H + SIDEBAR_TITLE_H / 2.0 + self.ascent(SMALL_PX) / 2.0;
            self.push_text(
                &title,
                sidebar_x + 10.0,
                title_baseline,
                SMALL_PX,
                self.color(sidebar.fg, 1.0),
                &mut vertices,
            );

            let max_rows = ((content_bottom - SIDEBAR_ROWS_TOP) / TREE_ROW_H)
                .floor()
                .max(0.0) as usize;
            for (index, row) in sidebar.rows.iter().enumerate().take(max_rows) {
                let y = SIDEBAR_ROWS_TOP + index as f32 * TREE_ROW_H;
                if sidebar.selected == Some(index) {
                    self.push_rect(
                        sidebar_x,
                        y,
                        sidebar_w - 1.0,
                        TREE_ROW_H,
                        self.color(sidebar.selected_bg, 0.5),
                        &mut vertices,
                    );
                }
                let indent = 10.0 + row.depth as f32 * 12.0;
                let label = self.fit_text(&row.label, SMALL_PX, sidebar_w - indent - 10.0);
                let baseline = y + TREE_ROW_H / 2.0 + self.ascent(SMALL_PX) / 2.0;
                self.push_text(
                    &label,
                    sidebar_x + indent,
                    baseline,
                    SMALL_PX,
                    self.color(sidebar.fg, 1.0),
                    &mut vertices,
                );
            }

            // 与编辑区之间的分隔线
            let divider_x = if frame.sidebar_right {
                sidebar_x
            } else {
                sidebar_x + sidebar_w - 1.0
            };
            self.push_rect(
                divider_x,
                TOP_H,
                1.0,
                content_bottom - TOP_H,
                self.color(dim(sidebar.fg), 1.0),
                &mut vertices,
            );
        }

        // 行号槽底色
        self.push_rect(
            gutter_x,
            EDITOR_TOP,
            gutter_w,
            content_bottom - EDITOR_TOP,
            self.color(frame.gutter_bg, 1.0),
            &mut vertices,
        );

        let gutter_fg = self.color(dim(frame.fg), 1.0);

        // 正文层从这里开始：渲染时只对这一区间设 scissor（真正的 GPU 裁剪）。
        self.body_range.0 = vertices.len();

        for (row, line) in frame.lines.iter().enumerate() {
            let y_top = EDITOR_TOP + PAD_TOP + row as f32 * line_h;
            if y_top + line_h > content_bottom + 1.0 {
                break;
            }
            let baseline = y_top + ascent;
            let char_count = line.char_count();

            let cursor_here = frame
                .cursor
                .map(|cur| cur >= line.start_char && cur <= line.start_char + char_count)
                .unwrap_or(false)
                || frame
                    .extra_cursors
                    .iter()
                    .any(|cur| *cur >= line.start_char && *cur <= line.start_char + char_count);

            if cursor_here {
                self.push_rect(
                    gutter_x + gutter_w,
                    y_top,
                    width - gutter_x - gutter_w,
                    line_h,
                    self.color(frame.line_highlight, 0.6),
                    &mut vertices,
                );
            }

            // 调试暂停行：淡黄底，和当前行高亮叠加也能看出来。
            if frame.debug_line == Some(line.number) {
                self.push_rect(
                    gutter_x + gutter_w,
                    y_top,
                    width - gutter_x - gutter_w,
                    line_h,
                    self.color([230, 200, 80], 0.22),
                    &mut vertices,
                );
            }

            // 断点行：行号槽整行淡红底（画在行号下面，不挡数字）。
            if frame.breakpoints.contains(&line.number) {
                self.push_rect(
                    gutter_x,
                    y_top,
                    gutter_w,
                    line_h,
                    self.color([200, 70, 70], 0.45),
                    &mut vertices,
                );
            }

            // 行号，右对齐
            let number = line.number.to_string();
            let number_width = self.text_width(&number, BODY_PX);
            self.push_text(
                &number,
                gutter_x + gutter_w - GUTTER_PAD - number_width,
                baseline,
                BODY_PX,
                gutter_fg,
                &mut vertices,
            );

            // 折叠标记：可折叠块的起始行画 `-`，已折叠画 `+`。
            // 用 ASCII 字形（字体一定包含），位置在行号槽左侧预留区里居中。
            if frame.fold_starts.contains(&line.number) {
                let marker = if frame.folded_starts.contains(&line.number) {
                    "+"
                } else {
                    "-"
                };
                let (mark_left, _) = self.fold_marker_bounds(sidebar_w);
                let mark_baseline =
                    y_top + line_h / 2.0 + self.ascent(SMALL_PX) / 2.0 - 1.0;
                self.push_text(
                    marker,
                    mark_left + 2.0,
                    mark_baseline,
                    SMALL_PX,
                    gutter_fg,
                    &mut vertices,
                );
            }

            // 选区底色 + 文本
            let mut pen_x = text_x;
            let mut char_index = line.start_char;
            for span in &line.spans {
                let span_color = self.color(span.color, 1.0);
                for ch in span.text.chars() {
                    let advance = self.advance_of(ch, BODY_PX);
                    if !frame.matches.is_empty()
                        && frame
                            .matches
                            .iter()
                            .any(|(start, end)| char_index >= *start && char_index < *end)
                    {
                        let clip_start = pen_x.max(text_left);
                        let clip_end = (pen_x + advance.max(1.0)).min(width);
                        if clip_end > clip_start {
                            self.push_rect(
                                clip_start,
                                y_top + 1.0,
                                clip_end - clip_start,
                                line_h - 2.0,
                                self.color(frame.match_bg, 0.35),
                                &mut vertices,
                            );
                        }
                    }
                    if let Some((start, end)) = frame.selection {
                        if char_index >= start && char_index < end {
                            let clip_start = pen_x.max(text_left);
                            let clip_end = (pen_x + advance.max(1.0)).min(width);
                            if clip_end > clip_start {
                                self.push_rect(
                                    clip_start,
                                    y_top + 1.0,
                                    clip_end - clip_start,
                                    line_h - 2.0,
                                    self.color(frame.selection_bg, 0.4),
                                    &mut vertices,
                                );
                            }
                        }
                    }
                    if ch != '\t' && ch != '\r' {
                        if let Some(glyph) = self.glyph(ch, BODY_PX) {
                            if glyph.w > 0 && glyph.h > 0 {
                                let x0 = pen_x + glyph.xmin as f32;
                                let x1 = x0 + glyph.w as f32;
                                if x1 > text_left && x0 < width {
                                    let y0 = baseline - (glyph.ymin as f32 + glyph.h as f32);
                                    self.push_glyph_quad(
                                        x0,
                                        y0,
                                        glyph.w as f32,
                                        glyph.h as f32,
                                        glyph,
                                        span_color,
                                        &mut vertices,
                                    );
                                }
                            }
                        }
                    }
                    pen_x += advance;
                    char_index += 1;
                }
            }

            if let Some(hint) = &line.hint {
                let hint_text = self.fit_text(hint, SMALL_PX, 160.0);
                let hint_x = (pen_x + 12.0).min(width - 8.0);
                self.push_text(
                    &hint_text,
                    hint_x,
                    baseline,
                    SMALL_PX,
                    self.color(dim(frame.fg), 0.9),
                    &mut vertices,
                );
            }

            for (sel_start, sel_end) in &frame.extra_selections {
                if *sel_end <= line.start_char || *sel_start >= line.start_char + char_count {
                    continue;
                }
                let c0 = sel_start.saturating_sub(line.start_char).min(char_count);
                let c1 = sel_end.saturating_sub(line.start_char).min(char_count);
                if c1 <= c0 {
                    continue;
                }
                let x0 = self.x_at_col(line, text_x, c0);
                let x1 = self.x_at_col(line, text_x, c1);
                let left = x0.max(text_left);
                let right = x1.min(width);
                if right > left {
                    self.push_rect(
                        left,
                        y_top,
                        right - left,
                        line_h,
                        self.color(frame.selection_bg, 0.35),
                        &mut vertices,
                    );
                }
            }

            // 光标准星
            if let Some(cur) = frame.cursor {
                // `cursor_here` 对"本行有任意光标"为真（主光标或额外光标），
                // 但主光标可能根本不在本行：多光标时 cur < line.start_char，
                // 直接相减会下溢并 panic（E2E multicursor 用例复现）。
                if cursor_here {
                    if let Some(col) = caret_col(cur, line.start_char, char_count) {
                        let mut x = text_x;
                        let mut walked = 0;
                        'walk: for span in &line.spans {
                            for ch in span.text.chars() {
                                if walked >= col {
                                    break 'walk;
                                }
                                x += self.advance_of(ch, BODY_PX);
                                walked += 1;
                            }
                        }
                        if x >= text_left && x <= width {
                            self.push_rect(
                                x,
                                y_top + 1.0,
                                2.0,
                                line_h - 2.0,
                                self.color(frame.cursor_color, 0.95),
                                &mut vertices,
                            );
                        }
                        if let Some(preedit) = &frame.preedit {
                            // IME 预编辑画在光标处（半透明底 + 下划线），不只挂在状态栏。
                            let preedit_width = self.text_width(preedit, BODY_PX).max(6.0);
                            let preedit_x = x + 2.0;
                            if preedit_x + preedit_width > text_left {
                                self.push_rect(
                                    preedit_x - 1.0,
                                    y_top + 2.0,
                                    preedit_width + 2.0,
                                    line_h - 4.0,
                                    self.color([70, 60, 110], 0.9),
                                    &mut vertices,
                                );
                                self.push_text(
                                    preedit,
                                    preedit_x,
                                    baseline,
                                    BODY_PX,
                                    self.color([240, 240, 255], 1.0),
                                    &mut vertices,
                                );
                                self.push_rect(
                                    preedit_x,
                                    baseline + 2.0,
                                    preedit_width,
                                    1.5,
                                    self.color(frame.cursor_color, 0.95),
                                    &mut vertices,
                                );
                            }
                        }
                    }
                }
            }
            for cur in frame.extra_cursors.iter().copied() {
                if cur < line.start_char || cur > line.start_char + char_count {
                    continue;
                }
                let col = cur - line.start_char;
                let mut x = text_x;
                let mut walked = 0;
                'walk_extra: for span in &line.spans {
                    for ch in span.text.chars() {
                        if walked >= col {
                            break 'walk_extra;
                        }
                        x += self.advance_of(ch, BODY_PX);
                        walked += 1;
                    }
                }
                if x >= text_left && x <= width {
                    self.push_rect(
                        x,
                        y_top + 1.0,
                        2.0,
                        line_h - 2.0,
                        self.color(frame.cursor_color, 0.6),
                        &mut vertices,
                    );
                }
            }
        }

        // 正文层结束：记录结束顶点，后续 UI（滚动条/面板/状态栏/菜单）不设 scissor。
        self.body_range.1 = vertices.len();

        // 水平滚动条（画在正文区底部）
        if let Some(bar) = &frame.h_scrollbar {
            let y = content_bottom - 8.0;
            self.push_rect(
                bar.track_x,
                y,
                bar.track_w,
                7.0,
                self.color([36, 36, 36], 1.0),
                &mut vertices,
            );
            self.push_rect(
                bar.thumb_x,
                y,
                bar.thumb_w.max(20.0),
                7.0,
                self.color([110, 110, 110], 1.0),
                &mut vertices,
            );
        }

        // 底部输出面板 / ANSI 终端
        if let Some(terminal) = &frame.terminal {
            let panel_top = content_bottom;
            if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
                eprintln!(
                    "TERM DRAW rows={} panel_top={:.0} cbottom={:.0} h={}",
                    terminal.rows.len(),
                    panel_top,
                    content_bottom,
                    height
                );
            }
            self.push_rect(
                0.0,
                panel_top,
                width,
                PANEL_H,
                self.color(terminal.bg, 1.0),
                &mut vertices,
            );
            self.push_rect(
                0.0,
                panel_top,
                width,
                1.0,
                self.color(dim(terminal.title_fg), 1.0),
                &mut vertices,
            );
            let title = self.fit_text(&terminal.title, SMALL_PX, width - 20.0);
            self.push_text(
                &title,
                10.0,
                panel_top + PANEL_TITLE_H / 2.0 + self.ascent(SMALL_PX) / 2.0,
                SMALL_PX,
                self.color(terminal.title_fg, 1.0),
                &mut vertices,
            );

            let max_rows = ((PANEL_H - PANEL_TITLE_H) / PANEL_LINE_H)
                .floor()
                .max(1.0) as usize;
            let caret_row = terminal.caret.map(|(row, _)| row).unwrap_or(0);
            let max_start = terminal.rows.len().saturating_sub(max_rows);
            let start = (caret_row + 1)
                .saturating_sub(max_rows)
                .min(max_start);
            if std::env::var_os("MYNOVA_DEBUG_RENDER").is_some() {
                let first = terminal
                    .rows
                    .get(start)
                    .map(|row| row.iter().map(|(t, _, _)| t.clone()).collect::<String>())
                    .unwrap_or_default();
                eprintln!(
                    "TERM TEXT title='{}' max_rows={} start={} first='{}'",
                    terminal.title, max_rows, start, first
                );
            }
            for (index, row) in terminal.rows[start..].iter().enumerate() {
                let y = panel_top + PANEL_TITLE_H + index as f32 * PANEL_LINE_H;
                let baseline = y + PANEL_LINE_H / 2.0 + self.ascent(PANEL_PX) / 2.0;
                let mut x = 10.0;
                let mut col = 0usize;
                let absolute_row = start + index;
                let caret_here = terminal
                    .caret
                    .map(|(row, _)| row == absolute_row)
                    .unwrap_or(false);
                for (text, color, bg) in row {
                    let span_width: f32 = text
                        .chars()
                        .map(|ch| self.advance_of(ch, PANEL_PX))
                        .sum();
                    if let Some(bg) = bg {
                        self.push_rect(
                            x,
                            y,
                            span_width,
                            PANEL_LINE_H,
                            self.color(*bg, 1.0),
                            &mut vertices,
                        );
                    }
                    if let Some(((r0, c0), (r1, c1))) = terminal.selection {
                        let _ = (r0, c0, r1, c1);
                    }
                    for ch in text.chars() {
                        let ch_width = self.advance_of(ch, PANEL_PX);
                        let selected = terminal
                            .selection
                            .map(|((r0, c0), (r1, c1))| {
                                let (row_here, col_here) = (index, col);
                                if r0 == r1 {
                                    row_here == r0 && col_here >= c0 && col_here <= c1
                                } else if row_here == r0 {
                                    col_here >= c0
                                } else if row_here == r1 {
                                    col_here <= c1
                                } else {
                                    row_here > r0 && row_here < r1
                                }
                            })
                            .unwrap_or(false);
                        if selected {
                            self.push_rect(
                                x,
                                y,
                                ch_width,
                                PANEL_LINE_H,
                                self.color(terminal.selection_color, 0.45),
                                &mut vertices,
                            );
                        }
                        if caret_here && terminal.caret.map(|(_, c)| c) == Some(col) {
                            self.push_rect(
                                x,
                                y + 2.0,
                                2.0,
                                PANEL_LINE_H - 4.0,
                                self.color(terminal.caret_color, 0.95),
                                &mut vertices,
                            );
                        }
                        if ch != ' ' {
                            self.push_text(
                                &ch.to_string(),
                                x,
                                baseline,
                                PANEL_PX,
                                self.color(*color, 1.0),
                                &mut vertices,
                            );
                        }
                        x += ch_width;
                        col += 1;
                    }
                }
                if caret_here && terminal.caret.map(|(_, c)| c) == Some(col) {
                    self.push_rect(
                        x,
                        y + 2.0,
                        2.0,
                        PANEL_LINE_H - 4.0,
                        self.color(terminal.caret_color, 0.95),
                        &mut vertices,
                    );
                }
            }
        } else if let Some(diff) = &frame.side_diff {
            let panel_top = content_bottom;
            self.push_rect(
                0.0,
                panel_top,
                width,
                PANEL_H,
                self.color(diff.bg, 1.0),
                &mut vertices,
            );
            self.push_rect(
                0.0,
                panel_top,
                width,
                1.0,
                self.color(diff.divider, 1.0),
                &mut vertices,
            );
            let title = self.fit_text(&diff.title, SMALL_PX, width - 20.0);
            self.push_text(
                &title,
                10.0,
                panel_top + PANEL_TITLE_H / 2.0 + self.ascent(SMALL_PX) / 2.0,
                SMALL_PX,
                self.color(diff.fg, 1.0),
                &mut vertices,
            );
            let half = width / 2.0;
            self.push_rect(
                half,
                panel_top + PANEL_TITLE_H,
                1.0,
                PANEL_H - PANEL_TITLE_H,
                self.color(diff.divider, 1.0),
                &mut vertices,
            );
            let visible = ((PANEL_H - PANEL_TITLE_H - 8.0) / PANEL_LINE_H)
                .floor()
                .max(1.0) as usize;
            let start = diff.scroll.min(diff.rows.len());
            for (index, row) in diff.rows[start..].iter().take(visible).enumerate() {
                let y = panel_top + PANEL_TITLE_H + index as f32 * PANEL_LINE_H;
                let baseline = y + PANEL_LINE_H / 2.0 + self.ascent(PANEL_PX) / 2.0;
                let left = self.fit_text(&row.left, PANEL_PX, half - 24.0);
                self.push_text(
                    &left,
                    10.0,
                    baseline,
                    PANEL_PX,
                    self.color(row.left_color, 1.0),
                    &mut vertices,
                );
                let right = self.fit_text(&row.right, PANEL_PX, half - 24.0);
                self.push_text(
                    &right,
                    half + 12.0,
                    baseline,
                    PANEL_PX,
                    self.color(row.right_color, 1.0),
                    &mut vertices,
                );
            }
        } else if let Some(panel) = &frame.panel {
            let panel_top = content_bottom;
            self.push_rect(
                0.0,
                panel_top,
                width,
                PANEL_H,
                self.color(panel.bg, 1.0),
                &mut vertices,
            );
            self.push_rect(
                0.0,
                panel_top,
                width,
                1.0,
                self.color(dim(panel.title_fg), 1.0),
                &mut vertices,
            );
            let title = self.fit_text(&panel.title, SMALL_PX, width - 20.0);
            self.push_text(
                &title,
                10.0,
                panel_top + PANEL_TITLE_H / 2.0 + self.ascent(SMALL_PX) / 2.0,
                SMALL_PX,
                self.color(panel.title_fg, 1.0),
                &mut vertices,
            );

            let content_h = (PANEL_H - PANEL_TITLE_H - 8.0).max(1.0);
            let mut text_area_h = content_h;
            if let Some(image) = &frame.panel_image {
                let count = (image.width as usize) * (image.height as usize);
                if image.width > 0 && image.height > 0 && image.pixels.len() >= count {
                    let avail_w = (width - 20.0).max(40.0);
                    let image_area_h = (content_h * 0.5).max(24.0);
                    let scale = (avail_w / image.width as f32)
                        .min(image_area_h / image.height as f32)
                        .max(1.0);
                    let image_w = image.width as f32 * scale;
                    let image_h = image.height as f32 * scale;
                    let x0 = ((width - image_w) / 2.0).max(10.0);
                    let y0 = panel_top + PANEL_TITLE_H + content_h - image_h;
                    self.image_draw = Some((x0, y0, image_w, image_h));
                    text_area_h = (content_h - image_h - 4.0).max(1.0);
                }
            }
            let text_lines = (text_area_h / PANEL_LINE_H).floor().max(1.0) as usize;
            let text_width = width - 20.0;
            let start = panel.lines.len().saturating_sub(text_lines);
            for (index, line) in panel.lines[start..].iter().enumerate() {
                let y = panel_top + PANEL_TITLE_H + index as f32 * PANEL_LINE_H;
                let baseline = y + PANEL_LINE_H / 2.0 + self.ascent(PANEL_PX) / 2.0;
                let text = self.fit_text(&line.text, PANEL_PX, text_width);
                self.push_text(
                    &text,
                    10.0,
                    baseline,
                    PANEL_PX,
                    self.color(line.color, 1.0),
                    &mut vertices,
                );
            }
        }

        // 状态栏（固定在窗口底部，不随面板上移）
        let status_y = height - STATUS_H;
        self.push_rect(
            0.0,
            status_y,
            width,
            STATUS_H,
            self.color(frame.status_bg, 1.0),
            &mut vertices,
        );
        let status_baseline = status_y + STATUS_H / 2.0 + self.ascent(SMALL_PX) / 2.0;
        self.push_text(
            &frame.status,
            10.0,
            status_baseline,
            SMALL_PX,
            self.color(frame.status_fg, 1.0),
            &mut vertices,
        );

        // 补全浮层（画在最上层）
        if let Some(popup) = &frame.completion {
            let rows = popup.items.len().min(10);
            if rows > 0 {
                let popup_w = 260.0;
                let row_h = 20.0;
                let pad = 4.0;
                let popup_h = rows as f32 * row_h + pad * 2.0;
                let x = popup
                    .x
                    .min(width - popup_w - 4.0)
                    .max(4.0);
                let mut y = popup.y;
                if y + popup_h > content_bottom {
                    y = (content_bottom - popup_h).max(TOP_H + 2.0);
                }
                self.push_rect(
                    x,
                    y,
                    popup_w,
                    popup_h,
                    self.color(popup.bg, 0.98),
                    &mut vertices,
                );
                self.push_rect(
                    x,
                    y,
                    popup_w,
                    1.0,
                    self.color(dim(popup.fg), 1.0),
                    &mut vertices,
                );
                for (index, item) in popup.items.iter().take(rows).enumerate() {
                    let row_y = y + pad + index as f32 * row_h;
                    if popup.selected == index {
                        self.push_rect(
                            x + 1.0,
                            row_y,
                            popup_w - 2.0,
                            row_h,
                            self.color(popup.selected_bg, 0.7),
                            &mut vertices,
                        );
                    }
                    let label = self.fit_text(item, SMALL_PX, popup_w - 16.0);
                    self.push_text(
                        &label,
                        x + 8.0,
                        row_y + row_h / 2.0 + self.ascent(SMALL_PX) / 2.0,
                        SMALL_PX,
                        self.color(popup.fg, 1.0),
                        &mut vertices,
                    );
                }
            }
        }

        // 右键菜单（画在补全之上）
        if let Some(menu) = &frame.context_menu {
            let menu_w = if menu.shortcuts.is_empty() { 140.0 } else { 210.0 };
            let row_h = 24.0;
            let pad = 3.0;
            let menu_h = menu.items.len() as f32 * row_h + pad * 2.0;
            let x = menu.x.min(width - menu_w - 4.0).max(4.0);
            let y = menu
                .y
                .min((content_bottom - menu_h).max(TOP_H + 2.0))
                .max(TOP_H + 2.0);
            self.push_rect(
                x,
                y,
                menu_w,
                menu_h,
                self.color(menu.bg, 0.99),
                &mut vertices,
            );
            self.push_rect(
                x,
                y,
                menu_w,
                1.0,
                self.color(dim(menu.fg), 1.0),
                &mut vertices,
            );
            for (index, item) in menu.items.iter().enumerate() {
                let row_y = y + pad + index as f32 * row_h;
                let disabled = menu.disabled.get(index).copied().unwrap_or(false);
                if menu.selected == index && !disabled {
                    self.push_rect(
                        x + 1.0,
                        row_y,
                        menu_w - 2.0,
                        row_h,
                        self.color(menu.selected_bg, 0.75),
                        &mut vertices,
                    );
                }
                self.push_text(
                    item,
                    x + 10.0,
                    row_y + row_h / 2.0 + self.ascent(SMALL_PX) / 2.0,
                    SMALL_PX,
                    self.color(if disabled { dim(dim(menu.fg)) } else { menu.fg }, 1.0),
                    &mut vertices,
                );
                if let Some(shortcut) = menu.shortcuts.get(index) {
                    if !shortcut.is_empty() {
                        let approx = shortcut.chars().count() as f32 * 8.0;
                        self.push_text(
                            shortcut,
                            x + menu_w - 10.0 - approx,
                            row_y + row_h / 2.0 + self.ascent(SMALL_PX) / 2.0,
                            SMALL_PX,
                            self.color(dim(menu.fg), 1.0),
                            &mut vertices,
                        );
                    }
                }
            }
        }

        if let Some(menu) = &frame.submenu {
            let menu_w = if menu.shortcuts.is_empty() { 140.0 } else { 210.0 };
            let row_h = 24.0;
            let pad = 3.0;
            let menu_h = menu.items.len() as f32 * row_h + pad * 2.0;
            let x = menu.x.min(width - menu_w - 4.0).max(4.0);
            let y = menu
                .y
                .min((content_bottom - menu_h).max(TOP_H + 2.0))
                .max(TOP_H + 2.0);
            self.push_rect(
                x,
                y,
                menu_w,
                menu_h,
                self.color(menu.bg, 0.99),
                &mut vertices,
            );
            self.push_rect(
                x,
                y,
                menu_w,
                1.0,
                self.color(dim(menu.fg), 1.0),
                &mut vertices,
            );
            for (index, item) in menu.items.iter().enumerate() {
                let row_y = y + pad + index as f32 * row_h;
                let disabled = menu.disabled.get(index).copied().unwrap_or(false);
                if menu.selected == index && !disabled {
                    self.push_rect(
                        x + 1.0,
                        row_y,
                        menu_w - 2.0,
                        row_h,
                        self.color(menu.selected_bg, 0.75),
                        &mut vertices,
                    );
                }
                self.push_text(
                    item,
                    x + 10.0,
                    row_y + row_h / 2.0 + self.ascent(SMALL_PX) / 2.0,
                    SMALL_PX,
                    self.color(if disabled { dim(dim(menu.fg)) } else { menu.fg }, 1.0),
                    &mut vertices,
                );
            }
        }

        if let Some(panel) = &frame.right_panel {
            let x = width - RAIL_W - RIGHT_W;
            self.push_rect(
                x,
                TOP_H,
                RIGHT_W,
                content_bottom - TOP_H,
                self.color(frame.gutter_bg, 1.0),
                &mut vertices,
            );
            self.push_text(
                &panel.title,
                x + 12.0,
                TOP_H + 22.0,
                SMALL_PX,
                self.color(frame.top_bar_fg, 1.0),
                &mut vertices,
            );
            self.push_text(
                "×",
                x + RIGHT_W - 22.0,
                TOP_H + 22.0,
                SMALL_PX,
                self.color(dim(frame.fg), 1.0),
                &mut vertices,
            );
            for (index, line) in panel.lines.iter().enumerate() {
                self.push_text(
                    line,
                    x + 12.0,
                    RIGHT_PANEL_LINES_TOP + index as f32 * RIGHT_PANEL_LINE_H,
                    SMALL_PX,
                    self.color(dim(frame.fg), 1.0),
                    &mut vertices,
                );
            }
        }

        if let Some(rail) = &frame.right_rail {
            let x = width - RAIL_W;
            self.push_rect(
                x,
                TOP_H,
                RAIL_W,
                content_bottom - TOP_H,
                self.color(frame.top_bar_bg, 1.0),
                &mut vertices,
            );
            for (index, item) in rail.items.iter().enumerate() {
                let y = TOP_H + 14.0 + index as f32 * 36.0;
                if rail.active == Some(index) {
                    self.push_rect(
                        x + 4.0,
                        y - 8.0,
                        RAIL_W - 8.0,
                        28.0,
                        self.color(frame.selection_bg, 0.5),
                        &mut vertices,
                    );
                }
                self.push_text(
                    item,
                    x + 11.0,
                    y + self.ascent(SMALL_PX) / 2.0,
                    SMALL_PX,
                    self.color(frame.top_bar_fg, 1.0),
                    &mut vertices,
                );
            }
        }

        if let Some(modal) = &frame.modal {
            // 背景压暗
            self.push_rect(
                0.0,
                0.0,
                width,
                height,
                self.color([0, 0, 0], 0.45),
                &mut vertices,
            );
            let geo = modal_geometry(width, height);
            let box_x = geo.box_x;
            let box_y = geo.box_y;
            let box_w = geo.box_w;
            let box_h = geo.box_h;
            self.push_rect(
                box_x,
                box_y,
                box_w,
                box_h,
                self.color(modal.bg, 1.0),
                &mut vertices,
            );
            self.push_rect(
                box_x,
                box_y,
                box_w,
                1.0,
                self.color(dim(modal.fg), 1.0),
                &mut vertices,
            );
            self.push_text(
                &modal.title,
                box_x + 16.0,
                box_y + 24.0,
                SMALL_PX,
                self.color(modal.fg, 1.0),
                &mut vertices,
            );
            self.push_text(
                &modal.message,
                box_x + 16.0,
                box_y + 58.0,
                SMALL_PX,
                self.color(dim(modal.fg), 1.0),
                &mut vertices,
            );
            let mut button_x = box_x + 16.0;
            for (index, label) in modal.buttons.iter().enumerate() {
                let (bx, by, bw, bh) = geo.button_rect(index);
                if modal.selected == index {
                    self.push_rect(
                        bx,
                        by,
                        bw,
                        bh,
                        self.color(modal.selected_bg, 0.8),
                        &mut vertices,
                    );
                } else {
                    self.push_rect(
                        bx,
                        by,
                        bw,
                        bh,
                        self.color(dim(modal.fg), 0.25),
                        &mut vertices,
                    );
                }
                self.push_text(
                    label,
                    bx + 16.0,
                    by + 20.0,
                    SMALL_PX,
                    self.color(modal.fg, 1.0),
                    &mut vertices,
                );
                button_x += bw + 16.0;
            }
            let _ = button_x;
        }

        if let Some(secondary) = &frame.terminal_secondary {
            let panel_top = content_bottom;
            let x = width / 2.0;
            let pane_w = width - x;
            self.push_rect(
                x,
                panel_top,
                pane_w,
                PANEL_H,
                self.color(secondary.bg, 1.0),
                &mut vertices,
            );
            self.push_rect(
                x,
                panel_top,
                1.0,
                PANEL_H,
                self.color(dim(secondary.title_fg), 1.0),
                &mut vertices,
            );
            let title = self.fit_text(&secondary.title, SMALL_PX, pane_w - 20.0);
            self.push_text(
                &title,
                x + 10.0,
                panel_top + PANEL_TITLE_H / 2.0 + self.ascent(SMALL_PX) / 2.0,
                SMALL_PX,
                self.color(secondary.title_fg, 1.0),
                &mut vertices,
            );
            let max_rows = ((PANEL_H - PANEL_TITLE_H) / PANEL_LINE_H)
                .floor()
                .max(1.0) as usize;
            let start = secondary.rows.len().saturating_sub(max_rows);
            for (row_index, row) in secondary.rows.iter().skip(start).enumerate() {
                let text: String = row.iter().map(|(text, _, _)| text.clone()).collect();
                let text = self.fit_text(&text, SMALL_PX, pane_w - 20.0);
                self.push_text(
                    &text,
                    x + 10.0,
                    panel_top + PANEL_TITLE_H + row_index as f32 * PANEL_LINE_H
                        + self.ascent(SMALL_PX),
                    SMALL_PX,
                    self.color(secondary.title_fg, 1.0),
                    &mut vertices,
                );
            }
        }

        if let Some(minimap) = &frame.minimap {
            let right = if self.clip_right.is_finite() {
                self.clip_right
            } else {
                width
            };
            let x = (right - 60.0).max(0.0);
            let y = EDITOR_TOP;
            let height = (content_bottom - y).max(1.0);
            if minimap.total > 0 {
                self.push_rect(
                    x,
                    y,
                    60.0,
                    height,
                    self.color(frame.gutter_bg, 0.92),
                    &mut vertices,
                );
                let row_h = (height / minimap.total as f32).max(1.0);
                for (index, color) in minimap.colors.iter().take(minimap.total).enumerate() {
                    let cy = y + index as f32 * row_h;
                    if cy + row_h > content_bottom {
                        break;
                    }
                    self.push_rect(
                        x + 4.0,
                        cy,
                        52.0,
                        row_h.max(1.0),
                        self.color(*color, 0.75),
                        &mut vertices,
                    );
                }
                let view_h = ((minimap.view_end.saturating_sub(minimap.view_start))
                    as f32
                    / minimap.total as f32
                    * height)
                    .max(8.0);
                let view_y = y
                    + (minimap.view_start as f32 / minimap.total as f32 * height)
                        .min(height - view_h);
                self.push_rect(
                    x,
                    view_y,
                    60.0,
                    view_h,
                    self.color(frame.selection_bg, 0.45),
                    &mut vertices,
                );
            }
        }

        if let Some(hover) = &frame.hover {
            let width_cap = 460.0;
            let line_h = 17.0;
            let box_h = hover.lines.len().max(1) as f32 * line_h + 10.0;
            let bx = hover.x.min(width - width_cap - 4.0).max(4.0);
            let by = (hover.y + 14.0)
                .min((content_bottom - box_h).max(TOP_H + 2.0))
                .max(TOP_H + 2.0);
            self.push_rect(
                bx,
                by,
                width_cap,
                box_h,
                self.color(frame.top_bar_bg, 0.97),
                &mut vertices,
            );
            self.push_rect(
                bx,
                by,
                width_cap,
                1.0,
                self.color(frame.selection_bg, 1.0),
                &mut vertices,
            );
            for (index, line) in hover.lines.iter().take(12).enumerate() {
                let text = self.fit_text(line, SMALL_PX, width_cap - 16.0);
                self.push_text(
                    &text,
                    bx + 8.0,
                    by + 6.0 + index as f32 * line_h + self.ascent(SMALL_PX),
                    SMALL_PX,
                    self.color(frame.fg, 1.0),
                    &mut vertices,
                );
            }
        }

        vertices
    }

    // ── 顶点绘制原语 ────────────────────────────────────────────

    fn push_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
        out: &mut Vec<Vertex>,
    ) {
        // 正文层不再做顶点期裁剪：矩形照常生成，由 `render()` 里正文段的
        // scissor 统一裁掉右边界（覆盖层不设 scissor）。
        let u = self.white_uv[0];
        let v = self.white_uv[1];
        self.push_quad(x, y, x + w, y + h, u, v, u, v, color, out);
    }

    fn push_glyph_quad(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        glyph: Glyph,
        color: [f32; 4],
        out: &mut Vec<Vertex>,
    ) {
        let u0 = glyph.x as f32 / ATLAS_SIZE as f32;
        let v0 = glyph.y as f32 / ATLAS_SIZE as f32;
        let u1 = (glyph.x + glyph.w) as f32 / ATLAS_SIZE as f32;
        let v1 = (glyph.y + glyph.h) as f32 / ATLAS_SIZE as f32;
        self.push_quad(x, y, x + w, y + h, u0, v0, u1, v1, color, out);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        color: [f32; 4],
        out: &mut Vec<Vertex>,
    ) {
        let width = self.config.width as f32;
        let height = self.config.height as f32;
        let clip = |x: f32, y: f32| [x / width * 2.0 - 1.0, 1.0 - y / height * 2.0];

        let tl = Vertex {
            position: clip(x0, y0),
            uv: [u0, v0],
            color,
        };
        let tr = Vertex {
            position: clip(x1, y0),
            uv: [u1, v0],
            color,
        };
        let br = Vertex {
            position: clip(x1, y1),
            uv: [u1, v1],
            color,
        };
        let bl = Vertex {
            position: clip(x0, y1),
            uv: [u0, v1],
            color,
        };
        out.extend_from_slice(&[tl, tr, br, tl, br, bl]);
    }

    fn push_text(
        &mut self,
        text: &str,
        mut x: f32,
        baseline: f32,
        px: u32,
        color: [f32; 4],
        out: &mut Vec<Vertex>,
    ) {
        for ch in text.chars() {
            if ch == '\t' {
                x += self.advance_of(' ', px) * TAB_SPACES;
                continue;
            }
            if ch == '\r' {
                continue;
            }
            // 边界字形要生成出来交给 scissor 裁；只跳过明显在裁剪线右侧的字符
            // （远右端的纯性能优化）。
            if px == BODY_PX && x >= self.clip_right + GLYPH_CLIP_SLACK {
                x += self.advance_of(ch, px);
                continue;
            }
            let Some(glyph) = self.glyph(ch, px) else {
                continue;
            };
            if glyph.w > 0 && glyph.h > 0 {
                let x0 = x + glyph.xmin as f32;
                let y0 = baseline - (glyph.ymin as f32 + glyph.h as f32);
                self.push_glyph_quad(
                    x0,
                    y0,
                    glyph.w as f32,
                    glyph.h as f32,
                    glyph,
                    color,
                    out,
                );
            }
            x += glyph.advance;
        }
    }

    // ── 颜色 ────────────────────────────────────────────────────

    fn color(&self, rgb: [u8; 3], alpha: f32) -> [f32; 4] {
        [
            self.channel(rgb[0]),
            self.channel(rgb[1]),
            self.channel(rgb[2]),
            alpha,
        ]
    }

    fn channel(&self, value: u8) -> f32 {
        let normalized = value as f32 / 255.0;
        if self.config.format.is_srgb() {
            if normalized <= 0.04045 {
                normalized / 12.92
            } else {
                ((normalized + 0.055) / 1.055).powf(2.4)
            }
        } else {
            normalized
        }
    }

    fn clear_color(&self, rgb: [u8; 3]) -> wgpu::Color {
        let (r, g, b) = if self.config.format.is_srgb() {
            (
                srgb_to_linear(rgb[0]) as f64,
                srgb_to_linear(rgb[1]) as f64,
                srgb_to_linear(rgb[2]) as f64,
            )
        } else {
            (
                rgb[0] as f64 / 255.0,
                rgb[1] as f64 / 255.0,
                rgb[2] as f64 / 255.0,
            )
        };
        wgpu::Color { r, g, b, a: 1.0 }
    }
}

/// 正文层 scissor 矩形 `(x, y, width, height)`。
///
/// P0-02：正文与覆盖层拆两次 draw call，只对正文段 `set_scissor_rect`。
/// `clip` 无效（<=0）或已覆盖整宽时返回 `None`（整段照常画，不设 scissor）。
fn scissor_rect(clip: f32, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    if width == 0 || height == 0 || !clip.is_finite() || clip <= 0.0 || clip >= width as f32 {
        return None;
    }
    Some((0, 0, clip.floor().max(1.0) as u32, height))
}

/// 主光标在本行时的相对列号；不在本行返回 `None`。
///
/// 多光标时 `cursor_here` 可能由**额外光标**置真，而主光标在别的行
/// （`cur < line_start`）；这里显式挡住，避免 `cur - line_start` 下溢 panic。
fn caret_col(cur: usize, line_start: usize, char_count: usize) -> Option<usize> {
    if cur < line_start || cur > line_start + char_count {
        return None;
    }
    Some(cur - line_start)
}

/// 行号槽里折叠标记的横向范围（左, 右）。
///
/// 与 `build_vertices` 的绘制位置同源：左侧留 5px 内边距，占满 `FOLD_MARK_W`。
/// GUI 点击命中测试调 `Renderer::fold_marker_bounds`（同一实现）。
fn fold_marker_bounds_at(sidebar_width: f32) -> (f32, f32) {
    let left = ACTIVITY_W + sidebar_width.max(0.0) + GUTTER_PAD * 0.5;
    (left, left + FOLD_MARK_W)
}

fn dim(rgb: [u8; 3]) -> [u8; 3] {
    [rgb[0] / 2, rgb[1] / 2, rgb[2] / 2]
}

fn srgb_to_linear(value: u8) -> f32 {
    let s = value as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

const EMBEDDED_CJK_FONT: &[u8] = include_bytes!("../../../fonts/DMHeiSongPixel-Regular.ttf");
const EMBEDDED_ASCII_FONT: &[u8] = include_bytes!("../../../fonts/DejaVuSansMono.ttf");

fn embedded_font(bytes: &[u8]) -> Option<Font> {
    Font::from_bytes(bytes.to_vec(), FontSettings::default()).ok()
}

fn embedded_ascii_font() -> Option<Font> {
    embedded_font(EMBEDDED_ASCII_FONT)
}

fn embedded_cjk_font() -> Option<Font> {
    embedded_font(EMBEDDED_CJK_FONT)
}

/// 内置像素字体缺少中文标点时，退化为 ASCII 标点，避免画出方块。
fn fallback_punctuation(ch: char) -> Option<char> {
    Some(match ch {
        '，' | '、' => ',',
        '。' => '.',
        '：' => ':',
        '；' => ';',
        '！' => '!',
        '？' => '?',
        '（' => '(',
        '）' => ')',
        '【' => '[',
        '】' => ']',
        '“' | '”' => '"',
        '‘' | '’' => '\'',
        '—' => '-',
        '…' => '.',
        '《' => '<',
        '》' => '>',
        '·' => '.',
        _ => return None,
    })
}

fn load_ascii_font() -> Result<Font> {
    if std::env::var_os("MYNOVA_FORCE_EMBEDDED_FONT").is_some() {
        if let Some(font) = embedded_ascii_font() {
            return Ok(font);
        }
    }
    let candidates = [
        "C:\\Windows\\Fonts\\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "fonts/NotoSansSC-Regular.ttf",
    ];
    for path in candidates {
        if let Ok(data) = std::fs::read(path) {
            if let Ok(font) = Font::from_bytes(data, FontSettings::default()) {
                return Ok(font);
            }
        }
    }
    if let Some(font) = embedded_ascii_font() {
        return Ok(font);
    }
    load_font()
}

fn load_cjk_font() -> Option<Font> {
    if std::env::var_os("MYNOVA_FORCE_EMBEDDED_FONT").is_some() {
        return embedded_cjk_font();
    }
    let candidates = [
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyhbd.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "fonts/NotoSansSC-Regular.ttf",
        "fonts/SourceHanSansSC-Regular.otf",
    ];
    for path in candidates {
        if let Ok(data) = std::fs::read(path) {
            if let Ok(font) = Font::from_bytes(data, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    embedded_cjk_font()
}

fn load_font() -> Result<Font> {
    if std::env::var_os("MYNOVA_FORCE_EMBEDDED_FONT").is_some() {
        if let Some(font) = embedded_ascii_font() {
            return Ok(font);
        }
    }
    let candidates = [
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyhbd.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
        "C:\\Windows\\Fonts\\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "fonts/NotoSansSC-Regular.ttf",
        "fonts/SourceHanSansSC-Regular.otf",
    ];
    let override_font = std::env::var("MYNOVA_FONT").ok();
    let candidates: Vec<&str> = override_font
        .iter()
        .map(|s| s.as_str())
        .chain(candidates.iter().copied())
        .collect();
    for path in candidates {
        let read_start = std::time::Instant::now();
        let Ok(data) = std::fs::read(path) else { continue };
        let read_time = read_start.elapsed();
        let parse_start = std::time::Instant::now();
        if let Ok(font) = Font::from_bytes(data, FontSettings::default()) {
            if std::env::var_os("MYNOVA_DEBUG_START").is_some() {
                eprintln!(
                    "BOOT font {} read={:?} parse={:?}",
                    path,
                    read_time,
                    parse_start.elapsed()
                );
            }
            return Ok(font);
        }
    }
    if let Some(font) = embedded_ascii_font() {
        return Ok(font);
    }
    Err(anyhow!(
        "找不到可用字体（尝试了系统字体、fonts/ 目录与内置 DM HeiSong Pixel + DejaVu Mono）"
    ))
}

fn load_fallback_font() -> Option<Font> {
    let candidates = [
        "C:\\Windows\\Fonts\\seguisym.ttf",
        "C:\\Windows\\Fonts\\seguiemj.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
    ];
    let override_font = std::env::var("MYNOVA_FONT").ok();
    let candidates: Vec<&str> = override_font
        .iter()
        .map(|s| s.as_str())
        .chain(candidates.iter().copied())
        .collect();
    for path in candidates {
        if let Ok(data) = std::fs::read(path) {
            if let Ok(font) = Font::from_bytes(data, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    embedded_ascii_font()
}

/// 生成图片 mip 链（每级 RGBA 行优先，2×2 box filter）。
fn build_image_mips(
    pixels: &[[u8; 3]],
    width: u32,
    height: u32,
) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = Vec::new();
    let mut current = pixels.to_vec();
    let mut w = width as usize;
    let mut h = height as usize;
    loop {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for pixel in &current {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        levels.push((w as u32, h as u32, rgba));
        if w == 1 && h == 1 {
            break;
        }
        let next_w = (w / 2).max(1);
        let next_h = (h / 2).max(1);
        let mut next = Vec::with_capacity(next_w * next_h);
        for y in 0..next_h {
            for x in 0..next_w {
                let mut sum = [0u32; 3];
                let mut count = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(w - 1);
                        let sy = (y * 2 + dy).min(h - 1);
                        let pixel = current[sy * w + sx];
                        sum[0] += pixel[0] as u32;
                        sum[1] += pixel[1] as u32;
                        sum[2] += pixel[2] as u32;
                        count += 1;
                    }
                }
                next.push([
                    (sum[0] / count) as u8,
                    (sum[1] / count) as u8,
                    (sum[2] / count) as u8,
                ]);
            }
        }
        current = next;
        w = next_w;
        h = next_h;
    }
    levels
}

const IMAGE_SHADER: &str = r#"
struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var image_tex: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

@vertex
fn vs_main(
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
) -> VertexOut {
    var out: VertexOut;
    out.clip = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(image_tex, image_sampler, in.uv);
}
"#;

const SHADER: &str = r#"
struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> VertexOut {
    var out: VertexOut;
    out.clip = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@group(0) @binding(0) var glyph_atlas: texture_2d<f32>;
@group(0) @binding(1) var glyph_sampler: sampler;

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let coverage = textureSample(glyph_atlas, glyph_sampler, in.uv).a;
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
"#;

#[cfg(test)]
mod tests {
    use super::{caret_col, fold_marker_bounds_at, layout_columns, modal_geometry, scissor_rect, save_png, Frame, PanelImage, PanelView, Renderer, RightRailView, SidebarRow, SidebarView};

    #[test]
    fn modal_geometry_centers_and_buttons_stay_inside() {
        let geo = modal_geometry(1000.0, 700.0);
        assert!((geo.box_x - (1000.0 - geo.box_w) / 2.0).abs() < 0.1);
        let (x0, y0, w0, h0) = geo.button_rect(0);
        let (x1, _, _, _) = geo.button_rect(1);
        assert!(x0 >= geo.box_x && x0 + w0 <= geo.box_x + geo.box_w);
        assert!(y0 + h0 <= geo.box_y + geo.box_h);
        assert!(x1 > x0 + w0);
        let narrow = modal_geometry(500.0, 400.0);
        let (nx, _, nw, _) = narrow.button_rect(1);
        assert!(nx + nw <= narrow.box_x + narrow.box_w);
    }

    #[test]
    fn scissor_rect_clamps_to_target_and_skips_full_width() {
        // 正常裁剪：x/y 从 0 起，高度取满目标，宽度向下取整。
        assert_eq!(scissor_rect(1602.7, 1900, 1000), Some((0, 0, 1602, 1000)));
        // 覆盖整宽/无效值：不设 scissor（正文照常整段画）。
        assert_eq!(scissor_rect(f32::MAX, 1900, 1000), None);
        assert_eq!(scissor_rect(1900.0, 1900, 1000), None);
        assert_eq!(scissor_rect(0.0, 1900, 1000), None);
        assert_eq!(scissor_rect(-5.0, 1900, 1000), None);
        assert_eq!(scissor_rect(100.0, 0, 1000), None);
        assert_eq!(scissor_rect(100.0, 1900, 0), None);
    }

    #[test]
    fn caret_col_rejects_primary_cursor_from_another_line() {
        // 本行（"aaa" 起始 4，长度 3）内的光标：列号 = 相对位移。
        assert_eq!(caret_col(4, 4, 3), Some(0));
        assert_eq!(caret_col(7, 4, 3), Some(3));
        // 主光标在上一行（多光标时 cursor_here 由额外光标置真）：
        // 必须返回 None，而不是下溢 panic。
        assert_eq!(caret_col(0, 4, 3), None);
        assert_eq!(caret_col(8, 4, 3), None);
    }

    #[test]
    fn fold_marker_bounds_sit_inside_gutter_left_padding() {
        // 无侧栏：从活动栏右缘 + 5px 开始，宽 12px（FOLD_MARK_W）。
        let (left, right) = fold_marker_bounds_at(0.0);
        assert_eq!(left, 44.0 + 5.0);
        assert_eq!(right - left, 12.0);
        // 侧栏宽度参与偏移，负宽度按 0 处理。
        let (left_with_sidebar, _) = fold_marker_bounds_at(230.0);
        assert_eq!(left_with_sidebar, left + 230.0);
        assert_eq!(fold_marker_bounds_at(-10.0), fold_marker_bounds_at(0.0));
    }

    #[test]
    fn headless_offscreen_renders_and_writes_png() {
        let run = pollster::block_on(async {
            let mut renderer = Renderer::new_headless(160, 120).await?;
            let frame = Frame {
                bg: [12, 16, 24],
                fg: [220, 220, 220],
                status: "headless".to_string(),
                ..Default::default()
            };
            renderer.render_offscreen(&frame, 160, 120)
        });
        let Ok(pixels) = run else {
            // CI 无 GPU 时跳过（离屏快照依赖 wgpu adapter）。
            return;
        };
        assert_eq!(pixels.len(), 160 * 120 * 4);
        assert!(pixels.chunks_exact(4).any(|px| px[0] != pixels[0] || px[1] != pixels[1]));
        let path = std::env::temp_dir().join("mynova-headless-test.png");
        save_png(&path, &pixels, 160, 120).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert_eq!(&data[0..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn offscreen_draws_panel_image() {
        let run = pollster::block_on(async {
            let mut renderer = Renderer::new_headless(200, 160).await?;
            let mut frame = Frame {
                bg: [10, 10, 10],
                ..Default::default()
            };
            frame.panel = Some(PanelView {
                title: "image".to_string(),
                lines: Vec::new(),
                bg: [20, 20, 20],
                title_fg: [220, 220, 220],
            });
            frame.panel_image = Some(PanelImage {
                width: 4,
                height: 4,
                pixels: vec![[255, 0, 0]; 16],
            });
            renderer.render_offscreen(&frame, 200, 160)
        });
        let Ok(pixels) = run else {
            return;
        };
        assert!(pixels
            .chunks_exact(4)
            .any(|px| px[0] > 180 && px[1] < 60 && px[2] < 60));
    }

    #[test]
    fn layout_columns_places_sidebar_left_or_right() {
        // 默认：侧栏在活动栏右侧，编辑区从侧栏右边开始。
        assert_eq!(layout_columns(1000.0, 230.0, true, false, 294.0), (44.0, 274.0, 706.0));
        // 右侧：侧栏在编辑区右边、右侧工具窗左边；编辑区从活动栏右侧开始。
        assert_eq!(layout_columns(1000.0, 230.0, true, true, 294.0), (476.0, 44.0, 476.0));
        // 没有侧栏：忽略方向。
        assert_eq!(layout_columns(1000.0, 230.0, false, true, 294.0), (44.0, 44.0, 706.0));
        // 窄窗口：编辑区右边界不越过活动栏。
        assert_eq!(layout_columns(300.0, 230.0, true, true, 294.0), (44.0, 44.0, 44.0));
    }

    #[test]
    fn headless_sidebar_right_draws_sidebar_on_right_with_title_inside() {
        let run = pollster::block_on(async {
            let mut renderer = Renderer::new_headless(800, 240).await?;
            let mut frame = Frame {
                bg: [8, 8, 8],
                fg: [220, 220, 220],
                ..Default::default()
            };
            frame.right_rail = Some(RightRailView {
                items: Vec::new(),
                active: None,
            });
            frame.sidebar = Some(SidebarView {
                title: "项目".to_string(),
                rows: vec![SidebarRow {
                    label: "a.py".to_string(),
                    depth: 0,
                    color: [230, 230, 230],
                }],
                selected: None,
                bg: [10, 80, 150],
                fg: [255, 255, 255],
                selected_bg: [200, 200, 200],
            });
            frame.sidebar_width = 180.0;
            frame.sidebar_right = true;
            renderer.render_offscreen(&frame, 800, 240)
        });
        let Ok(pixels) = run else {
            // CI 无 GPU 时跳过（与其它离屏用例一致）。
            return;
        };
        let px = |x: usize, y: usize| -> [u8; 3] {
            let i = (y * 800 + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let is_sidebar_bg = |c: [u8; 3]| c[2] > c[0] + 30 && c[2] > 70;
        // 800 - 34(rail) - 180(sidebar) = 586 → 侧栏背景在窗口右侧。
        assert!(is_sidebar_bg(px(750, 100)));
        // 左侧不再有侧栏背景（第 100 像素在活动栏/编辑器区）。
        assert!(!is_sidebar_bg(px(100, 100)));
        // 标题/行文字必须画在侧栏区域内（而不是画到窗口最左侧 0..180）。
        let mut bright = 0;
        for y in 36..86 {
            for x in 586..766 {
                let c = px(x, y);
                if c[0] as u32 + c[1] as u32 + c[2] as u32 > 420 {
                    bright += 1;
                }
            }
        }
        assert!(bright > 10, "sidebar title/rows should be drawn inside the right sidebar region");
    }
}
