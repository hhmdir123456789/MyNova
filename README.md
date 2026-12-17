# MyNova

> ⚠️ **未签名构建 / Unsigned build**：个人开发者没有代码签名证书，Windows SmartScreen 可能提示
> “未知发布者 / Unknown publisher”。请点 **更多信息 → 仍要运行**（More info → Run anyway），
> 或从源码 `cargo build --release` 自行构建；源码完全可审计，不包含恶意代码。
> **本项目是原型，不是生产 IDE，请勿用于关键生产环境。**
>
> [English summary](README_EN.md) · [License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)

一个用 **Rust + wgpu 22** 写的原生 Python 编辑器原型。
能打开文件夹、多标签编辑、Python 语法高亮、查找与项目搜索、撤销重做，并保存到磁盘。

> 这不是成品 IDE，也不是"比 PyCharm 更优秀"的东西。
> 仓库早期的宣传语与代码不符，已在 0.6.0 全部更正（见文末"关于旧 README"）。

![MyNova 语法高亮截图](docs/editor-syntax.png)

## 现在真的能做什么

| 能力 | 状态 | 证据 |
|---|---|---|
| 打开 / 编辑 / 保存 UTF-8 文件 | ✅ | 命令行参数打开；Ctrl+S 写回 |
| 中文、Emoji 按字符编辑 | ✅ | `crates/mynova-core/tests/core_tests.rs` |
| wgpu 绘制窗口与文字 | ✅ | 截图；每帧生成顶点 |
| 行号栏、光标准星、选区高亮、当前行高亮、状态栏 | ✅ | `docs/editor-dark.png`、`docs/editor-selection.png` |
| Python 语法高亮（关键字/字符串/注释/数字/内置/装饰器） | ✅ 行级 | `docs/editor-syntax.png`；`syntax.rs` 11 个测试 |
| 查找栏（输入即搜、全部命中高亮、Enter/Shift+Enter 跳转；大文件防抖到期自动重绘） | ✅ | `docs/e2e/find.png`（E2E 全程无点击，`STATE.find.total=42`） |
| 编码/换行保留（UTF-8/BOM/UTF-16/GBK，LF/CRLF） | ✅ | `fileio` 单测 + GBK 落盘字节一致 |
| 原子保存 + 外部修改拒绝 + 大文件/二进制拦截 | ✅ | `fileio` 单测 |
| 关闭未保存提示（保存并退出/不保存/取消） | ✅ | `docs/editor-close-prompt.png` |
| 撤销内存预算（步数 + 64MB 上限淘汰） | ✅ | `undo_memory_budget_evicts_oldest` |
| **撤销 diff**（区间 `Edit` 栈：`apply`/`revert`，不再整篇快照） | ✅ | 6 个撤销 diff 单测；criterion 对比见下 |
| **替换 UI**（Ctrl+H，Tab 切换字段，Enter 单次，Shift+Enter 上一个，Ctrl+Enter 模态确认） | ✅ | `docs/editor-replace.png`、`docs/editor-replace-modal.png` || **top 实测**（WSL Alpine，`wsl -d Alpine -- top`） | ✅ | `docs/editor-top.png` |
| 多标签页（点击/Ctrl+Tab 切换、Ctrl+W 关闭、独立撤销历史；**右键菜单：关闭其他/关闭右侧/固定标签**） | ✅ | `docs/editor-tabs.png`、`docs/editor-tabs-modified.png` |
| 文件树侧栏（展开/折叠、点击打开；**按扩展名显示 Py/{} /M 等图标**；右键菜单/新建/重命名/删除/刷新；**设置页可切换左/右位置并持久化**） | ✅ | `docs/e2e/treeops.png`、`docs/e2e/sidebar-settings-right.png`、`docs/e2e/sidebar-right.png`、`docs/e2e/sidebar-right-persisted.png` |
| 项目搜索（跨文件 grep、结果显示在侧栏、Enter 跳转；文件内容按 mtime 缓存） | ✅ | `docs/editor-search.png` |
| 运行当前文件（F5 → 底部输出面板，stdout/stderr/退出码） | ✅ | `docs/editor-run.png` |
| LSP 诊断（F8 面板，错误/警告分级） | ✅ | `docs/editor-lsp.png` |
| LSP 定义跳转（F12） | ✅ | `docs/editor-lsp-definition.png` |
| LSP 补全弹层（Ctrl+Space，↑↓ 选择、Enter/Tab 插入） | ✅ | `docs/editor-completion.png` |
| **WASM 沙箱**（命令面板「WASM 沙箱」：Wasmtime 29 + 燃料上限 + 无 WASI，只暴露 mynova.log） | ✅ | `docs/e2e/wasm.png` |
| **Notebook**（命令面板「Notebook 演示 / Notebook：打开」：解析 nbformat 4、持久 Python 内核；可打开真实 `.ipynb` 或 py:percent `.py`，面板列出 cell、↑/↓ 选择 + Enter 执行、Shift+Enter 运行并下一格、Alt+↑/↓ 移动 cell，F2 内联编辑后 Ctrl+S 写回，可增删 cell、另存 `.py` / 导出 `.ipynb`，外部修改自动重载，富输出走白名单（PNG 可导出/缩略图/wgpu 纹理（含 mipmap）在面板底部独立行内嵌，HTML 表格按 CJK 宽度对齐，JS 丢弃），可启动/关闭本地内核服务供 MCP 共享（token 只打印到 stdout）；`MYNOVA_NOTEBOOK` 指定或文件对话框） | ✅ | `docs/e2e/notebook.png`、`notebookopen.png`、`notebookpercent.png`、`notebooksavepy.png`、`notebookexport.png`、`notebooksidecar.png`、`notebookcells.png` |
| **SSH 远程**（命令面板「SSH 演示 / SSH：读取远程文件」：复用系统 OpenSSH 执行命令、把远程文件 cat 成本地副本编辑） | ✅ | `docs/e2e/ssh.png`、`docs/e2e/sshread.png` |
| **DAP 调试**（F9 断点/断点列表、条件断点/清除、线程列表切换、调用栈/变量、Watch/Evaluate、异常过滤器、重启、`attach`（`MYNOVA_DAP_LISTEN` + 目标 `debugpy --connect`）+ `MYNOVA_DAP_TCP` TCP transport、`debug start/continue/step/stop`、底部调试面板） | ✅ launch 路径真实 debugpy；attach 仅 mock | `docs/e2e/debug-real.png`（debugpy 1.8.22）；mock 适配器 `tools/mock_dap.py` 用于默认套件 |
| **PTY 终端**（F6 聚焦/退出；持久 shell，`cd`/环境变量跨命令保留） | ✅ | `docs/editor-pty.png` |
| 鼠标编辑（点击定位、拖拽选择、滚轮滚动） | ✅ | `docs/editor-mouse-select.png`、`docs/editor-mouse-scroll.png` |
| 双击选词 / 三击选行 / 右键菜单（复制/剪切/粘贴/全选） | ✅ | `docs/editor-triple-click.png`、`docs/editor-context-menu.png` |
| **ANSI 终端**（网格、前景/背景色、备用屏 1049、区域滚动、宽字符两列） | ✅ | `docs/editor-ansi-colors.png`、`docs/editor-ansi.png` |
| **全屏 TUI 实测**：Git 自带 vim 9.1 在 PTY 里正常显示/编辑/保存 | ✅ | `docs/editor-vim.png` |
| 终端历史回看（Shift+PgUp/PgDn，2000 行） | ✅ | `docs/editor-scrollback.png` |
| 终端随窗口调整 PTY 列数（行数随面板高度） | ✅ | 代码 + `Screen::resize` 单测路径 |
| 终端宽字符按 cell 列选区复制 | ✅ | `absolute_text_handles_wide_char_cells` |
| 终端滚轮回看 + 拖选复制（Ctrl+C） | ✅ 基本 | `selection_text` 单测；鼠标路径未截图 |
| 跨回看选中（绝对行坐标） | ✅ | `absolute_text` 单测 |
| 鼠标上报（1000/1002/1003/1006） | ✅ 基本 | 编码/解析单测；未与真实 TUI 联调 |
| 水平滚动条（可拖动） | ✅ | `docs/editor-hscrollbar.png` |
| 侧栏拖宽（分隔线拖动；左/右两侧都可拖） | ✅ | 代码 + `clamp_sidebar_width` / `sidebar_divider_hit` 单测 |
| **真实 pyright 联调**（诊断/定义/补全） | ✅ | `docs/editor-pyright.png`、`docs/editor-pyright-def.png` |
| 光标移动 / Shift 选择 | ✅ | 方向键、Home/End、PageUp/PageDown |
| 撤销 / 重做 | ✅ | 区间 diff：键入 → Ctrl+Z → 保存后文件还原；单测覆盖插入/删除/选区/整行/全文替换 |
| 替换 | ✅ | Ctrl+H 替换栏（Tab 切字段、Enter 单次、Ctrl+Enter 全部）；`docs/editor-replace.png` |
| **与磁盘比较 / git diff**（Git 仓库里显示 `git diff` patch，非仓库退回文本 diff） | ✅ | `docs/e2e/gitdiff.png` |
| Tab 缩进 / 回车保持缩进 | ✅ | 手动验证 + 截图 |
| 长文件滚动 | ✅ | `docs/editor-long.png`（120 行文件滚到第 51–76 行） |
| 中文 IME 上屏 + **内联预编辑** | ✅ | 接 `Ime::Commit`/`Ime::Preedit`；预编辑画在光标处（半透明底 + 下划线），`docs/e2e/ime.png` |
| **代码折叠**（行号槽 `-`/`+` 标记、点击折叠，Python 缩进块；菜单/命令同款） | ✅ | `docs/e2e/folding.png`（行号 1→5）、`docs/e2e/foldclick.png` |
| **正文 GPU scissor**（正文/覆盖层拆 3 次 draw call，只裁正文右边界） | ✅ | `docs/e2e/scissor.png`；`SCISSOR body=… clip=…` + 区域 ink 断言 |
| **设置模态键盘**（↑↓/Tab 选择、Enter/Space 执行、Esc 关闭，模态期间按键不进正文；4 个按钮：切换主题 / 格式化保存 / 侧栏位置 / 关闭） | ✅ | `docs/e2e/settingskeys-*.png`、`docs/e2e/sidebar-settings-right.png` |
| **Git 提交**（命令面板「Git 提交」→ 模态输入信息 → 状态栏 `⎇ 分支 ±N` 刷新） | ✅ | `docs/e2e/git.png`；E2E 在 `%TEMP%` 临时仓库里提交并断言 `git log` |
| **多光标输入 / 一步撤销**（「添加光标向下」、**Alt+点击** 或 **Alt+拖拽列选**；所有光标同时插入，Ctrl+Z 一次还原；**Ctrl+Shift+L 选中全部同名标识符**） | ✅ | `docs/e2e/multicursor-typed.png`、`docs/e2e/altclick-typed.png`、`docs/e2e/altdrag-typed.png` |
| 全部 crate 都有实现（LSP / 终端 / DAP / Notebook / WASM / SSH） | ✅ | 各 crate 单测 + `docs/e2e/` 截图；见 HACKING 3.27–3.33 |


