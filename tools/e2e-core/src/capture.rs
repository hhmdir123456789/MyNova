use std::collections::HashMap;
use std::path::Path;

use image::RgbaImage;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC,
    DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::error::{E2eError, Result};

/// 截取窗口像素并解码为 RGBA（不落盘）。
///
/// `mode` 为 `full` 时取整窗（含标题栏/边框），为 `client` 时只取客户区。
/// 返回的 alpha 通道来自 GetDIBits，通常不可靠；判断白帧只看 RGB。
pub fn capture_rgba(hwnd: HWND, mode: &str) -> Result<RgbaImage> {
    let (w, h, sx, sy) = unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect)?;
        if mode == "client" {
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let mut origin = POINT { x: 0, y: 0 };
            ClientToScreen(hwnd, &mut origin).ok()?;
            (
                client.right - client.left,
                client.bottom - client.top,
                origin.x,
                origin.y,
            )
        } else {
            (
                rect.right - rect.left,
                rect.bottom - rect.top,
                rect.left,
                rect.top,
            )
        }
    };
    if w <= 0 || h <= 0 {
        return Err(E2eError::CaptureFailed(format!("无效窗口尺寸 {w}x{h}")));
    }

    let buf = unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        let blt = BitBlt(mem, 0, 0, w, h, screen, sx, sy, SRCCOPY);
        if blt.is_err() {
            let _ = SelectObject(mem, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            return Err(E2eError::CaptureFailed(format!(
                "BitBlt 失败（源坐标 {sx},{sy}）"
            )));
        }

        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;

        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            mem, bmp, 0, h as u32,
            Some(buf.as_mut_ptr() as _),
            &mut bi, DIB_RGB_COLORS,
        );

        let _ = SelectObject(mem, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);

        if lines == 0 {
            return Err(E2eError::CaptureFailed("GetDIBits 未取到像素".into()));
        }
        buf
    };

    let mut rgba = buf;
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2); // BGRA -> RGBA
    }
    RgbaImage::from_raw(w as u32, h as u32, rgba)
        .ok_or_else(|| E2eError::CaptureFailed("像素缓冲区无效".into()))
}

/// 客户区左上角相对窗口左上角的偏移（全窗截图 ↔ 客户区坐标换算）。
pub fn client_offset_in_window(hwnd: HWND) -> Result<(i32, i32)> {
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect)?;
        let mut origin = POINT { x: 0, y: 0 };
        ClientToScreen(hwnd, &mut origin).ok()?;
        Ok((origin.x - rect.left, origin.y - rect.top))
    }
}

/// 区域"墨迹比例"：区域内与最常见颜色（背景）不同的像素占比。
///
/// 用途：判断某个矩形里"有没有画出文字/内容"。空白背景 ≈ 0，
/// 有字形的行通常 > 1%。返回 None 表示区域为空或越界。
pub fn region_ink_ratio(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> Option<f64> {
    let (img_w, img_h) = img.dimensions();
    if w == 0 || h == 0 || x >= img_w || y >= img_h {
        return None;
    }
    let x1 = (x.saturating_add(w)).min(img_w);
    let y1 = (y.saturating_add(h)).min(img_h);
    let mut counts: HashMap<[u8; 3], u64> = HashMap::new();
    for py in y..y1 {
        for px in x..x1 {
            let pixel = img.get_pixel(px, py);
            *counts
                .entry([pixel[0], pixel[1], pixel[2]])
                .or_insert(0) += 1;
        }
    }
    let total: u64 = counts.values().sum();
    if total == 0 {
        return None;
    }
    let dominant = counts.values().copied().max().unwrap_or(0);
    Some(1.0 - dominant as f64 / total as f64)
}

/// 截取窗口并保存为图片（按扩展名选格式）。
pub fn capture_and_save(hwnd: HWND, out: &Path, mode: &str) -> Result<()> {
    let img = capture_rgba(hwnd, mode)?;
    img.save(out)
        .map_err(|e| E2eError::CaptureFailed(e.to_string()))?;
    Ok(())
}

/// 解码后的中心区域里“非白像素”的占比。
///
/// 中心区域取宽高各 20%～80%（即中间 60%），避开标题栏、边框和状态栏。
/// 白像素定义为 R/G/B 三通道都 >= `white_threshold`。空白（未绘制）帧
/// 几乎全是白像素，占比接近 0；真正绘制出内容的帧会明显大于 0。
pub fn center_non_white_ratio(img: &RgbaImage, white_threshold: u8) -> f64 {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return 0.0;
    }
    let x0 = w / 5;
    let x1 = (w * 4) / 5;
    let y0 = h / 5;
    let y1 = (h * 4) / 5;
    let mut total = 0u64;
    let mut non_white = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let px = img.get_pixel(x, y);
            if !(px[0] >= white_threshold && px[1] >= white_threshold && px[2] >= white_threshold) {
                non_white += 1;
            }
            total += 1;
        }
    }
    if total == 0 {
        0.0
    } else {
        non_white as f64 / total as f64
    }
}
