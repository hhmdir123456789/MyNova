use windows::core::HSTRING;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, FindWindowW, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, MoveWindow,
    SetForegroundWindow, SetWindowPos, ShowWindow, SwitchToThisWindow, HWND_NOTOPMOST,
    HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE,
};

use crate::error::{E2eError, Result};

/// 让本进程按物理像素工作。
///
/// 不声明 DPI 感知时，GetWindowRect/BitBlt 拿到的是被系统按缩放比压缩后的
/// 逻辑坐标（例如 125% 缩放下 1920 会被报成 1536），截图会裁掉窗口右侧，
/// 右对齐的菜单栏也会落在截图之外。必须在创建任何窗口/DC 之前调用。
pub fn enable_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// 移动/缩放窗口（物理像素）。用于把窗口完整放进屏幕，避免右侧被裁掉。
pub fn set_window_rect(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) -> Result<()> {
    if width <= 0 || height <= 0 {
        return Err(E2eError::CaptureFailed(format!(
            "无效窗口尺寸 {width}x{height}"
        )));
    }
    unsafe {
        // 最大化状态下 MoveWindow 只改还原尺寸，实际窗口仍是最大化尺寸；
        // hosted runner 上因此出现 1900×1000 请求只得到 930×650 的问题。
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        MoveWindow(hwnd, x, y, width, height, BOOL(1))?;
    }
    Ok(())
}

/// 按窗口标题精确查找（保留原有行为）。
pub fn find_window_by_title(title: &str) -> Result<HWND> {
    find_window(Some(title), None)
}

/// 按标题和/或进程 ID 查找顶层可见窗口。
///
/// 同时给 `pid` 和 `title` 时要求两者都匹配——多个同名 MyNova 实例并存时，
/// 只有这样才能把按键/截图锁定到本次启动的那个实例。
pub fn find_window(title: Option<&str>, pid: Option<u32>) -> Result<HWND> {
    match pid {
        None => {
            let Some(title) = title else {
                return Err(E2eError::WindowNotFound("未提供 title 或 pid".into()));
            };
            let h = HSTRING::from(title);
            unsafe { FindWindowW(None, &h) }
                .map_err(|_| E2eError::WindowNotFound(title.to_string()))
        }
        Some(pid) => {
            let mut ctx = EnumContext {
                pid,
                title,
                found: None,
            };
            unsafe {
                EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize))
                    .map_err(|e| E2eError::Windows(e))?;
            }
            ctx.found.ok_or_else(|| {
                E2eError::WindowNotFound(match title {
                    Some(title) => format!("pid={pid} title={title}"),
                    None => format!("pid={pid}"),
                })
            })
        }
    }
}

struct EnumContext<'a> {
    pid: u32,
    title: Option<&'a str>,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumContext);
    // 始终返回 TRUE：EnumWindows 把回调返回 FALSE 当作“枚举失败”，
    // 用 found 记录第一个匹配窗口即可（顶层窗口数量很少，不用提前退出）。
    if ctx.found.is_some() || !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut window_pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
    if window_pid != ctx.pid {
        return BOOL(1);
    }
    let mut buf = [0u16; 512];
    let len = GetWindowTextW(hwnd, &mut buf);
    if len <= 0 {
        return BOOL(1);
    }
    let window_title = String::from_utf16_lossy(&buf[..len as usize]);
    if let Some(expected) = ctx.title {
        if window_title != expected {
            return BOOL(1);
        }
    }
    ctx.found = Some(hwnd);
    BOOL(1)
}

/// 把窗口提到前台。用 AttachThreadInput 绕过 Windows 的前台锁，
/// 避免“SetForegroundWindow 返回成功但窗口仍不在前台”。
pub fn focus_window(hwnd: HWND) -> Result<()> {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let foreground = GetForegroundWindow();
        if foreground == hwnd {
            let _ = BringWindowToTop(hwnd);
            return Ok(());
        }
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, BOOL(1)).as_bool();
        // 先置顶再恢复，绕过 Windows 的前台锁（hosted runner 上 SetForegroundWindow 会被静默拒绝）。
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SwitchToThisWindow(hwnd, BOOL(1));
        if attached {
            let _ = AttachThreadInput(current_thread, foreground_thread, BOOL(0));
        }
    }
    Ok(())
}

/// 前台校验：只有 GetForegroundWindow() 确实是目标窗口才返回 Ok。
/// 按键通过 SendInput 发给前台窗口，这个检查用于防止按键落入别的窗口。
pub fn ensure_foreground(hwnd: HWND) -> Result<()> {
    for _ in 0..100 {
        if unsafe { GetForegroundWindow() } == hwnd {
            return Ok(());
        }
        // 轻点 Alt 解锁 Windows 前台锁（hosted runner 上 SetForegroundWindow 常被静默拒绝）。
        unsafe {
            keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            std::thread::sleep(std::time::Duration::from_millis(10));
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        focus_window(hwnd)?;
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    Err(E2eError::NotForeground(format!(
        "0x{:x}",
        hwnd.0 as usize
    )))
}