> **字体兜底**：系统里找不到中文字体时，程序会使用内置的 **DM HeiSong Pixel**（中文）+
> **DejaVu Sans Mono**（ASCII/标点），不会再因为缺字体直接退出。如需换字体，设置
> `MYNOVA_FONT=<路径>`；测试内置字体可设 `MYNOVA_FORCE_EMBEDDED_FONT=1`。## 安装（Windows）

- 安装包：`dist\MyNova-Setup-0.7.1.exe`（Inno Setup，**per-user** 安装到 `%LOCALAPPDATA%\Programs\MyNova`，自带卸载）
- 便携版：`dist\MyNova-0.7.1-portable.zip`（解压后直接运行 `mynova-app.exe`）
- 重新生成：`pwsh -File scripts\build_installer.ps1`（先 `cargo build --release`，再用本机 Inno Setup 6 的 `ISCC.exe` 编译）

安装包包含：`mynova-app.exe`、`mynova-mcp.exe`、`tools\notebook_kernel.py`、README/HACKING。
## 快速开始

要求：Rust 1.75+；Windows（MSVC）或 Linux/macOS 对应窗口系统；支持 DX12 / Vulkan / Metal 的 GPU。

```bash
cargo build --release --bin mynova-app
cargo run --release --bin mynova-app -- README.md
cargo run --release --bin mynova-app -- path/to/project   # 打开文件夹
cargo test --workspace        # 325 passed（2026-12-18）
pwsh -File tools\docs_check.ps1 -Write   # 同步 README/STATE 的测试数与 E2E 用例数
```

