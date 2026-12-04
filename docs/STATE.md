# MyNova 交接状态（2026-12-05，第二轮）

> 新会话开场读这一页，直接从「下一步」执行；不要重新盘点代码。
> 本页所有数字都来自本机实测（命令与输出见各条证据）。

## 构建 / 验证命令

```powershell
cd C:\Users\86545\PycharmProjects\pythonProject3\venv\MyNova
cargo check -p mynova-app                 # 快回路（~1s）
cargo test --workspace                    # 197 passed / 22 套件 / 0 failed / 0 warning
cargo build -p mynova-app                 # 注意 mynova-mcp.exe 可能被 DSH MCP 占用，别用 --workspace
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1          # 9 用例
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -Only folding,git,multicursor
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\recovery.ps1       # 恢复 3 路径
```

- E2E 工具：`tools/e2e`（独立 workspace，依赖 `tools/e2e-core`）；截图在 `docs/e2e/`。
- 桌面互斥锁：`%TEMP%\mynova-desktop-e2e.lock`；两条 E2E 不要并发。
- 启动打点：`MYNOVA_DEBUG_START=1`；**状态通道**：`MYNOVA_DEBUG_STATE=1` 每帧一行
  `STATE {json}`（gutter/cursors/lines/folded/git/modified/commit_modal/status）。
- 白帧比例在深色主题下恒为 1.0，**不能**用来判断"画面是否被裁"；新用例靠 STATE 断言。

## 已完成（2026-12-05 本轮，全部有证据）

- 编辑器核心：多光标（含拖拽按列广播）、查找替换、编码/换行、撤销 diff、折叠核心 `python_fold_ranges`。
- UI：菜单/子菜单/禁用态/Alt 助记符、活动栏、右侧 Content 面板+图标栏、clip_right 顶点裁剪、
  设置面板（**键盘 ↑↓/Tab/Enter/Esc + 鼠标**，模态期间按键不进正文）、
  代码折叠（可见行映射 + 行号槽 `-`/`+` 标记 + 点击折叠 + 菜单/命令）。
- Git：`app/src/git.rs` status/diff/commit；**提交模态真正可用**（字符/空格/退格/Enter/Esc）；
  状态栏 `⎇ 分支 ±N`；非仓库时直接提示、不打开模态。
- 多光标：**打字/空格/IME 都走 `insert_text_multi`**（所有光标同时插入、一步撤销）；
  **Alt+点击**在点击处加光标（不移动主光标）。
- 修复：多光标时 `renderer.rs` 主光标准星 `cur - line.start_char` 下溢 panic；
  E2E 的 `click_at` 以前不移动鼠标（点不到目标），改为 `SetCursorPos` + 按下/抬起。
- P0-02 决策：保留顶点裁剪（不引入 GPU scissor），语义由 `clip_rect_width()` 单测锁住，
  理由见 `docs/e2e/README.md`「P0-02 裁剪决策」。
- E2E：**12/12 PASS（退出码 0，约 3m10s，2026-12-05 02:43–02:46）**：
  startup/menu/settings/find/terminal/panel + folding（行号 1→5）+ git（%TEMP% 临时仓库提交）
  + multicursor（两行同改 + 一步撤销）+ settingskeys（模态吞键 + 键盘切格式化保存）
  + altclick（Alt+点击 → `cursors=[0,2]`，两行同改）+ foldclick（点行号槽 → 行号 1..6，再点 1..8）；
  截图与 `*.app.log` 在 `docs/e2e/`。
- 崩溃恢复 E2E：`recovery.ps1` **3/3 PASS（2026-12-05 02:21，退出码 0）**——
  自动备份（`.bak` 68 B + meta 1 个）/ 恢复回调（标题含「恢复副本」）/ 清空备份（4→0）。
- 测试：**199 passed**（+2：设置导航 `setting_step`、折叠标记范围），22 套件，0 failed，0 warning；
  `tools/e2e` CLI 3 passed。

## 下一步（按顺序，别扩展）

1. `folding` 用例只断言了 `STATE.gutter`；如要做像素级断言，先给 e2e 增加
   "指定矩形内非背景色比例"检查（否则 P0-02 的 GPU scissor 永远无法自动验收）。
2. Alt+点击的**选区广播**（Alt+拖拽按列选）还没有 E2E：补 `--click-modifiers ALT` 的
   按下-拖动-抬起序列，断言 `extra_selections`。
3. 已知缺陷（未修，先登记）：撤销到保存点时 `is_modified` 不回退（标题仍带 `*`）；
   查找防抖到期后不主动 `request_redraw()`（`find` 用例仍需点一下正文）。
4. `git::diff` 还没接到 UI（「与磁盘比较」走的是 fileio 文本比较）；接上后补逐块对比截图。
5. 改了备份/恢复（`backup.rs`、`gui.rs` 的 poll_backup）后重跑 `recovery.ps1`；
   改了窗口/按键路径则重跑 `cases.ps1`（12 条）。

## 已知坑

- `Add-Type` PowerShell 嵌套类型/多行替换不可靠：改文件用 edit 工具，改后 grep 验证。
- `cases.ps1` 必须保持 **UTF-8 BOM**（PowerShell 5.1 否则按 ANSI 读中文）；用 edit 工具改完要补 BOM。
- PowerShell hashtable 上取不存在的 key 用 `$h['Key']`，别用 `$h.Key`——后者会掉到
  Hashtable 的 .NET 属性（`$step.Keys` 曾拿到 `KeyCollection` 当 `--keys` 传下去）。
- 原生命令（git 等）的 stderr 在 `$ErrorActionPreference='Stop'` 下会变成终止性错误，
  脚本里用 `2>$null`，别用 `2>&1`。
- 多光标时 `cursor_here` 由额外光标置真，画主光标准星前必须用 `caret_col()` 判边界。
- 行号槽宽度只有 `Renderer::gutter_width()` 一个公式；改它要同步
  `text_origin_x`/`caret_point`/`build_vertices`（三处都调它，别再抄常数）。
- E2E 必须隔离 `MYNOVA_BACKUP_DIR`（`cases.ps1` 已指到 %TEMP%）：用户真实备份会弹
  「恢复最近备份」并吞掉按键，实测串到旧文件。
- `cargo build --workspace` 会因 `mynova-mcp.exe` 被占用失败；用 `-p mynova-app`。
- 不要用 `Set-Content` 改 README/HACKING（会改 BOM/换行，产生整文件 diff）；用 edit 工具。
