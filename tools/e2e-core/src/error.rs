use thiserror::Error;

#[derive(Error, Debug)]
pub enum E2eError {
    #[error("窗口未找到: {0}")]
    WindowNotFound(String),
    #[error("无效的坐标格式: {0}")]
    InvalidCoord(String),
    #[error("无效的按键描述: {0}")]
    InvalidKeySpec(String),
    #[error("截图失败: {0}")]
    CaptureFailed(String),
    #[error("窗口未处于前台，拒绝发送按键/截图: {0}")]
    NotForeground(String),
    #[error("Windows API 错误: {0}")]
    Windows(#[from] windows::core::Error),
}

pub type Result<T> = std::result::Result<T, E2eError>;