字体：优先用系统 `simhei.ttf` / `msyh.ttc` / `consola.ttf`；都不存在时启动会报错退出。
`fonts/` 目录可以放 `NotoSansSC-Regular.ttf` 作为兜底。

LSP：安装 `pyright`（`npm i -g pyright`）或 `pylsp`（`pip install python-lsp-server`）后
自动发现；也可 `MYNOVA_LSP="python -m pylsp"` 指定。仓库里的 `tools/mock_lsp.py`
用于协议自测（固定返回两条诊断和一处定义）。真实 pyright 已用 Node 版
（`node .../pyright/langserver.index.js --stdio`）验证过诊断/定义/补全。

top（WSL）：Windows 原生 top 在 ConPTY 下不可用，用一键脚本导入 Alpine：

```powershell
powershell -ExecutionPolicy Bypass -File scripts\import-wsl-alpine.ps1
# 然后在 MyNova 终端执行：wsl -d Alpine -- top
```

启动时会做自检并打印一行 `🧪 自检: WSL Alpine 可用/不可用`（可用 `MYNOVA_WSL_DISTRO` 改发行版名）。

版本控制：`git init` 已完成，提交历史见 `git log`。

### 快捷键

| 按键 | 功能 |
|---|---|
| Ctrl+N / O / S | 新建 / 打开 / 保存 |
| Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y | 撤销 / 重做 / 重做 |
| Ctrl+C / V / X / A | 复制 / 粘贴 / 剪切 / 全选 |
| Ctrl+F | 打开查找栏（Enter 下一个 / Shift+Enter 上一个） |
| Ctrl+G | 跳转到行（输入行号，Enter 确认 / Esc 取消） |
| Alt+C / Alt+W（查找栏内） | 切换区分大小写 / 全词匹配 |
| 括号匹配 | 光标处/前一个括号高亮（全文栈匹配，≤20 万字符） |
| Ctrl+H | 查找 + 替换（Tab 切字段，Enter 替换当前，Shift+Enter 上一个，Ctrl+Enter 确认全部） |
| Enter / Shift+Enter（查找栏内） | 下一个 / 上一个命中 |
| Ctrl+Tab / Ctrl+Shift+Tab | 下一个 / 上一个标签页 |
| Ctrl+W | 关闭当前标签页 |
| Ctrl+Shift+O | 打开文件夹（文件树） |`n| Ctrl+Shift+L | 选中所有匹配的标识符（多光标同步编辑） |
| Ctrl+B | 显示 / 隐藏侧栏 |
| Ctrl+Shift+F | 项目搜索（侧栏输入，Enter 打开命中） |
| F5 | 运行当前 Python 文件（输出到底部面板） |
| F8 | LSP 诊断面板（当前文件） |
| F9 | 切换当前行断点（调试会话中同步给 DAP 适配器） |
| F12 | LSP 跳转到定义 |
| Ctrl+Space | LSP 补全弹层（↑↓ 选择，Enter/Tab 插入，Esc 关闭） |
| F6 | 终端面板聚焦 / 退出（PTY shell，Enter 执行命令） |
| Shift+PgUp / PgDn | 终端回看历史 / 回到最新输出 |
| Shift + 滚轮 | 横向滚动长行 |
| Ctrl+` | 显示 / 隐藏底部输出面板 |
| Ctrl+D | 删除当前行 |
| Ctrl+/ | 切换当前行注释（保留缩进） |
| Ctrl+T | 深色 / 浅色主题切换 |
| Tab / Enter | 缩进四空格 / 换行并保持缩进 |
| PageUp / PageDown | 翻页 |

