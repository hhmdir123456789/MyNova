use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use clap::Parser;

#[derive(Parser, Debug)]
#[command(about = "参数化窗口 E2E：找窗口、发按键、点击、截图（带白帧重试）")]
struct Cli {
    /// 窗口标题（精确匹配）；与 --pid 同时给出时要求两者都匹配
    #[arg(long, required_unless_present = "pid")]
    title: Option<String>,

    /// 目标窗口所属进程 ID。多实例同名窗口时用它锁定本次启动的实例
    #[arg(long)]
    pid: Option<u32>,

    /// 逗号分隔的按键序列，如 "ESC,CTRL+SHIFT+P,settings,ENTER"
    #[arg(long)]
    keys: Option<String>,

    /// 应用 stderr 日志（MYNOVA_DEBUG_STATE 的 STATE 行）；给出后会在
    /// Ctrl+Shift+P 后确认 palette=true 再继续输入。
    #[arg(long = "app-stderr")]
    app_stderr: Option<PathBuf>,

    /// 按键序列中相邻两条描述之间的等待（毫秒）
    #[arg(long, default_value_t = 300)]
    key_delay_ms: u64,

    /// 全部按键/点击发完后、截图前的额外等待（毫秒）。
    /// 用于异步副作用：例如终端里 `echo e2e` + Enter 后 shell 输出需要时间，
    /// 按键之间固定的 key-delay 不能覆盖它。
    #[arg(long, default_value_t = 0)]
    post_keys_ms: u64,

    /// 相对客户区点击坐标，"x,y"
    #[arg(long)]
    click: Option<String>,

    /// 右键点击客户区坐标 "x,y"（侧栏上下文菜单用）。
    #[arg(long = "right-click")]
    right_click: Option<String>,

    /// 点击时按住的修饰键（逗号分隔：ALT/CTRL/SHIFT），例如 "ALT"。
    /// Alt+点击用于验证"点击处添加光标"。
    #[arg(long = "click-modifiers", default_value = "")]
    click_modifiers: String,

    /// 鼠标拖拽（客户区坐标），"x1,y1,x2,y2"；用于 Alt+拖拽列选。
    #[arg(long)]
    drag: Option<String>,

    /// 拖拽时按住的修饰键（逗号分隔：ALT/CTRL/SHIFT）
    #[arg(long = "drag-modifiers", default_value = "")]
    drag_modifiers: String,

    /// 截图后检查客户区矩形 "x,y,w,h" 的"墨迹比例"（与区域内最常见颜色的差异占比）
    #[arg(long)]
    region: Option<String>,

    /// 区域墨迹比例上限（判断"这一块是空白"）
    #[arg(long = "region-max-ink")]
    region_max_ink: Option<f64>,

    /// 区域墨迹比例下限（判断"这一块有内容"）
    #[arg(long = "region-min-ink")]
    region_min_ink: Option<f64>,

    /// 把窗口移到屏幕内的指定矩形（物理像素），"x,y,w,h"，
    /// 例如 "0,0,1900,1000"。DPI 感知下用于避免右侧菜单栏被裁掉。
    #[arg(long = "window-rect")]
    window_rect: Option<String>,

    /// 截图输出（PNG）
    #[arg(long)]
    out: Option<PathBuf>,

    /// full | client
    #[arg(long, default_value = "full")]
    capture_mode: String,

    /// 等待窗口出现的最长时间（毫秒）
    #[arg(long, default_value_t = 7000)]
    wait_ms: u64,

    /// 窗口出现后/两次截图之间的稳定等待（毫秒），避免抓到未绘制帧
    #[arg(long, default_value_t = 600)]
    settle_ms: u64,

    /// 中心区域“非白像素”比例下限；低于此值视为白帧并重试
    #[arg(long, default_value_t = 0.005)]
    min_nonwhite_ratio: f64,

    /// RGB 三通道都 >= 该值才算“白”像素
    #[arg(long, default_value_t = 245)]
    white_threshold: u8,

    /// 白帧最多重试次数
    #[arg(long, default_value_t = 30)]
    max_attempts: u32,
}

