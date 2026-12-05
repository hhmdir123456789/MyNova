//! Jupyter Notebook 支持：nbformat 4 文档模型 + 可执行的 Python 内核。

pub mod cells;
pub mod kernel;
pub mod sidecar;
pub mod notebook;

pub use kernel::{CellOutput, Kernel, DEFAULT_TIMEOUT, PROTOCOL_VERSION};
pub use cells::{parse_percent, serialize_percent};
pub use sidecar::{sidecar_path, write_sidecar};
pub use notebook::{inline_image, safe_images, safe_outputs, thumbnail_lines, Cell, CellKind, Notebook, DEMO_NOTEBOOK, SUPPORTED_NBFORMAT};
