use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEINPUT, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
    VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

use crate::error::{E2eError, Result};
use crate::window::ensure_foreground;

/// 组合键按下后到松开之间的停顿。winit 在收到 WM_KEYDOWN 时用
/// GetKeyboardState 读取修饰键状态；如果按下/松开在同一瞬间全部入队，
/// 应用处理按键时可能已经看到修饰键松开（例如 Alt+E 被当成普通 e）。
const MODIFIER_HOLD_MS: u64 = 90;
const KEY_HOLD_MS: u64 = 60;
const STEP_MS: u64 = 35;
const CHAR_HOLD_MS: u64 = 25;

pub fn parse_xy(s: &str) -> Result<(i32, i32)> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 2 {
        return Err(E2eError::InvalidCoord(s.into()));
    }
    let x = parts[0].trim().parse().map_err(|_| E2eError::InvalidCoord(s.into()))?;
    let y = parts[1].trim().parse().map_err(|_| E2eError::InvalidCoord(s.into()))?;
    Ok((x, y))
}

fn vk_from_char(c: char) -> Result<VIRTUAL_KEY> {
    let upper = c.to_ascii_uppercase();
    if upper.is_ascii_alphanumeric() {
        Ok(VIRTUAL_KEY(upper as u16))
    } else {
        Err(E2eError::InvalidKeySpec(c.to_string()))
    }
}

/// 具名键 -> 虚拟键码。字母/数字仍由单字符分支处理。
fn named_vk(name: &str) -> Option<VIRTUAL_KEY> {
    let upper = name.to_ascii_uppercase();
    let vk = match upper.as_str() {
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "TAB" => 0x09,
        "SPACE" => 0x20,
        "BACKSPACE" | "BACK" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "INSERT" | "INS" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "UP" => 0x26,
        "DOWN" => 0x28,
        "LEFT" => 0x25,
        "RIGHT" => 0x27,
        other => {
            let number = other.strip_prefix('F')?.parse::<u16>().ok()?;
            if !(1..=24).contains(&number) {
                return None;
            }
            0x70 + number - 1
        }
    };
    Some(VIRTUAL_KEY(vk))
}

fn key_vk(token: &str) -> Result<VIRTUAL_KEY> {
    if let Some(vk) = named_vk(token) {
        return Ok(vk);
    }
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => vk_from_char(c),
        _ => Err(E2eError::InvalidKeySpec(token.into())),
    }
}

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if n as usize != inputs.len() {
        return Err(E2eError::Windows(windows::core::Error::from_win32()));
    }
    Ok(())
}

fn tap(vk: VIRTUAL_KEY) -> Result<()> {
    send(&[key_input(vk, false)])?;
    std::thread::sleep(Duration::from_millis(KEY_HOLD_MS));
    send(&[key_input(vk, true)])
}

fn combo(modifiers: &[VIRTUAL_KEY], main: VIRTUAL_KEY) -> Result<()> {
    for modifier in modifiers {
        send(&[key_input(*modifier, false)])?;
        std::thread::sleep(Duration::from_millis(MODIFIER_HOLD_MS));
    }
    std::thread::sleep(Duration::from_millis(STEP_MS));
    send(&[key_input(main, false)])?;
    std::thread::sleep(Duration::from_millis(KEY_HOLD_MS));
    send(&[key_input(main, true)])?;
    std::thread::sleep(Duration::from_millis(STEP_MS));
    for modifier in modifiers.iter().rev() {
        send(&[key_input(*modifier, true)])?;
        std::thread::sleep(Duration::from_millis(STEP_MS));
    }
    Ok(())
}

fn type_text(text: &str) -> Result<()> {
    for ch in text.chars() {
        let vk = vk_from_char(ch)?;
        send(&[key_input(vk, false)])?;
        std::thread::sleep(Duration::from_millis(CHAR_HOLD_MS));
        send(&[key_input(vk, true)])?;
        std::thread::sleep(Duration::from_millis(CHAR_HOLD_MS));
    }
    Ok(())
}