fn window_desc(title: Option<&str>, pid: Option<u32>) -> String {
    match (title, pid) {
        (Some(title), Some(pid)) => format!("pid={pid} title={title}"),
        (Some(title), None) => format!("title={title}"),
        (None, Some(pid)) => format!("pid={pid}"),
        (None, None) => "(无过滤条件)".to_string(),
    }
}

fn parse_rect(spec: &str) -> anyhow::Result<(i32, i32, i32, i32)> {
    let parts: Vec<&str> = spec.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        bail!("--window-rect 需要 4 个整数 x,y,w,h，收到 {spec}");
    }
    let mut values = [0i32; 4];
    for (index, part) in parts.iter().enumerate() {
        values[index] = part
            .parse()
            .with_context(|| format!("--window-rect 第 {} 项不是整数: {part}", index + 1))?;
    }
    if values[2] <= 0 || values[3] <= 0 {
        bail!("--window-rect 的宽高必须为正，收到 {}x{}", values[2], values[3]);
    }
    Ok((values[0], values[1], values[2], values[3]))
}

fn main() -> anyhow::Result<()> {
    e2e_core::enable_dpi_awareness();
    let cli = Cli::parse();
    if !(0.0..=1.0).contains(&cli.min_nonwhite_ratio) {
        bail!(
            "--min-nonwhite-ratio 必须在 0..=1 之间，收到 {}",
            cli.min_nonwhite_ratio
        );
    }
    if cli.capture_mode != "full" && cli.capture_mode != "client" {
        bail!(
            "--capture-mode 只支持 full 或 client，收到 {}",
            cli.capture_mode
        );
    }
    // 坏修饰键要在找窗口之前就拒绝，否则错误信息会变成"找不到窗口"。
    e2e_core::validate_click_modifiers(&cli.click_modifiers)
        .context("--click-modifiers 无效")?;
    e2e_core::validate_click_modifiers(&cli.drag_modifiers)
        .context("--drag-modifiers 无效")?;
    if let Some(spec) = &cli.drag {
        e2e_core::parse_drag(spec).context("--drag 无效")?;
    }
    if let Some(spec) = &cli.right_click {
        e2e_core::parse_xy(spec).context("--right-click 无效")?;
    }
    if let Some(spec) = &cli.region {
        parse_rect(spec)?;
    }
    for (name, value) in [
        ("--region-max-ink", cli.region_max_ink),
        ("--region-min-ink", cli.region_min_ink),
    ] {
        if let Some(value) = value {
            if !(0.0..=1.0).contains(&value) {
                bail!("{name} 必须在 0..=1 之间，收到 {value}");
            }
        }
    }

    let deadline = Instant::now() + Duration::from_millis(cli.wait_ms);
    let hwnd = loop {
        match e2e_core::find_window(cli.title.as_deref(), cli.pid) {
            Ok(hwnd) => break hwnd,
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(err) => {
                return Err(anyhow::anyhow!("{err}")).with_context(|| {
                    format!(
                        "{}ms 内找不到窗口: {}",
                        cli.wait_ms,
                        window_desc(cli.title.as_deref(), cli.pid)
                    )
                })
            }
        }
    };
    if let Some(spec) = &cli.window_rect {
        let (x, y, width, height) = parse_rect(spec)?;
        e2e_core::set_window_rect(hwnd, x, y, width, height)?;
    }
    e2e_core::focus_window(hwnd)?;
    std::thread::sleep(Duration::from_millis(cli.settle_ms));
    e2e_core::ensure_foreground(hwnd)
        .context("目标窗口未处于前台，拒绝把按键/截图发到可能错误的窗口")?;

    // CapsLock 会让所有字母变大写；先关掉，避免大小写相关断言随机失败。
    e2e_core::ensure_capslock_off()?;
    if let Some(keys) = &cli.keys {
        let tokens: Vec<&str> = keys
            .split(',')
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .collect();
        // 两段式（同一进程内，避免跨进程丢焦点）：找到 CTRL+SHIFT+P，
        // 先发它之前的键，等 STATE 里 palette=true，再输入后面的文字；
        // 没打开就只重发 chord，不让整串字母掉进正文。
        let chord = tokens
            .iter()
            .position(|token| token.eq_ignore_ascii_case("CTRL+SHIFT+P"));
        if let (Some(chord_index), Some(log)) = (chord, &cli.app_stderr) {
            if chord_index > 0 {
                e2e_core::send_key_sequence(hwnd, &tokens[..chord_index].join(","), cli.key_delay_ms)?;
            }
            let mut opened = false;
            for attempt in 0..3 {
                e2e_core::send_key_sequence(hwnd, "CTRL+SHIFT+P", cli.key_delay_ms)?;
                let deadline = Instant::now() + Duration::from_millis(1500);
                while Instant::now() < deadline {
                    if palette_open(log) {
                        opened = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                if opened {
                    break;
                }
                if attempt == 2 {
                    bail!("命令面板未打开（Ctrl+Shift+P 已重试 3 次）");
                }
            }
            let rest = tokens[chord_index + 1..].join(",");
            if !rest.is_empty() {
                e2e_core::send_key_sequence(hwnd, &rest, cli.key_delay_ms)?;
            }
        } else {
            e2e_core::send_key_sequence(hwnd, keys, cli.key_delay_ms)?;
        }
        std::thread::sleep(Duration::from_millis(cli.key_delay_ms));
    }
    if let Some(click) = &cli.click {
        let (x, y) = e2e_core::parse_xy(click)?;
        e2e_core::click_at(hwnd, x, y, &cli.click_modifiers)?;
    }
    if let Some(spec) = &cli.right_click {
        let (x, y) = e2e_core::parse_xy(spec)?;
        e2e_core::right_click_at(hwnd, x, y)?;
    }
    if let Some(spec) = &cli.drag {
        e2e_core::drag(hwnd, spec, &cli.drag_modifiers)?;
    }
    if cli.post_keys_ms > 0 {
        std::thread::sleep(Duration::from_millis(cli.post_keys_ms));
    }
    if let Some(out) = &cli.out {
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            // 每次截图前都重新确认前台：截图是 BitBlt 屏幕，前台被抢走时
            // 抓到的会是别的窗口（或露出桌面黑底），必须在抓之前校验/拉回。
            e2e_core::ensure_foreground(hwnd)
                .context("截图前目标窗口不在前台，已中止以免抓到别的窗口")?;
            let img = e2e_core::capture_rgba(hwnd, &cli.capture_mode)?;
            let ratio = e2e_core::center_non_white_ratio(&img, cli.white_threshold);
            img.save(out)
                .with_context(|| format!("保存截图失败: {}", out.display()))?;
            eprintln!(
                "capture attempt={attempt} {}x{} center_nonwhite={:.4} (min {:.4})",
                img.width(),
                img.height(),
                ratio,
                cli.min_nonwhite_ratio
            );
            if ratio >= cli.min_nonwhite_ratio {
                if let Some(spec) = &cli.region {
                    let (rx, ry, rw, rh) = parse_rect(spec)?;
                    let (ox, oy) = e2e_core::client_offset_in_window(hwnd)?;
                    let x = (rx + ox).max(0) as u32;
                    let y = (ry + oy).max(0) as u32;
                    let ink = e2e_core::region_ink_ratio(&img, x, y, rw as u32, rh as u32)
                        .ok_or_else(|| {
                            anyhow::anyhow!("--region 区域越界: x={x} y={y} w={rw} h={rh}")
                        })?;
                    eprintln!("region ink={ink:.4} spec={spec}");
                    if let Some(max) = cli.region_max_ink {
                        if ink > max {
                            bail!("区域墨迹 {ink:.4} > 上限 {max:.4}（{spec}）");
                        }
                    }
                    if let Some(min) = cli.region_min_ink {
                        if ink < min {
                            bail!("区域墨迹 {ink:.4} < 下限 {min:.4}（{spec}）");
                        }
                    }
                }
                break;
            }
            if attempt >= cli.max_attempts {
                bail!(
                    "连续 {attempt} 次截图为白帧（中心非白比例 {ratio:.4} < {:.4}）: {}",
                    cli.min_nonwhite_ratio,
                    out.display()
                );
            }
            std::thread::sleep(Duration::from_millis(cli.settle_ms));
        }
    }
    Ok(())
}
fn palette_open(log: &std::path::Path) -> bool {
    let Ok(text) = std::fs::read_to_string(log) else {
        return false;
    };
    text.lines()
        .rev()
        .find(|line| line.starts_with("STATE "))
        .map(|line| line.contains("\"palette\":true"))
        .unwrap_or(false)
}