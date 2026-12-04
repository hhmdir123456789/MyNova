# docs/e2e — 三条窗口用例的截图证据

由 `tools/e2e/cases.ps1` 生成（2026-12-05）。脚本只做 **tools/e2e*** 范围内的
自动化，不重新编译主应用，直接使用现有的 `target\debug\mynova-app.exe`。

## 用例与期望

| 用例 | 启动/按键 | 期望截图 |
|---|---|---|
| `startup` | `mynova-app.exe README.md`，按 `Esc` 关掉“恢复最近备份”提示 | README 正文 + 标签栏 + 菜单栏 |
| `menu` | 关恢复提示 → 命令面板输入 `toggle` 关右侧面板 → `Alt+E` | 右上角出现“编辑”下拉（撤销/重做/…） |
| `settings` | `Ctrl+Shift+P` → 输入 `settings` → `Enter` | 居中“设置”模态：主题、保存时格式化、切换主题/格式化保存/关闭 |

## 为什么 menu 用例要先关右侧面板

当前可执行文件里，“编辑”菜单栏右对齐在窗口最右侧（`menu_label_rects`），
下拉菜单也画在那里（x ≈ 1668–1878）。但同一版本新增的右侧 `Content` 面板
（宽 260 + 图标栏 34）在渲染顺序上画在 `context_menu` **之后**，正好把下拉整块
盖住——按 `Alt+E` 后菜单确实被激活（“编辑”标签背景变亮、方向键/Enter 能执行
菜单项），但像素上看不到下拉。

为了在现有 exe 上拿到“下拉可见”的截图，`menu` 用例先通过命令面板
`toggle` → `切换右侧面板` 把右侧面板关掉，再按 `Alt+E`。这是工作区 UI 的
临时规避，不是 e2e 工具的缺陷；等主应用修复面板/菜单的绘制顺序后，这一步
可以去掉。

## 白帧判断

旧版按 PNG 文件大小 > 120 KB 判断“已绘制”。现在改为：

1. `e2e-core::capture_rgba` 用 BitBlt + GetDIBits 取窗口像素并解码；
2. `center_non_white_ratio` 取窗口中心 60% 区域（宽高各 20%–80%），
   统计 RGB 三通道都 ≥ 245 以外的像素占比；
3. CLI 只有比例 ≥ `--min-nonwhite-ratio`（默认 0.005）才通过，否则按
   `--settle-ms` 重试，达到 `--max-attempts`（默认 30）仍为白帧就**非 0 退出**。

另外补了 DPI 感知：本进程未声明 DPI 感知时，125% 缩放下 GetWindowRect /
BitBlt 拿到的是 1536 宽的逻辑坐标，而窗口实际是 1920 宽物理像素，截图会裁掉
右侧（菜单栏正好在右侧）。`e2e` 启动时调用
`SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`，并可用
`--window-rect 0,0,1900,1000` 把窗口摆进屏幕内。

## 运行

```powershell
# 只构建 e2e 工具（独立 workspace，不会碰主应用的编译产物）
cargo build --manifest-path tools\e2e\Cargo.toml

# 跑三条用例
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1
# 或 pwsh 7：
pwsh -File tools\e2e\cases.ps1
```

脚本输出 `docs/e2e/{startup,menu,settings}.png`，以及同名 `.log`
（e2e 的 `center_nonwhite` 与退出码信息）。用例失败时脚本退出码为 1。

## 本次运行结果（2026-12-05 01:06）

`powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1` 退出码 **0**：

| 用例 | PNG | 大小 | 中心非白比例 | 画面 |
|---|---|---|---|---|
| `startup` | `docs/e2e/startup.png` | 762,115 B | 1.0000 | README 正文 + 标签栏 + 菜单栏 + 右侧 Content 面板 |
| `menu` | `docs/e2e/menu.png` | 776,585 B | 1.0000 | 右上角“编辑”下拉（撤销/重做/…/格式化文档），状态栏“已隐藏右侧面板” |
| `settings` | `docs/e2e/settings.png` | 717,123 B | 1.0000 | 居中“设置”模态：主题、保存时格式化、切换主题/格式化保存/关闭 |

截图均为 1900×1000（DPI 感知后的物理像素）。

反例验证（确认白帧不会被放过）：用一个纯白 WinForms 窗口作为目标，
`e2e --title e2e-white-frame --max-attempts 2 --min-nonwhite-ratio 0.005`
连续两次得到 `center_nonwhite=0.0000`，退出码 1，报错
“连续 2 次截图为白帧”。

工具单测：`tools/e2e-core` 10 passed（含 3 条像素比例断言）、
`tools/e2e` 的 CLI 测试 2 passed；`cargo build` 0 warning。
