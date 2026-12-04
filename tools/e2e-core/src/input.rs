use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEINPUT, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_SHIFT,
};

use crate::error::{E2eError, Result};

/// 组合键按下后到松开之间的停顿。winit 在收到 WM_KEYDOWN 时用
/// GetKeyboardState 读取修饰键状态；如果按下/松开在同一瞬间全部入队，
/// 应用处理按键时可能已经看到修饰键松开（例如 Alt+E 被当成普通 e）。
const MODIFIER_HOLD_MS: u64 = 35;
const KEY_HOLD_MS: u64 = 35;
const STEP_MS: u64 = 20;
const CHAR_HOLD_MS: u64 = 15;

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
    }
    Ok(())
}

pub fn click_at(hwnd: HWND, x: i32, y: i32) -> Result<()> {
    let mut pt = POINT { x, y };
    unsafe { ClientToScreen(hwnd, &mut pt) }.ok()?;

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
    send(&[ev(MOUSEEVENTF_LEFTDOWN), ev(MOUSEEVENTF_LEFTUP)])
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