## 端到端验证记录（2026-12-04）

- `cargo test --workspace` → **325 passed, 0 failed**（2026-12-18），0 warning
- 启动窗口后键入 `abc`，Ctrl+S → 磁盘文件出现 `abc`
- 键入 `abc`，Ctrl+Z，Ctrl+S → 磁盘文件回到原文，没有 `abc`
- 打开 120 行文件，连按 3 次 PageDown → 窗口显示 `LINE 051`–`LINE 076`
- M1 编辑体验：行号栏、光标准星、当前行高亮、状态栏均出现在窗口中；
  `Shift+End` 选中的整行有蓝色底（`docs/editor-selection.png`）
- M2 语法高亮：打开 `.py` 文件后关键字/字符串/注释/数字/内置/装饰器分色
  （`docs/editor-syntax.png`）
- M2 查找栏：Ctrl+F 输入 `def` → 顶栏 `1/2`，全部命中淡黄底，当前命中蓝色选区；
  Enter → `2/2`（`docs/editor-find.png`、`docs/editor-find-next.png`）
- M2 交互回归：查找 → Esc → End → 输入 `XYZ` → Ctrl+S，文件长度 553→556，
  两个 `def` 都保留，`XYZ` 追加在行尾（修复了"选区不折叠导致误替换"的缺陷）
- M3 多标签：命令行同时打开 `.py` 与 `.txt` 两个文件 → 顶栏出现两个标签；
  Ctrl+Tab / 鼠标点击切换生效；在活动标签输入 `Q` 后保存，只有该文件变化，
  另一个文件字节不变；切走再切回后 Ctrl+Z 仍能撤销（撤销历史随标签保留）；
  修改后标题出现 `*`（`docs/editor-tabs.png`、`docs/editor-tabs-modified.png`）
- M3 文件树：命令行以文件夹启动 → 侧栏列出 `docs/`、`lib/`、`main.py`、`notes.txt`，
  点击 `lib` 展开出 `util.py`，点击 `util.py` 在标签页打开；`.git/`、`target/`
  被跳过（`docs/editor-tree.png`）
- M3 项目搜索：Ctrl+Shift+F 输入 `def` → 侧栏显示 `util.py:1`、`main.py:4` 两处命中；
  Enter 打开 `util.py`，↓+Enter 打开 `main.py` 并跳到最后一行命中（状态栏"行 4，列 1"）；
  已打开的文件不会重复开标签（`docs/editor-search.png`）
