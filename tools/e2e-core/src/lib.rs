pub mod capture;
pub mod error;
pub mod input;
pub mod window;

pub use capture::{capture_and_save, capture_rgba, center_non_white_ratio};
pub use error::{E2eError, Result};
pub use input::{
    click_at, parse_xy, send_key_sequence, send_keys, validate_click_modifiers,
};
pub use window::{
    enable_dpi_awareness, ensure_foreground, find_window, find_window_by_title, focus_window,
    set_window_rect,
};