/// 发送一条按键描述。
///
/// 支持三种形式：
/// - 单个具名键：`ENTER`、`ESC`、`TAB`、`F5`；
/// - 组合键：`CTRL+SHIFT+P`（可多个修饰键，最后一个非修饰段是主键）；
/// - 纯字母数字文本：`settings`（逐字符输入）。
pub fn send_keys(spec: &str) -> Result<()> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err(E2eError::InvalidKeySpec("空按键描述".into()));
    }
    let parts: Vec<&str> = spec
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return Err(E2eError::InvalidKeySpec(spec.into()));
    }

    // 单段：具名键 / 单字符 / 文本
    if parts.len() == 1 {
        let token = parts[0];
        if let Some(vk) = named_vk(token) {
            return tap(vk);
        }
        if token.chars().count() > 1 && token.chars().all(|c| c.is_ascii_alphanumeric()) {
            return type_text(token);
        }
        return tap(key_vk(token)?);
    }

    let mut modifiers: Vec<VIRTUAL_KEY> = Vec::new();
    let mut main: Option<VIRTUAL_KEY> = None;
    for part in &parts {
        match part.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => modifiers.push(VK_CONTROL),
            "SHIFT" => modifiers.push(VK_SHIFT),
            "ALT" => modifiers.push(VK_MENU),
            "WIN" | "META" => modifiers.push(VK_LWIN),
            _ => {
                if main.is_some() {
                    return Err(E2eError::InvalidKeySpec(spec.into()));
                }
                main = Some(key_vk(part)?);
            }
        }
    }
    let main = main.ok_or_else(|| E2eError::InvalidKeySpec(spec.into()))?;
    combo(&modifiers, main)
}

