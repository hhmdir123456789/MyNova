//! GPU 渲染模块

mod renderer;

pub use renderer::{
    ActivityBarView, HoverView, MinimapView, CompletionView, RightPanelView, RightRailView, ContextMenuView, Frame, MenuBarView, HScrollbar, LineItem, ModalGeometry, ModalView,
    PanelImage, PanelLine, PanelView, Renderer, save_png, SidebarRow, SidebarView, Span, TerminalView, menu_label_rects, menu_label_width, modal_geometry,
    SideDiffRow, SideDiffView,
    ACTIVITY_BAR_WIDTH, RIGHT_PANEL_WIDTH, RIGHT_RAIL_WIDTH, RIGHT_PANEL_LINES_TOP, RIGHT_PANEL_LINE_H, PANEL_LINE_HEIGHT, PANEL_TITLE_HEIGHT, PANEL_HEIGHT, SIDEBAR_ROWS_TOP, SIDEBAR_WIDTH,
    STATUS_BAR_HEIGHT, TAB_START_X, TAB_WIDTH, TOP_BAR_HEIGHT, EDITOR_TOP, TREE_ROW_HEIGHT,
    layout_columns,
};
