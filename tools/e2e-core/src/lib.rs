pub mod capture;
pub mod error;
pub mod input;
pub mod window;

pub use capture::{
    capture_and_save, capture_rgba, center_non_white_ratio, client_offset_in_window,
    region_ink_ratio,
};
pub use error::{E2eError, Result};
pub use input::{
    click_at, drag, ensure_capslock_off, parse_drag, parse_xy, right_click_at, send_key_sequence, send_keys,
    validate_click_modifiers,
};
pub use window::{
    enable_dpi_awareness, ensure_foreground, find_window, find_window_by_title, focus_window,
    set_window_rect,
};