/// 发送逗号分隔的按键序列，例如 `ESC,CTRL+SHIFT+P,settings,ENTER`，
/// 两条描述之间等待 `delay_ms` 毫秒，给应用留出切换 UI 状态的时间。
///
/// 每个步骤前都校验 `hwnd` 仍是前台窗口：SendInput 发给前台窗口，
/// 一旦用户/别的程序抢走焦点，继续发就会把按键打进无关窗口。
pub fn send_key_sequence(hwnd: HWND, spec: &str, delay_ms: u64) -> Result<()> {
    let items: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if items.is_empty() {
        return Err(E2eError::InvalidKeySpec("空按键序列".into()));
    }
    for (index, item) in items.iter().enumerate() {
        crate::window::ensure_foreground(hwnd)?;
        if index > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        send_keys(item)?;
        // 组合键后给应用一帧时间切 UI（例如 Ctrl+Shift+P 打开命令面板），
        // 否则紧随其后的字母可能落进正文。
        if item.contains('+') {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

/// 点击修饰键：`ALT` / `CTRL` / `SHIFT`（逗号分隔，忽略大小写）。
///
/// 先全部按下再点鼠标，点完逆序松开——应用在 `MouseInput` 里读的是
/// `ModifiersChanged` 维护的状态，修饰键必须先到。
fn parse_click_modifiers(spec: &str) -> Result<Vec<VIRTUAL_KEY>> {
    let mut modifiers = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let vk = match part.to_ascii_uppercase().as_str() {
            "ALT" | "MENU" => VK_MENU,
            "CTRL" | "CONTROL" => VK_CONTROL,
            "SHIFT" => VK_SHIFT,
            other => {
                return Err(E2eError::InvalidKeySpec(format!(
                    "未知点击修饰键: {other}（只支持 ALT/CTRL/SHIFT）"
                )))
            }
        };
        modifiers.push(vk);
    }
    Ok(modifiers)
}

/// 只校验 `--click-modifiers` 是否合法（在找窗口之前就能拒绝坏参数）。
pub fn validate_click_modifiers(spec: &str) -> Result<()> {
    parse_click_modifiers(spec).map(|_| ())
}

fn mouse_input(x: i32, y: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// 解析 `--drag "x1,y1,x2,y2"`（客户区坐标）。
pub fn parse_drag(spec: &str) -> Result<(i32, i32, i32, i32)> {
    let parts: Vec<&str> = spec.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(E2eError::InvalidCoord(spec.into()));
    }
    let mut values = [0i32; 4];
    for (index, part) in parts.iter().enumerate() {
        values[index] = part
            .parse()
            .map_err(|_| E2eError::InvalidCoord(spec.into()))?;
    }
    Ok((values[0], values[1], values[2], values[3]))
}

/// 鼠标拖拽：移动到起点 → 按住修饰键 → 左键按下 → 分 10 步移到终点 → 抬起。
pub fn drag(hwnd: HWND, spec: &str, modifiers: &str) -> Result<()> {
    let (x1, y1, x2, y2) = parse_drag(spec)?;
    let modifiers = parse_click_modifiers(modifiers)?;
    // 长时间套件跑下来前台可能被别的窗口抢走：鼠标事件前再拉回一次。
    ensure_foreground(hwnd)?;
    let mut p1 = POINT { x: x1, y: y1 };
    unsafe { ClientToScreen(hwnd, &mut p1) }.ok()?;
    let mut p2 = POINT { x: x2, y: y2 };
    unsafe { ClientToScreen(hwnd, &mut p2) }.ok()?;

    unsafe {
        let _ = SetCursorPos(p1.x, p1.y);
    }
    std::thread::sleep(Duration::from_millis(80));
    for modifier in &modifiers {
        send(&[key_input(*modifier, false)])?;
        std::thread::sleep(Duration::from_millis(MODIFIER_HOLD_MS));
    }
    std::thread::sleep(Duration::from_millis(STEP_MS));

    send(&[mouse_input(p1.x, p1.y, MOUSEEVENTF_LEFTDOWN)])?;
    std::thread::sleep(Duration::from_millis(STEP_MS));
    for step in 1..=10 {
        let x = p1.x + (p2.x - p1.x) * step / 10;
        let y = p1.y + (p2.y - p1.y) * step / 10;
        unsafe {
            let _ = SetCursorPos(x, y);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    send(&[mouse_input(p2.x, p2.y, MOUSEEVENTF_LEFTUP)])?;
    std::thread::sleep(Duration::from_millis(STEP_MS));

    for modifier in modifiers.iter().rev() {
        send(&[key_input(*modifier, true)])?;
        std::thread::sleep(Duration::from_millis(STEP_MS));
    }
    Ok(())
}

pub fn click_at(hwnd: HWND, x: i32, y: i32, modifiers: &str) -> Result<()> {
    ensure_foreground(hwnd)?;    let modifiers = parse_click_modifiers(modifiers)?;
    for modifier in &modifiers {
        send(&[key_input(*modifier, false)])?;
        std::thread::sleep(Duration::from_millis(MODIFIER_HOLD_MS));
    }
    std::thread::sleep(Duration::from_millis(STEP_MS));

    let mut pt = POINT { x, y };
    unsafe { ClientToScreen(hwnd, &mut pt) }.ok()?;

    // SendInput 的 `MOUSEEVENTF_LEFTDOWN` 不会使用 dx/dy（除非同时带 MOVE/ABSOLUTE），
    // 所以先 SetCursorPos 把光标移到目标点：既让 Windows 生成 WM_MOUSEMOVE，
    // 也让 MyNova 的 `cursor_pos`（取自上一条 CursorMoved）与点击点一致。
    unsafe {
        let _ = SetCursorPos(pt.x, pt.y);
    }
    std::thread::sleep(Duration::from_millis(80));

    let ev = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: pt.x,
                dy: pt.y,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send(&[ev(MOUSEEVENTF_LEFTDOWN), ev(MOUSEEVENTF_LEFTUP)])?;

    std::thread::sleep(Duration::from_millis(STEP_MS));
    for modifier in modifiers.iter().rev() {
        send(&[key_input(*modifier, true)])?;
        std::thread::sleep(Duration::from_millis(STEP_MS));
    }
    Ok(())
}

/// 确保 CapsLock 关闭。CapsLock 开着会让所有字母变成大写，导致搜索/大小写断言
/// 莫名其妙失败（实际见过一次整轮 `projectsearch` 全红）。
pub fn ensure_capslock_off() -> Result<()> {
    let state = unsafe { GetKeyState(VK_CAPITAL.0 as i32) };
    if state & 1 != 0 {
        send(&[key_input(VK_CAPITAL, false)])?;
        std::thread::sleep(Duration::from_millis(STEP_MS));
        send(&[key_input(VK_CAPITAL, true)])?;
        std::thread::sleep(Duration::from_millis(STEP_MS));
    }
    Ok(())
}

/// 右键点击（侧栏上下文菜单等）。
pub fn right_click_at(hwnd: HWND, x: i32, y: i32) -> Result<()> {
    ensure_foreground(hwnd)?;
    let mut point = POINT { x, y };
    unsafe { ClientToScreen(hwnd, &mut point) }.ok()?;
    unsafe {
        let _ = SetCursorPos(point.x, point.y);
    }
    std::thread::sleep(Duration::from_millis(80));
    send(&[mouse_input(point.x, point.y, MOUSEEVENTF_RIGHTDOWN)])?;
    std::thread::sleep(Duration::from_millis(STEP_MS));
    send(&[mouse_input(point.x, point.y, MOUSEEVENTF_RIGHTUP)])?;
    std::thread::sleep(Duration::from_millis(STEP_MS));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_keys_map_to_vk() {
        assert_eq!(named_vk("enter"), Some(VIRTUAL_KEY(0x0D)));
        assert_eq!(named_vk("Esc"), Some(VIRTUAL_KEY(0x1B)));
        assert_eq!(named_vk("F5"), Some(VIRTUAL_KEY(0x74)));
        assert_eq!(named_vk("PGDN"), Some(VIRTUAL_KEY(0x22)));
        assert_eq!(named_vk("F25"), None);
        assert_eq!(named_vk("nope"), None);
    }

    #[test]
    fn key_vk_rejects_multi_char_garbage() {
        assert!(key_vk("ENT").is_err());
        assert!(key_vk("e").is_ok());
    }

    #[test]
    fn empty_specs_fail_before_send_input() {
        assert!(send_keys("").is_err());
        assert!(send_key_sequence(HWND::default(), " , ", 0).is_err());
        assert!(send_keys("CTRL+SHIFT+").is_err());
    }
}