- M4 运行：F5 运行 `run_demo.py` → 底部面板显示命令、stdout（含中文"中文输出测试"）、
  stderr（橙色）、`[python] 退出码 3`；Ctrl+` 收起面板后编辑区恢复全高（`docs/editor-run.png`）
- M4 LSP 诊断：`MYNOVA_LSP="python tools/mock_lsp.py"` 启动 → 状态栏 `LSP python · 2 诊断`；
  F8 面板显示 `E 行 3:1 mock: 第 3 行有一个错误`、`W 行 1:1 mock: 一条警告`
  （`docs/editor-lsp.png`）
- M4 LSP 定义跳转：F12 → 状态栏"跳转到定义"，光标跳到返回位置（`docs/editor-lsp-definition.png`）
- M4 LSP 补全：Ctrl+Space → 光标下方弹层列出 `mock_func/mock_value/print`，↑↓ 切换、
  Enter 插入；保存后文件首行出现 `mock_func()`（`docs/editor-completion.png`）
- M4 终端：F6 聚焦 → 输入 `echo terminal-ok`、Enter → 面板显示命令、输出
  `terminal-ok`、`[sh] 退出码 0`；Esc 退出后编辑区输入 `a b` 并保存，文件含空格
  （`docs/editor-terminal.png`）
- 鼠标编辑：点击第 4 行第 2 列后输入 `Z` 并保存 → 文件第 4 行变成
  `pZrint("中文输出测试")`（磁盘证据）；拖拽选中第 1–7 行（`docs/editor-mouse-select.png`）；
  滚轮下滚 2 格 → 首行从 1 变成 7（`docs/editor-mouse-scroll.png`）
- 双击/三击/右键：双击选中 `print`；三击选中整行（`docs/editor-triple-click.png`）；
  右键菜单 → 复制 → Ctrl+End → 粘贴 → 保存，文件里该行出现 **2 次**（磁盘证据）
- 横向滚动：超长行按 End → 视图滚到行尾，左侧文本被裁剪（`docs/editor-hscroll.png`）
- PTY 终端：F6 → `cd C:\` → `echo %CD%` → 输出 `C:\`，证明 shell 持久、`cd` 未被重置
  （`docs/editor-pty.png`）
- 真实 pyright：`MYNOVA_LSP="node .../langserver.index.js --stdio"` →
  状态栏 `LSP node · 2 诊断`，F8 显示 `Argument of type ...` 与 `"undefined_name" is not defined`；
  F12 从第 5 行 `add` 跳到 `def add`（`docs/editor-pyright.png`、`docs/editor-pyright-def.png`）；
  Ctrl+Space 弹出 `__name__/__loader__/...` 真实补全列表
- 截图：`docs/editor-syntax.png`、`docs/editor-find.png`、`docs/editor-selection.png`、
  `docs/editor-long.png`

自动化测试按键时设 `MYNOVA_IME=0`：Windows 开着 IME 时按键会被送进 IME，
winit 只给出 `Named(Process)`；关闭后才是 `Character("a")`。
`MYNOVA_DEBUG_KEYS=1` 会打印原始按键事件，便于排查。

## 架构

```
crates/
├── mynova-core/      # Rope（字符索引）、Editor、Selection、History、Search —— 有实现有测试
├── mynova-gpu/       # wgpu surface / 管线 / 字形图集 / 文本顶点 —— 有实现
├── mynova-app/       # 事件循环 + 多标签 + 文件树/搜索（explorer.rs）+ 运行面板（runner.rs）+ 词法着色
├── mynova-editor/    # core::Editor 的薄封装 —— 有测试
├── mynova-lsp/       # LSP 客户端（JSON-RPC over stdio、诊断/跳转/重命名）
├── mynova-debug/     # DAP 客户端（分帧/断点/调用栈/变量）
├── mynova-notebook/  # nbformat 4 解析 + 持久 Python 内核
├── mynova-remote/    # SSH（复用系统 OpenSSH 客户端）
├── mynova-wasm/      # WASM 沙箱（Wasmtime 29、燃料上限、无 WASI）
└── mynova-terminal/  # PTY + ANSI 屏幕模型
```

索引约定：`mynova-core` 里所有"位置"都是**字符下标**（`Rope`、`Cursor.pos`、
`Selection`、`SearchResult`）。`Rope` 内部是 UTF-8 `String`，只在 `byte_index()`
里做字节换算。**不要**把 `str::len()`（字节数）当字符数用——这是旧版本光标
错位、中文 panic 的根源。

## 已知限制（不要当成已实现）

- 语法高亮只支持 Python，且是**行级**：跨行三引号字符串不会整体着色；
  没有语义分析，函数/变量名颜色是启发式的
- 替换确认是键盘/鼠标模态框：Tab/←/→ 切换，Enter 确认，鼠标点按钮；Esc 取消
- 编码自动按 BOM/UTF-8/GBK 判定；可用命令面板「编码：UTF-8/GBK/UTF-16」强制重开当前文件（仍不支持另存为其他编码）
- 外部修改时保存会弹出「覆盖 / 重载 / 取消」模态（`conflict_modal`；原文档写"没有选择框"已过时）
- 超过 20MB 或含 NUL 的文件拒绝打开；关闭时"保存并退出"对没有路径的新文件会报错并取消
- 撤销记录区间 diff（`Edit { start, removed, inserted }`），不再是整篇快照；
  预算按旧/新文本字节数累计（200 步 / 64MB），大文件仍受这两个上限约束
- 标签支持拖拽重排与 × 关闭；侧栏可拖宽；文件树可新建/重命名/删除/刷新，
  也可右键文件树条目打开同样操作的菜单
- 项目搜索默认忽略大小写、子串匹配；命令面板可切换「区分大小写 / 全词匹配 / 正则」，
  命中上限 200↔1000 可切；只搜常见文本扩展名；Content 面板显示命中行 ±1 行上下文
- 侧栏文件树最多 2000 行，超出的条目不会显示
- 补全：弹层显示 `label + detail`（签名/类型），选择时状态栏显示 detail/文档首行
  （去掉 Markdown 标记）；按前缀过滤；Ctrl+Space 手动触发，`.` 或标识符 ≥2 字符后
  250ms 自动触发；snippet 会展开 `${n:label}`/`${n|a,b|}`，Tab 依次跳到
  下一个占位符（到最后一个后结束）；服务器只给 `name()` 时按 detail 签名生成参数占位符（有默认值时占位符文本就是默认值）
- 调试线程面板支持 ↑↓ 选择、Enter 切换线程；运行记录支持 Delete 删除单条、`导出运行记录` 写到 `.mynova/exports/`；方案面板支持 `导出方案`；`导出目录` 列出 `.mynova/exports`
- 调试 `attach` 已支持真实 debugpy：`MYNOVA_DAP_LISTEN=host:port` 让 adapter 监听，
  目标进程用 `debugpy --connect host:port` 连过来（adapter 的 `connect` 模式实际不可用）；
  用 `MYNOVA_DAP_TCP` 可走 TCP DAP transport；自动化用例 `debugattachreal`（opt-in）已通过 `tools/attach_wait.py` 等待监听就绪
- 代码操作只有 `重命名符号`（LSP workspace edit）和 `格式化文档`（black/ruff）；没有
  quick fix / code action、hover、签名帮助，也没有跨文件诊断列表
- 默认不会自带 LSP 服务端：需自行安装 `pyright` / `pylsp`，或用 `MYNOVA_LSP="命令 参数"`
  指定；`tools/mock_lsp.py` 只用于验证协议，不是真的语言服务器
- 诊断只覆盖当前文件，没有跨文件问题列表
- LSP 请求有超时（initialize 10s / definition 4s / completion 3s）；服务端进程退出会被检测并自动重启，但重启后不会主动补发未完成的请求

- 终端只有 PTY 实现：PTY 创建失败时只提示错误，没有独立的“命令面板”回退模式；
  交互式程序可用（vim 9.1 实测），非 UTF-8 输出可能乱码
- 运行用 `python`（可用 `MYNOVA_PYTHON` 覆盖），非 Python 文件也会按 Python 解释
- 每帧重新生成可见行顶点，无排版缓存；只画可见行
- 字形图集 1024×1024，装满后新字不画（不 panic）
- 撤销历史上限 200 步，编辑粒度是每次按键
- 鼠标只支持点击/双击选词/三击选行/拖拽/滚轮：没有右键菜单之外的鼠标手势、光标形状变化
- 右键菜单只覆盖编辑区的复制/剪切/粘贴/全选；侧栏、标签栏没有右键菜单
- 横向滚动靠光标跟随、Shift+滚轮或拖动正文底部滚动条；没有横向迷你地图
- ANSI 终端支持字符网格、SGR 前景/背景色、光标上下左右/H/f、清屏/清行、
  滚动区域（DECSTBM `r`、`S`/`T`）、备用屏（1049/1047/47）、宽字符双列；
  鼠标上报（1000/1002/1003/1006）已实现但未与真实 TUI 联调、组合字符/Emoji 宽度是近似值；
  终端行数由固定面板高度决定（当前 9 行），列数随窗口宽度重算；历史回看最多 2000 行
- 水平滚动条可点击/拖动；侧栏拖宽范围 170–420px，没有双击复位
- 真实 pyright 是本地 `npm install` 的 Node 版，未随项目分发；用户需自行安装
- top 需要 WSL：`wsl -d Alpine -- top`；Windows 原生 MSYS2 版在 ConPTY 下仍不可用
- PTY 终端：`python ansi_color.py` 输出 `RED/GREEN/CYAN` 按 SGR 上色、`2J/H` 清屏后
  只留新内容（`docs/editor-ansi.png`、`docs/editor-ansi-clear.png`）
- 水平滚动条：长行 End 后滚动条出现在正文底部、thumb 靠右（`docs/editor-hscrollbar.png`）；
  拖动换算有 `scroll_for_drag` 单测；侧栏拖宽有 `clamp_sidebar_width` +
  `sidebar_drag_sequence_hits_and_clamps` 离屏单测（±4px 命中、170–420 夹紧）
- ANSI 增强：`ansi_v2.py` 输出红/蓝背景块、中文宽字符、亮黄，截图见
  `docs/editor-ansi-colors.png`；备用屏/区域滚动/宽字符/DSR 有 5 个单测
- vim 实测：`"C:\Program Files\Git\usr\bin\vim.exe" vim_test.txt` → 文件内容、`~` 行、
  状态行、命令行全部可见；`iVIM-OK ` + `:wq` 保存后磁盘内容变化
  （`docs/editor-vim.png`）；插入列位置是 viminfo 恢复上次光标，不是终端错位
- 回看：`scroll_demo.py` 输出 25 行后 Shift+PgUp 两次 → 标题显示"回看 18 行"，
  面板显示 `scroll-line-00..08`（`docs/editor-scrollback.png`）；Shift+PgDn 回到底部
- 终端选中：`selection_text` 覆盖单行/跨行/越界截断 4 种情况；鼠标拖选与 Ctrl+C
  复制路径尚未截图验证（宿主窗口抢焦点）
- top：MSYS2 `procps-ng 4.0.7` 已解包到 `top-pkg/bin`，`top --help` 可运行，
  但在 MyNova 的 ConPTY 里执行后立即退出、无输出，**未跑通**（TERM=xterm、-d 1 都试过）
- top（WSL）：Tsinghua 镜像下载 Alpine minrootfs（3.5MB）→ `wsl --import Alpine` →
  MyNova 终端执行 `wsl -d Alpine -- top`，CPU/负载/进程表正常刷新（`docs/editor-top.png`）
- 替换：`foo bar foo` → Ctrl+H → 查找 foo → Tab → 替换 X → Enter → 保存为
  `X bar foo`；Ctrl+Enter → 保存为 `X bar X`（磁盘证据）
- 替换确认：Ctrl+Enter 弹出居中模态框（背景压暗，确认/取消两个按钮）；
  Tab/←/→ 切换，Enter 执行，Esc 取消；鼠标点"确认"直接执行（点"取消"关闭）。
  取消后文件仍为 `foo bar foo`，确认后保存为 `X bar X`
  （`docs/editor-replace-modal.png`；鼠标路径已实测）
- 启动自检同时常驻状态栏右侧：`WSL Alpine 可用 / 不可用（top 需导入）`
- P0 数据安全：GBK + CRLF 文件打开后 Ctrl+S，18 字节内容与保存前**逐字节一致**；
  关闭有未保存修改的窗口会弹三按钮模态框，Esc 取消后进程仍存活；
  原子保存/外部修改拒绝/二进制检测/undo 内存上限均有单测
- 跨回看选中：`absolute_text((0,0),(1,5))` 取到 `line-0\nline-1`（历史+当前屏）；
  鼠标上报：1000/1002/1003/1006 解析与 X10/SGR 编码有单测
- 没有多窗口；自动备份/崩溃恢复已实现（`backup.rs` + 启动恢复模态/恢复副本）
- 从未做过性能测量：旧文案里的"10 万行 120 FPS / 45 MB 空载"不可引用

## 关于旧 README（请知悉）

旧 README 的"500 个防护测试、10 个 crate、4 大核弹级缺陷已永久封锁"不成立：

- 真实测试数曾是 0；`mynova-app/tests/` 里只有一组永远 `Ok(())` 的占位
  "混沌测试"，按套件算共 7 个，却打印 "430/500"。该目录已删除。
- 10 个 crate 里 6 个只有 3–6 行占位；LSP 守卫、SSH 双通道、DashMap 图集、
  SIMD 字素索引等均未实现。
- `Cargo.toml` 曾把 `default-members` 写进 `[workspace.dependencies]`，
  导致 `cargo build` 连解析都失败。

现在 README 只写能验证的事。新增功能请同时补测试（禁止 `assert!(true)`），
并更新上面的状态表。

## P1 进度（9–24）

- 已完成：9 DPI、11 AltGr、12 IME 预编辑（状态栏）、13 终端焦点、14 PTY resize、15 宽字符选区、16 终端粘贴、17 PTY 回收、18 LSP 超时/自动重启、20 symlink 跳过、22 缩进/注释/跳行/括号匹配。
- 10 字体回退：fallback（seguisym/seguiemj）已生效，`▸ ✓ ★ ☑ 中文` 不再方框（`docs/editor-fallback.png`）；图集满时清空重建，未做压力测试。
- 待完成：10 的 atlas 淘汰压测、19 搜索选项/性能、21 watcher 与文件操作、23 设置/会话持久化、24 菜单/命令面板。
## P1 收尾状态（10/19/21/23/24）

- 10 字体回退：seguisym/seguiemj fallback 生效，符号不再方框；atlas 满时全清重建，未压测。
- 19 搜索：大小写/全词/正则（Alt+C/Alt+W/Alt+R）；>2000 字符防抖 120ms；同 query+长度复用结果；结果封顶 10000 并提示。
- 21 文件：F2 重命名、Delete 删除确认、Ctrl+Shift+N 新建；2 秒轮询外部修改，状态栏提示；保存冲突弹"覆盖/重载/取消"。
- 23 会话：settings.json 保存主题、标签、最近文件、窗口尺寸、保存时格式化、侧栏位置（`sidebar_right`，默认左）；不恢复窗口位置。
- 24 命令面板：Ctrl+Shift+P 过滤/↑↓/Enter；"关于 MyNova"弹模态框；顶部菜单未做。E2E 截图 `docs/editor-palette.png`。
## 验证状态（P1）

- ✅ 有专项测试或截图：10（符号 fallback 截图）、14（`MYNOVA_PTY_TEST=1` 集成测试，cmd `mode con` 读到 12×90）、15（宽字符选区单测）、19（选项/正则/防抖单测）、21（外部修改 + 冲突框截图）、22（缩进/注释/跳行/括号单测）、23（session 往返单测）、24（命令面板截图）。
- ⚠️ **实现但未专项验证**（诚实降级，不阻塞发布）：9 DPI 跨屏、11 AltGr 国际键盘、13 点击切换终端焦点、16 终端 Ctrl+V、17 PTY 回收时序、18 LSP 崩溃自动重启。这些只有代码路径与整体编译/测试通过，没有对应场景的 E2E。
- 已知简化：10 atlas 满时全清重建（未压测）；12 预编辑只显示在状态栏；19 无索引（全文扫描 + 防抖）；23 不恢复窗口位置；24 顶部菜单已实现（常用项）。
## 性能基线（criterion，2026-12-04）

命令：cargo bench -p mynova-core --bench editor_bench -- --sample-size 10 --warm-up-time 0.2 --measurement-time 1

| 基准 | 中位数 |
|---|---|
| search foo / 2000 行 | ~436 µs |
| 插入 1 字符 / 200 行（固定文档，区间 Edit 入栈） | ~18.9 µs（改动前整篇快照 ~119.6 µs） |
| undo 入栈 / 500 行 | ~28.5 µs（改动前整篇快照 ~339.4 µs） |
| undo + redo / 500 行 | ~63.4 µs |
| 行首查找 / 5000 行 | ~45.9 µs |

说明：插入/undo 用 `iter_batched` 固定文档；撤销改成区间 diff 后，插入与入栈成本
降为原来的 1/6～1/12，且不再随文档大小线性增长。搜索与行首查找本轮未改代码，
数值随机器状态波动（同一命令两次测量相差约 7%）。行首查找仍受线性索引影响。
## MCP server（mynova-mcp）

把方案管理、任务执行和 Notebook cell 操作暴露给 Agent：

```powershell
cargo build -p mynova-mcp
# stdio，JSON-RPC 2.0 按行；无参数
target\debug\mynova-mcp.exe
```

工具：

| 工具 | 参数 | 行为 |
|---|---|---|
| scheme_list | root | 列出 `<root>/.mynova/schemes` 的 id/title/status/updated_at |
| scheme_get | root, id | 返回方案完整 JSON |
| task_run | root, command, scheme_id? | 在 root 执行白名单命令，返回 stdout/stderr/exit_code/duration，并写 `.mynova/runs` |
| notebook_cells | root?, path | 列 cell（index/kind/lines/chars/preview） |
| notebook_read_cell | root?, path, index | 读单个 cell 源码 |
| notebook_edit_cell | root?, path, index, source | 改源码并按 `.py`/`.ipynb` 格式原子写回 |
| notebook_run_cell | root?, path, index | 新内核顺序执行 0..=index 的 code cell（确定性前缀），输出写 sidecar |
| notebook_run_all | root?, path | 新内核执行全部 code cell，输出写 sidecar（GUI 自动载入） |
| notebook_outputs | root?, path | 读 `.mynova/notebook/<stem>/outputs.json` sidecar |\n| notebook_gui_run_cell | index（port/token 可省） | 连 GUI 本地内核服务（`Notebook：启动本地内核服务`）；port/token 依次取参数、`MYNOVA_NOTEBOOK_IPC*` 环境变量、`.mynova/notebook/ipc.json`（bundle 已配 `MYNOVA_NOTEBOOK_IPC_FILE`） |

说明：`path` 相对路径按 `root` 解析；`notebook_run_*` 使用 `MYNOVA_PYTHON`（默认 python）
和 `tools/notebook_kernel.py`（可用 `MYNOVA_NOTEBOOK_KERNEL` 覆盖）；`notebook_edit_cell`
保留原格式（`.py` 用 py:percent、`.ipynb` 用 nbformat 4.5）。

注意：`task_run` 权限等价本机 shell，只应注册到本地 DSH；不要暴露到不可信网络。

在 DSH 中注册为 **stdio MCP server**（command 指向上面的 exe，无 arguments）。

- 已注册配置型 bundle @local/mynova-mcp（link 到本仓库 integrations/dsh-mynova-mcp）。
- DSH 中出现工具：`mcp__mynova__scheme_list`、`scheme_get`、`task_run`。
- 实测：scheme_list 返回 s1；task_run 执行 echo mcp-ok 返回 exit_code=0，并写入
  `.mynova/runs/run-*.json`；Notebook 工具由 `cargo test -p mynova-mcp` 覆盖（含真实内核）。
## 菜单与多光标更新（2026-12-04）

- 顶部菜单：文件/编辑/查找/视图/方案/帮助；F10 或 Alt+F/E/R/V/P/H 打开。
- 子菜单：方案 → 编辑方案 / 验收；右侧空间不足时向左弹出。
- 菜单项右侧显示快捷键；禁用项灰显，点击/悬停显示原因。
- 多光标：状态栏显示 N 光标；Esc 清除额外光标；Tab/Shift+Tab、Enter、粘贴均支持全部光标（一步撤销）。
- 新增 重新加载文件（别名 
eload file）：按磁盘重读，保留编码/换行，可撤销。
- 测试基线：325 passed，0 warnings（2026-12-16）。

## 许可证

MyNova 以 **MIT** 许可发布，见 [LICENSE](LICENSE)。安装包依赖的第三方组件与许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)；安装包不包含 Python 解释器、pyright/pylsp 或 Alpine 镜像。
## 在 Claude Desktop 里用 MCP 调 MyNova

把 `examples\mcp-config\claude_desktop_config.json` 复制到 Claude Desktop 的配置目录，
把 `command` 改成你的 `mynova-mcp.exe` 实际路径，重启 Claude 即可看到 `mynova` 工具：

```json
{
  "mcpServers": {
    "mynova": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\Programs\\MyNova\\mynova-mcp.exe"
    }
  }
}
```

常用工具：`scheme_list`、`task_run`、`notebook_cells`、`notebook_run_cell`、
`notebook_gui_run_cell`（需要 MyNova 已启动本地内核服务）。
