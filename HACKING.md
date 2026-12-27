# MyNova HACKING.md — 当前实现说明

版本：0.6.0
定位：**能跑的 wgpu 文本编辑器原型**。不是 IDE，不要按 IDE 的完成度要求它。

阅读时间约 10 分钟。建议对照 `crates/` 目录一起看。

---

## 1. 一句话架构

```
winit WindowEvent ──> GuiApp::handle_key_event / on_ime
                         │
                         ▼
                    mynova_core::Editor
             （字符索引、区间 diff 撤销栈、查找替换）
                         │
                         ▼
              Renderer::render(&Frame)
        （Frame：可见行/选区/光标/顶栏/面板；fontdue → 1024² 图集 → wgpu）
```

没有 Tokio 运行时；LSP、PTY 终端、MCP 服务各自用标准线程/子进程，主线程仍负责 UI 与键盘事件。

## 2. Crate 状态（诚实版）

| crate | 状态 |
|---|---|
| `mynova-core` | ✅ Rope / Editor / Selection / History（区间 diff 栈）/ Search / diff / merge3 / outline，64 个测试 |
| `mynova-gpu` | ✅ wgpu 22 文本渲染（surface、管线、图集） |
| `mynova-editor` | ✅ `core::Editor` 的薄封装，9 个测试 |
| `mynova-app` | ✅ winit 0.30 事件循环、按键/IME、文件打开保存、Python 词法着色、查找栏 |
| `mynova-mcp` | ✅ stdio JSON-RPC MCP 服务（scheme_list / scheme_get / task_run，含超时） |
| `mynova-debug` | ⬜ 占位 |
| `mynova-notebook` | ⬜ 占位 |
| `mynova-remote` | ⬜ 占位（`SshSession::connect()` 直接返回错误） |
| `mynova-wasm` | ⬜ 占位 |
| `mynova-terminal` | ⬜ 占位（真实 PTY 在 `mynova-app/src/pty.rs`） |

"占位"= 只有类型骨架、不干活。不要把它们写进 README 的"已实现"。

## 3. 必须记住的约定

### 3.1 位置一律是字符下标

`Rope`、`Editor.cursor.pos`、`Selection.start/end`、`SearchResult.start/end`
都是**字符**下标。`Rope` 内部的 `String` 是 UTF-8，只在 `byte_index()` 做换算。

```rust
rope.len()            // 字符数，不是字节数
rope.insert(2, "X")   // 在第 2 个字符后插入
rope.slice(1, 3)      // 第 1..3 个字符
```

把 `str::len()` 当成字符数是历史 bug 的源头：中文文本上光标会错位、
删除会 panic。

### 3.2 颜色要转线性

`Renderer` 里 `wgpu::Color` 和顶点颜色都是**线性空间**的值。
表面格式是 `*Srgb` 时如果直接送 sRGB 分量，深色背景会变成浅灰
（36 → 105）。用 `srgb_to_linear()` / `channel()` 转换，`clear_color()`
已经处理好了。

### 3.3 渲染走 `Frame`，不要直接画文本

`Renderer::render(&Frame)` 接收一整帧：可见行（每行带行号、起始字符、着色片段）、
选区范围、光标位置、状态栏文本。排版（行号槽宽度、行高、字宽、矩形的裁剪坐标）
都在渲染器里。`GuiApp::render()` 只负责组装 `Frame`。

- 选中/光标/行高亮/状态栏/顶栏/查找命中都是矩形：用图集左上角 2×2 的白色像素采样
  （`white_uv`），和文字共用同一条管线，没有第二条 render pass。
- `Frame.selection`、`Frame.cursor`、`Frame.matches` 都是**文档字符下标**，不是屏幕坐标。
- `GuiApp::ensure_cursor_visible()` 负责同步 `editor.scroll_offset`，
  不要让渲染器去改编辑器状态。

### 3.4 IME 与自动化测试

Windows 开着 IME 时，普通按键会被 IME 吃掉，winit 只报
`Key::Named(NamedKey::Process)`。所以：

- 真实用户场景：保留 `set_ime_allowed(true)`，靠 `Ime::Commit` 上屏。
- 自动化按键：启动时设 `MYNOVA_IME=0`，才能收到 `Key::Character`。
- 排查：`MYNOVA_DEBUG_KEYS=1` 打印每个按键事件。

### 3.5 窗口尺寸与高分屏

Windows 125% 缩放下，逻辑尺寸会被放大 1.25 倍。窗口开得太大时，
底部状态栏会掉到屏幕外（看起来像"没画状态栏"）。处理方式：

- `preferred_window_size()` 按主显示器逻辑尺寸取 85% × 72%，
  并固定在 (60, 30) 附近；最小 640×400。
- 自动化/截图：`MYNOVA_WINDOW=900x600` 直接指定逻辑尺寸。
- 调试：`MYNOVA_DEBUG_RENDER=1` 打印 surface 尺寸与状态栏 y 坐标。

### 3.6 语法高亮与查找栏

- 词法着色在 `mynova-app/src/syntax.rs`：纯函数 `highlight_python(line)`，
  不依赖 GUI，11 个单元测试。**不变量**：所有 token 文本按顺序拼起来等于原行；
  加新 token 类型时必须保持这个性质。
- 只做行级：`"""` 跨行字符串每行重新开始判断。要修的话需要把
  "进入/退出三引号"的状态缓存按行存起来，别在渲染循环里做。
- 颜色表在 `GuiApp::syntax_color()`；暗色/亮色两套，跟随 Ctrl+T。
- 查找栏的键盘分流在 `handle_key_event()` 开头：查找模式下字符进 `find_query`，
  Backspace 删查询、Enter/Shift+Enter 跳转、Esc 退出。**不要**让这些键落到正文。
- `Editor::move_cursor_to()` 会折叠选区；只有 `move_cursor_with_selection()`
  才保留锚点。之前这里没折叠，导致"查找选中后按 End 再输入"会替换掉命中文本。

### 3.7 多标签页的槽位不变量

`GuiApp.tabs: Vec<TabState>` 是唯一文档列表，`GuiApp.editor` 是**活动文档**的
编辑器实例。不变量：

- `tabs[active].editor == None`（活动文档的 Editor 在 `GuiApp.editor`）；
- 其他槽位必须是 `Some(editor)`。

切换标签时 `stash_active()` 把当前 Editor 整体移进槽位、再从目标槽位 `take()`
出来，所以撤销历史、光标、滚动位置都随文档走。**不要**为了省事复制 `Editor`
或重建 `Editor::new()` 来切换——那会默默清空撤销栈。

标签固定宽度 `TAB_WIDTH`，渲染与鼠标命中共用常量；窗口太窄时没画出来的标签
不响应点击。`Ctrl+W` 关闭活动标签，只剩一个时重置为空白文档。

`open_path()` 会先去重：路径已在某个标签里就切过去，不重复打开。
否则从文件树/项目搜索反复点同一个文件会开出一堆同名标签。

### 3.8 文件树与项目搜索

- `mynova-app/src/explorer.rs` 是纯文件系统层，不依赖 GUI，8 个单元测试。
- `scan_tree()` 按 `expanded: HashSet<PathBuf>` 决定是否下钻，返回**扁平可见行**；
  排序是"目录优先、再按名字小写"。跳过隐藏文件与 `.git/target/node_modules/...`。
- `search_project()` 只读常见文本扩展名、单文件上限 2MB、最多 200 条命中；
  返回的 `col` 是**字符下标**（不是字节），`open_search_hit()` 直接拿它算光标。
- 侧栏布局常量 `SIDEBAR_WIDTH / SIDEBAR_ROWS_TOP / TREE_ROW_HEIGHT` 由渲染器导出，
  鼠标命中和绘制共用同一套，改一个地方即可。
- 侧栏打开时编辑区整体右移（`gutter_x = sidebar_w`），行号/选区/光标都跟着偏移。

### 3.9 运行面板

- `mynova-app/src/runner.rs` 是纯进程层，5 个单测（stdout/stderr/退出码/启动失败/后台完成）。
- GUI 用 F5 调 `run_current_file()`：后台线程跑 `run_capture`，结果写进
  `Arc<Mutex<Vec<OutputLine>>>`，`Arc<AtomicBool>` 标记完成。
- 运行期间 `about_to_wait` 用 `ControlFlow::WaitUntil(160ms)` 轮询重绘，
  结束后回到 `Wait`；**不要**用 `Poll`，那样空转会烧 CPU。
- 面板可见时 `visible_lines_with(true)` 会少算 `PANEL_HEIGHT`，
  `ensure_cursor_visible` 也走同一个函数。
- Windows 下 Python 管道输出默认是 GBK；`run_capture` 注入
  `PYTHONIOENCODING=utf-8` 与 `PYTHONUTF8=1`，否则中文输出全是方框。
- 输出最多保留 2000 行（超出丢最旧的），面板只显示最后若干行。

### 3.10 LSP 客户端

- `mynova-app/src/lsp.rs`：JSON-RPC 分帧（`Content-Length` 头）、请求/响应按 id 关联、
  `publishDiagnostics` 通知、`textDocument/definition`。不依赖 tokio。
- 启动顺序：`MYNOVA_LSP` → `pyright-langserver --stdio` → `pylsp` → `python -m pylsp`。
  第一次可用的胜出；后台线程做 initialize，主线程通过 `Receiver` 收结果。
- 位置编码：LSP 的列是 **UTF-16 code unit**，编辑器列是字符；`chars_to_utf16` /
  `utf16_to_chars` 做转换（emoji 占 2 个 unit）。发送/接收位置都必须过这层。
- 文档同步：`didOpen` 在切换文件时发一次，之后 render 时比较全文，变化才发
  `didChange`（全量）。版本号自增。
- 诊断到达时没有 winit 事件；`LspState.awaiting_diagnostics` 让 `about_to_wait`
  用 `WaitUntil(160ms)` 有界轮询，诊断版本变化后停止。
- 诊断面板（F8）只显示当前文件；正文不画波浪线。
- `tools/mock_lsp.py` 是协议验证用的假服务端，**不要**把它当功能实现。

### 3.11 补全弹层

- Ctrl+Space → 后台线程发 `textDocument/completion`，结果经 `Receiver` 回主线程；
  `about_to_wait` 在 `completion_pending()` 时轮询重绘。
- 弹层位置由 `Renderer::caret_point(line_text, col, row_in_view, total, sidebar)`
  计算（与正文排版共用同一套 gutter/字体度量），所以侧栏/行号变化时不会漂移。
- 弹层绘制在 `Frame.completion`，行高 20、最多 10 行；超出底部会向上翻。
- Enter/Tab 接受：先向前吃掉标识符片段（字母/数字/下划线），用选区替换后插入
  `insertText`；Esc 关闭；继续打字则关闭弹层并正常输入。
- 限制：没有前缀过滤、签名/文档、参数占位；服务端返回空列表时状态栏提示。

### 3.12 终端命令面板

- F6 聚焦/退出；聚焦时字符进 `terminal.input`，Enter 用 `runner::shell_command`
  （Windows `cmd /C`，Unix `sh -c`）执行，输出进 `terminal.history`，结果复用底部面板。
- 每条命令是独立进程：`cd`、环境变量不会跨命令保留。这不是 PTY 终端。
- 空格键在 winit 里是 `Key::Named(NamedKey::Space)`，不是 `Character(" ")`。
  所有输入模式（编辑器、查找、项目搜索、终端、补全关闭）都要单独处理，
  否则空格会被静默吞掉——这个 bug 在终端测试 `echo terminal-ok` 时暴露过。
- `terminal_running()` 参与 `about_to_wait` 轮询，命令结束后面板标题自动去掉"运行中"。

### 3.13 鼠标命中测试

- 屏幕坐标 → 文档字符下标在 `GuiApp::editor_hit()`：
  1. 扣掉顶栏/状态栏/底部面板得到正文区；
  2. `row = (y - TOP_BAR_HEIGHT) / body_line_height()`，加上 `scroll_offset`；
  3. 用 `Renderer::text_origin_x()` 得到文本起点，逐字符累加 `char_advance()`，
     落在字符左半边算该字符之前（`column_at_x`，有 2 个单测）。
- 按下：定位光标、记 `mouse_anchor`、`mouse_dragging = true`；
  移动：`move_cursor_to(pos)` 后把 `selection` 设成 anchor..pos；
  抬起：清 anchor。
- 滚轮：`3 行/格`，`scroll_offset` 夹在 `0..total-visible`，不移动光标。
- 面板/侧栏/标签的命中与正文共用渲染器导出的常量，改布局只改一处。

### 3.14 PTY 终端

- `mynova-app/src/pty.rs` 用 `portable-pty` 启动持久 shell（Windows `cmd.exe`，Unix `/bin/sh`）。
  读线程按行写入共享缓冲；`F6` 聚焦后字符进输入行，Enter 发 `命令\r`，Ctrl+C 发 `\u{3}`。
- ANSI 序列由 `strip_ansi()` 剥离（CSI/OSC/退格），只保留可见文本。**不是** ANSI 仿真器：
  没有光标寻址/颜色/全屏程序；这一条写进了 README 限制。
- `cmd.exe` 会先打印版权横幅与提示符，属于正常输出；`cd` 能保持是因为同一个 shell 进程。
- 若 PTY 创建失败会自动回退到旧的"每条命令一个进程"的命令面板。
- 终端面板可见时会以 `WaitUntil(160ms)` 轮询重绘（PTY 输出没有 winit 事件）。

### 3.16 ANSI 屏幕与滚动条/侧栏拖宽

- `mynova-app/src/ansi.rs`：`Screen` 是 `rows*cols` 的 `Cell` 网格，`feed()` 处理
  `\r\n\b\t`、CSI（A/B/C/D/G/d/H/f/J/K/m/r/S/T），SGR 支持 30-37/90-97/40-47/49/0/1，
  备用屏 1049/1047/47，滚动区域 DECSTBM，宽字符（CJK 占两列 + continuation 标记）。
  每行按 `(fg,bg)` 合并片段，`lines()` 去掉行尾空白；9 个单测覆盖换行/清屏/颜色/
  背景/宽字符/备用屏/区域滚动/滚动/光标。
- PTY 读线程直接 `screen.feed(text)`，不再按行剥离 ANSI；GUI 用 `TerminalView`
  按片段着色绘制（先铺背景块再画字），光标取 `(row,col)`，面板显示光标附近 9 行
  （不是屏幕最底部）。
- 宽字符：`put()` 写主格 + 下一格 `continuation`，`lines()` 跳过第二格，
  渲染靠字体自身 advance（约两倍宽）对齐；组合字符/Emoji 仍按近似宽度。
- PTY 尺寸必须等于面板可见行数（`PTY_ROWS = 9`），否则 vim 的状态行落在 30 行屏幕
  底部、面板只显示 9 行时看不到。全屏程序退出后备用屏恢复 shell。
- DSR（`CSI 6n`）/DA（`CSI c`）必须应答，否则 vim 等 TUI 初始化时拿不到光标位置，
  编辑位置会偏。应答由 `Screen::take_responses()` 收集，PTY 读线程直接回写。
- 回看：整屏滚动时把被顶出的行压入 `history`（上限 2000），区域滚动不入历史；
  `view(offset, rows)` 拼 history + 当前屏，`offset=0` 带光标，`offset>0` 无光标。
  GUI 用 Shift+PgUp/PgDn 改 `scroll_back`，任何输入都会归零；标题显示"回看 N 行"。
- 终端选中：`terminal_cell_at()` 把鼠标换算成 (视口行, 列)，拖选只存在视口内；
  `selection_text()` 负责按字符列切片（单测覆盖跨行/越界），Ctrl+C 有选区时复制、
  无选区时仍发 `\x03`。选区高亮按单元格绘制（含宽字符 advance）。
- 滚轮：鼠标在终端面板内时滚轮改 `scroll_back`（每格 3 行），不到编辑器滚动。
- 跨回看选中：选区存**绝对行**（history 起点为 0），`view()` 同时返回 `start_abs`；
  渲染时把绝对行映射回视口并裁剪，复制用 `absolute_text()`，滚到历史里也能选中。
- 鼠标上报：`?1000h/1002h/1003h` 设模式，`?1006h` 切 SGR 编码；`encode_mouse()`
  输出 X10 或 `ESC[<b;x;yM/m`。鼠标事件优先于文本选中，模式为 0 时才拖选。
- 未解决：MSYS2 的 `top` 在 ConPTY 里静默退出，WSL 在线安装网络超时；top 仍不可用。
- 终端输入改为 raw：字符/空格/Enter/Backspace/Tab/Esc/方向键/Home/End/Delete/PageUp/Down
  直接发字节；Ctrl+C 发 `\x03`，F6 退出焦点。
- 水平滚动条几何在 `h_scrollbar_geometry()`，拖动换算 `scroll_for_drag()` 有单测；
  侧栏宽度 `sidebar_width` 参与渲染与命中测试，`clamp_sidebar_width()` 夹 170–420。
- **坑**：状态栏原先画在 `content_bottom`，有面板时会盖住面板标题；现在固定
  `height - STATUS_H`。终端显示要从光标附近取行，否则输出只在屏幕上半部时看起来全空。

### 3.17 横向滚动、双击/三击与右键菜单

- 横向滚动：`Frame.scroll_x` 参与正文 `text_x`，行号/侧栏不动；字形与选区矩形按
  `text_left..width` 裁剪。光标横向跟随在 `ensure_cursor_visible()` 里算：
  前缀宽度超过文本区就滚，向左移动时回滚。
- 双击（500ms、8px 内）选词：`word_bounds()` 按 Unicode 字母/数字/下划线切词；
  三击选整行；再点一次回到单击。鼠标抖动容忍 8px，否则测试环境里的 1–2px 漂移会破坏计数。
- 右键菜单（`ContextMenuView`）：F8 之外的浮层，固定四项；键盘 ↑↓/Enter/Esc 或鼠标点击。
  右键点在已有选区内时**不要**调用 `move_cursor_to()`，否则"复制"会复制空内容。
- 菜单动作只做复制/剪切/粘贴/全选，覆盖在 `run_context_action()`。

## 4. 构建 / 运行 / 测试

```bash
cargo build --release --bin mynova-app
cargo run  --release --bin mynova-app -- README.md
cargo run  --release --bin mynova-app -- a.py b.txt   # 多标签打开
cargo run  --release --bin mynova-app -- src/         # 打开文件夹（文件树）
cargo test --workspace
```

Windows 需要 MSVC 工具链；Linux 需要 x11/wayland 开发包。
字体找不到时程序会报错退出（优先 `C:\Windows\Fonts\simhei.ttf`）。

## 5. 测试规矩

- 测试是可执行的行为契约，不是装饰。**禁止** `assert!(true)`、
  `assert_eq!(1, 1)` 这类永远通过的"防护测试"。
- 每个新行为至少一条测试；中文/Emoji 是必测项。
- 基线：`cargo test --workspace` → **197 passed, 0 failed**（2026-12-05，22 个套件，0 warning）。
- 测试位置（按套件实测条数）：
  - `crates/mynova-core/src/lib.rs` 内部单测 36 条
  - `crates/mynova-core/tests/core_tests.rs`（65 条：字符索引/行列/行操作/撤销/查找/多光标/diff/merge3）
  - `crates/mynova-editor/tests/editor_tests.rs`（9 条：视图层委托）
  - `crates/mynova-gpu/src/renderer.rs`（3 条：模态几何 / 顶点裁剪 / 光标列边界）
  - `crates/mynova-app/src/*.rs` 各 `mod tests`（合计 75 条：syntax/explorer/runner/lsp/pty/gui/settings…）
  - `crates/mynova-mcp/src/main.rs`（9 条：白名单/只读/审计/超时）
- 测试失败先怀疑实现，再怀疑测试期望（本次修复中确实有 3 条测试期望写错）。

## 6. 已知坑

| 现象 | 原因 / 处理 |
|---|---|
| 启动即退出，提示找不到字体 | 系统缺 simhei/msyh/consola，放字体到 `fonts/` 或装字体 |
| 背景发白、字发灰 | 颜色没转线性，见 3.2 |
| 中文输入无反应 | 检查 `set_ime_allowed`；自动化测试记得 `MYNOVA_IME=0` |
| 长文件只显示第一屏 | `Frame.lines` 没按 `scroll_offset` 截取，或没调 `ensure_cursor_visible` |
| 看不到状态栏 | 窗口超出屏幕（高分屏），见 3.5；用 `MYNOVA_WINDOW` 调小 |
| 查找选中后输入会替换命中文本 | `move_cursor_to()` 没折叠选区，见 3.6；已修 |
| 切换标签后撤销历史没了 | 用了 `Editor::new()` 而不是整体搬移，见 3.7 |
| 点同一个文件开出多个同名标签 | `open_path()` 的路径去重分支被绕过，见 3.7/3.8 |
| 三引号跨行字符串只亮第一行 | 行级词法器的已知限制，见 3.6 |
| 运行面板里中文变方框 | Python 管道输出是 GBK；见 3.9，`PYTHONIOENCODING` 已注入 |
| F5 后界面不刷新 | 忘了在 `about_to_wait` 里用 `WaitUntil` 轮询，见 3.9 |
| LSP 诊断一直显示 0 | 诊断通知不会触发事件，需 `awaiting_diagnostics` 轮询，见 3.10 |
| Ctrl+Space 弹层不出现 | LSP 还没连上或没在 `about_to_wait` 轮询 `lsp_starting`，见 3.10/3.11 |
| 终端里空格丢失、命令粘连 | 空格是 `Named(Space)`，见 3.12 |
| 右键"复制"复制不到选区 | 右键时先 `move_cursor_to` 把选区清了，见 3.15 |
| PTY 里 vim/top 花屏 | 只剥离 ANSI、不做 ANSI 仿真，见 3.14 |
| 字形缺字 | 图集 1024² 满；目前策略是跳过不画（不 panic），后续做 LRU 淘汰 |
| 多光标时窗口闪退 | 主光标不在当前绘制行、额外光标在该行时 `cur - line.start_char` 下溢，见 3.24；已修 |
| Git 提交模态没反应 | 模态只画不接键盘，见 3.24；已修 |
| `cargo` 报 `invalid type: sequence` | `Cargo.toml` 的 `default-members` 掉进了 `[workspace.dependencies]` |

## 7. 里程碑

已完成：

- **M1 编辑体验**：行号栏、光标准星、选区高亮、当前行高亮、状态栏（行/列/字符数/临时提示）。
- **M2 Python 语法高亮 + 查找栏**：11 个词法单测；顶栏显示路径/语言或查询进度；
  全部命中淡黄底、当前命中蓝色选区，Enter/Shift+Enter 跳转，Esc 退出。
- **M3a 多标签页**：固定宽度标签条、点击/Ctrl+Tab 切换、Ctrl+W 关闭、
  修改标记 `*`、每个标签独立撤销历史（槽位搬移，不重建）。
- **M3b 文件树**：打开文件夹（CLI 传目录或 Ctrl+Shift+O）、目录展开/折叠、
  点击文件开标签；跳过 `.git/target/node_modules/...`；8 个 explorer 单测。
- **M3c 项目搜索**：Ctrl+Shift+F 在侧栏输入，跨文件逐行匹配；
  结果点击/Enter 打开文件并跳到命中行（列号是字符下标）；已有标签不重复开。
- **M4a 运行**：F5 运行当前 Python 文件，底部面板显示 stdout/stderr/退出码；
  Ctrl+` 开关面板；5 个 runner 单测 + 端到端截图（中文输出、stderr 着色、退出码 3）。
- **M4b LSP（诊断 + 定义跳转）**：自研 JSON-RPC over stdio；URI/UTF-16 转换；
  F8 诊断面板、F12 定义跳转；5 个协议单测 + 用 `tools/mock_lsp.py` 做的端到端截图。
- **M4b-2 LSP 补全**：Ctrl+Space 弹层，光标定位用 `caret_point`，Enter/Tab 替换
  标识符前缀后插入；已用 mock 服务端截图 + 保存文件验证。
- **M4c 终端命令面板**：F6 聚焦、Enter 执行 shell、输出复用底部面板；
  端到端 `echo terminal-ok` + 编辑器空格回归（`a b` 落盘）。

### 3.19 查找替换与 WSL top

- core 新增 `replace_current()`：只替换 `current_find_index` 指向的一处，单步可撤销；
  `replace()` 仍是全文替换。
- GUI 字段 `replace_query/replace_active/replace_focus`；Ctrl+H 打开并聚焦查找，
  Tab 在查找/替换间切换，Enter 单次替换并重新 `find()`，Shift+Enter 上一个，
  Ctrl+Enter 进入 `replace_confirm`，渲染成居中模态框（`Frame.modal`）：
  背景压暗、确认/取消按钮，Tab/←/→ 切换，Enter 执行，Esc 取消；确认前不动文件。
- 启动自检：`check_wsl_top()` 最多等 2 秒跑 `wsl -d <distro> -- true`，
  结果打到 stderr（管道下 stdout 会块缓冲，杀进程会丢），distro 可用
  `MYNOVA_WSL_DISTRO` 覆盖；结果同时经 `GuiApp::set_selfcheck()` 常驻状态栏右侧。
- 模态框几何集中在 `mynova-gpu` 的 `modal_geometry()` / `ModalGeometry::button_rect()`，
  渲染与 GUI 鼠标命中共用；点击落在按钮外时模态吞掉事件，不会误操作正文。
- `scripts/import-wsl-alpine.ps1`：已有发行版则只做 smoke test；否则从清华镜像
  下载 minirootfs 到 `%TEMP%`，`wsl --import` 到 `C:\wsl\Alpine`，再跑 `top -b -n1`。
- top：Windows 原生 MSYS2 procps 在 ConPTY 下静默退出；改用 WSL2 + Alpine：
  `wsl --import Alpine C:\wsl\Alpine alpine-minirootfs.tar.gz`，终端里
  `wsl -d Alpine -- top` 即可（`docs/editor-top.png`）。Alpine 自带 busybox top。

### 3.18 后续五项增强（上一轮完成）

1. **横向滚动**：`Frame.scroll_x` + 字形/选区裁剪 + 光标横向跟随（End 长行截图）。
2. **双击/三击/右键菜单**：`word_bounds`、整行选择、复制/剪切/粘贴/全选；
   菜单复制→粘贴→保存后行出现两次（磁盘证据）。
3. **PTY 终端**：`portable-pty` 持久 shell；`cd C:\` 后 `%CD%` 仍为 `C:\`（截图）。
4. **真实 pyright**：npm 安装 Node 版 langserver；真实诊断 2 条、F12 跳转、
   Ctrl+Space 真实补全（截图）。
5. **git**：`git init` + 基线提交，后续改动按提交记录可回滚。

M1–M4 的交付项均已实现并有构建/测试/截图或磁盘证据。后续增强：

1. ANSI 仿真（真正可用的 vim/top）。
2. 排版缓存与图集 LRU；水平滚动条；侧栏拖宽。
3. 代码操作（重命名、格式化）、运行配置、调试器。

任何一项动工前，先写预期行为（测试），再写实现；渲染类改动必须附截图。

### 3.21 P1 收尾实现要点

- 字体：Renderer.fallback，lookup_glyph_index==0 时切 fallback；atlas 溢出全清重建（glyphs.clear + 重置 next_x/y + upload）。
- 搜索：SearchOptions{case_sensitive,whole_word,regex}；regex 分支字节→字符换算 + 行首表；GUI 防抖/缓存/上限在 update_find/run_find/poll_find。
- 文件：poll_external_changes 2s 轮询；冲突模态 `apply_conflict`；侧栏 F2/Delete 走 `start_rename/start_delete`。
- 会话：settings.rs 读写 %APPDATA%/MyNova/settings.json（width/height/dark/tabs/recent）。
- 命令面板：PALETTE_COMMANDS + execute_command；关于框复用 ModalView。

### 3.22 撤销 diff（Edit 栈）

- 撤销栈存 `Edit { start, removed, inserted, cursor_before, cursor_after }`，
  不再存整篇文本快照。`start` 是字符下标；`apply` = 删 removed 插 inserted（重做），
  `revert` = 删 inserted 插 removed（撤销）。
- `History` 只做栈管理：`push(edit)` 在编辑**之后**调用并清空 redo；
  `undo()` 返回 Edit 交给 Editor 调 `revert`，`redo()` 返回 Edit 交给 `apply`。
  撤销/重做不再 `Rope::from_str(整篇文本)`，大文件不会因为快照克隆而变慢。
- 所有编辑入口（`insert_text` 含选区替换、`delete_backward/forward/selection/line`、
  `replace_current`、`toggle_line_comment`、`replace` 全文替换）都先构造 Edit，
  再走 `commit_edit()`，保证"应用一次、记录一次、光标一致"。新增编辑入口**不要**
  直接改 `rope`/`cursor`，否则撤销栈会漏步。
- 全文替换用 `Edit::from_texts()` 取公共前缀/后缀算最小区间，一次撤销即可还原；
  没有命中时返回 None，不产生空撤销步。
- 预算：`bytes` 累加 `removed.len() + inserted.len()`（UTF-8 字节）；上限 200 步 / 64MB，
  超限丢最旧 Edit，但至少保留一条。这是"估算内存"，不是精确分配量。
- 测试：6 条撤销 diff 用例在 `core_tests.rs`（中文退格、选区删除、整行含末行、
  混合链、选区替换、全文替换单步）。
- 基准（2026-12-04）：插入 1 字符 / 200 行 119.6 → 18.9 µs；undo 入栈 / 500 行
  339.4 → 28.5 µs；undo+redo / 500 行 63.4 µs。命令见 README 性能基线。
### 3.23 菜单与多光标（2026-12-04）
### 3.23 菜单与多光标（2026-12-04）

- `MenuBarView` + `menu_label_rects`（右对齐、命中共享公式）；`ContextMenuView` 扩展 `shortcuts/disabled`。
- 菜单状态：`menu_open/menu_item/menu_sub/menu_sub_item/menu_hover`；`F10`/`Alt+字母`，子菜单 `→/←`。
- 禁用规则集中在 `menu_item_disabled`，原因在 `menu_disabled_reason`。
- 多光标：`extra_anchors` + `apply_multi_ranges`（合并重叠、一步撤销）；Esc 清空；状态栏计数。
- 重新加载：`reload_from_disk` 走 `fileio::read_file` + `replace_all_undoable`。

### 3.24 Git 提交模态 / 多光标输入 / E2E 状态通道（2026-12-05）

这一轮把 STATE.md「下一步」1–5 落完，并修掉 E2E 暴露的两个真缺陷。

- **Git 提交模态原来只是"画出来"**：`execute_command("Git 提交")` 只置
  `git_commit_modal = true`，键盘分支里没有任何代码处理它，Enter/字符都落进正文。
  现在 `handle_key_event` 在 `close_confirm` 之后加了模态分支：字符/Space 追加、
  Backspace 退格、Enter 调 `commit_git_message()`、Esc 取消；失败保留输入可重试。
  `commit_git_message()` 用 `git::commit_all(parent, msg)`，成功后 `refresh_git_at`
  刷新 `git_summary`，状态栏出现 `⎇ 分支`（有改动时 `±N`）。
  打开前先用 `git::is_repo()` 拦一层：不是仓库直接提示，不会在没意识到的目录提交。
- **多光标输入只改主光标**：`Key::Character` / `Named(Space)` / IME Commit 原来都调
  `insert_text()`，额外光标不动（与 `apply_multi_ranges` 的一步撤销能力不匹配）。
  三处统一改 `insert_text_multi()`：无额外光标时它退化为单点插入，有额外光标时
  所有光标同时插入并记成**一个 compound Edit**，一次 Ctrl+Z 全部还原。
- **多光标渲染 panic（E2E 抓到）**：`cursor_here` 是"本行有任意光标"（含额外光标），
  主光标在别的行时 `cur - line.start_char` 下溢 panic（`renderer.rs`）。
  抽出 `caret_col(cur, line_start, char_count) -> Option<usize>` 显式判边界，
  单测 `caret_col_rejects_primary_cursor_from_another_line` 锁住"主光标不在本行 → None"。
  没有这条 E2E，这个 panic 只有在"主光标在上一行 + 额外光标在下一行"时才复现。
- **`MYNOVA_DEBUG_STATE=1`**：`GuiApp::render()` 每帧往 stderr 打一行
  `STATE {json}`，字段 `gutter/cursors/lines/folded/total_lines/git/modified/commit_modal/status`。
  `cases.ps1` 用它做语义断言（可见行号、两行文本、光标数、Git 摘要），
  比"截图不是白帧"强一档；`MYNOVA_DEBUG_KEYS/RENDER/START` 语义不变。
- **P0-02 裁剪决策：保留顶点裁剪，不引入 GPU scissor**。
  理由：正文层的裁剪已经在顶点生成期完成（`push_text` 按 `clip_right` 跳过、
  `push_rect` 收窄），语义等价于右边界 scissor；改成两次 draw call 需要把
  `build_vertices` 的顶点分桶，而"画面是否被误裁"目前只能靠人看截图，
  白帧比例在深色主题下恒为 1.0，**没有自动判据**能兜住 scissor 坐标写错的回归。
  因此把语义收进纯函数 `clip_rect_width()` 并加单测
  （`clip_rect_width_drops_fully_hidden_and_clamps_crossing`），
  行为验收记录写在 `docs/e2e/README.md`「P0-02 裁剪决策」。
- **E2E 扩展**：`tools/e2e/cases.ps1` 支持 `-File`（覆盖所有用例打开的文件）、
  `-FixtureDir`、`-Only`（按名字过滤，`folding,git,multicursor` 便于单跑）、
  用例内 `Fixture/Steps/Prepare/Cleanup/Check/AllowModified/MinNonWhite`；
  新增 `fixtures/fold.py`（两个 def）、`fixtures/multi.py`（三行等长文本），
  用例 `folding`（Alt+V → 7×DOWN → Enter，行号 1→5）、
  `git`（%TEMP% 临时仓库，禁止碰真实仓库）、`multicursor`（两行同改 + 一步撤销）。

### 3.25 设置键盘 / Alt+点击 / 折叠标记（2026-12-05）

- **设置模态原来只接鼠标**：`settings_modal` 只有打开、鼠标命中、渲染三处，
  `handle_key_event` 里没有分支——模态打开时字母直接落进正文（底下看不见），
  属于能改坏文件的交互缺陷。现在在 git 模态之后加分支：
  `↑/←` 后退、`↓/→/Tab` 前进（Tab+Shift 反向）、`Enter/Space` 执行、
  `Esc` 关闭，其余按键全部吞掉并 `return true`。
  按钮动作抽成 `activate_setting(index)`，鼠标点击与键盘共用；
  导航循环抽成纯函数 `setting_step(selected, forward)` +
  单测 `setting_step_cycles_three_buttons_both_ways`（含越界夹紧）。
- **Alt+点击加光标**：core 早就有 `add_extra_cursor_at(pos)`，GUI 从没调用。
  现在 `on_mouse_down` 在 Alt（非 Ctrl）时先走：命中正文位置就
  `add_extra_cursor_at(pos)`，**不动主光标**；点击处空白/顶栏时退回普通点击。
  点击坐标依赖 `cursor_pos`（上一条 `CursorMoved`），所以 E2E 侧先修了
  `click_at`：加 `SetCursorPos`（见 `docs/e2e/README.md`「--click 以前不移动鼠标」）。
- **折叠标记 + 点击折叠**：行号槽左侧永远预留 `FOLD_MARK_W = 12px`，
  `Renderer::gutter_width()` 成为正文/光标定位/鼠标命中共用的唯一公式
  （`text_origin_x`、`caret_point`、`build_vertices` 都改用它）；
  可折叠块起始行画 `-`、已折叠画 `+`（ASCII，字体一定包含）。
  `Renderer::fold_marker_bounds()` 与绘制同源，GUI 的 `fold_gutter_hit()`
  用它做命中测试，点到就 `toggle_fold_start(line)`。
  折叠动作统一到 `toggle_fold_range()`：菜单/命令（`toggle_fold_at_cursor`
  先找包含光标的区间）与行号槽点击（`toggle_fold_start` 按起始行找）都走这里。
  单测 `fold_marker_bounds_sit_inside_gutter_left_padding` 锁住范围。
- **STATE 扩展**：新增 `fold_starts` / `folded_starts`、`settings.{open,selected,format_on_save}`、
  `layout.{top,pad_top,line_h,fold=[左,右]}`——E2E 的 `Click` 脚本块用 `layout`
  现算坐标，不把行高/行号槽宽度复制进 PowerShell。
- **E2E 新增 3 条**：`settingskeys`（模态吞键 + ↓/Enter 切格式化保存 + 关闭）、
  `altclick`（Alt+点击 → `cursors=[0,2]`，输入 Y → 两行同改）、
  `foldclick`（点行号槽 `-` → 行号 1..6，再点 → 1..8）。
  另外把 `MYNOVA_BACKUP_DIR` 指到临时目录：用户真实备份里的旧 `.bak` 会弹
  「恢复最近备份」，把按键吃掉（实测串到旧文件、标题变成 `* multi.py`）。
- **test 计数**：`cargo test --workspace` 197 → **199**（+设置导航、+折叠标记范围），
  22 套件 / 0 warning；`tools/e2e` CLI 测试 2 → 3。

### 3.26 保存点 `*` / 查找自动重绘 / git diff 面板 / 像素断言 / Alt+拖拽（2026-12-05）

收口 STATE「下一步」里剩下的四项。

- **撤销回保存点不再残留 `*`**：新增 `GuiApp.saved_text` 与 `TabState.saved`，
  保存/打开/重载/接受磁盘版本/切标签时更新；主循环在键盘/IME/鼠标事件后调
  `refresh_modified_state()`，先比长度再比内容（不逐帧扫全文）。
  `add_tab(editor, modified=true)`（恢复副本、三路合并结果）**没有保存点**，
  `saved` 保持 `None`，否则标题的 `*` 会被误清掉——这是本轮修出来的回归：
  recovery 路径 2 的标题一度从 `* crash.py (恢复副本)` 变成没有 `*`。
  E2E：`multicursor` 断言撤销后 `modified=false`。
- **查找防抖其实会自己重绘**：`about_to_wait` 里已有 `find_pending()` →
  `WaitUntil(160ms)` + `request_redraw()`，`poll_lsp` → `poll_find` 到点执行。
  旧 README「点一下正文才会跑搜索」已过时。`find` 用例删掉 `--click`，
  `STATE.find`（total/current/pending）断言 `total=41, pending=false`。
- **`git::diff` 接 UI**：「与磁盘比较」在 Git 仓库里优先跑 `git diff`，把 patch
  按 `+`/`-`/`@@`/文件头着色放进底部面板；非仓库/未跟踪文件退回内存文本比较。
  面板与运行记录抽成 `open_diff_panel()`；新增 E2E `gitdiff`（%TEMP% 临时仓库：
  已提交 base + 未提交改动，断言面板出现 `diff --git` 与 `+print('changed')`）。
- **像素级区域断言**：`e2e` 新增 `--region "x,y,w,h"`（**客户区坐标**，内部用
  `client_offset_in_window()` 换算到全窗截图坐标）+ `--region-max-ink` /
  `--region-min-ink`。`region_ink_ratio()` = 区域内与最常见颜色不同的像素占比。
  `foldclick` 用它证明折叠后第 7/8 行区域是空白（ink=0.0000），展开后同一区域
  有文字（ink=0.0306）——这是 P0-02「没有像素判据」的补强。
- **Alt+拖拽列选**：core 新增 `column_block_select(anchor_line, anchor_col,
  target_line, target_col)`：主光标在锚点行、其余行各一个额外光标 + 选区，
  整块编辑走 `apply_multi_ranges`（一步撤销）。GUI 的 `alt_drag` 在 Alt 按下后
  随鼠标移动重建矩形；`e2e` 新增 `--drag "x1,y1,x2,y2"` + `--drag-modifiers`
  （`SetCursorPos` 插值 10 步）。E2E `altdrag`：3 行光标 + 2 个额外选区，
  输入 Z 后 `aZa/bZb/cZc`。core 两条单测覆盖正常/反向/列夹紧。
- **`git` 用例拆两步**：打开模态和输入信息分成两个 e2e 调用；同一次调用里
  "模态还没开就打字"会把字符打进正文（标题变 `*`，曾偶发一次）。
- **test 计数**：`cargo test --workspace` **201 passed / 22 套件 / 0 warning**
  （+列块选择 2 条）；`tools/e2e-core` 13（+3：区域墨迹/越界/拖拽解析）、`tools/e2e` CLI 3。

### 3.27 P0-02 真正 scissor：正文/覆盖层拆 draw call（2026-12-05）

上一轮把 P0-02 记成"保留顶点裁剪"，前提是"没有像素判据、scissor 写错没人发现"。
`--region` 落地后这个前提不成立了，本轮改成真正的 GPU 裁剪：

- `build_vertices()` 在正文行循环前后记下顶点区间：`body_range.0 = len`、
  `body_range.1 = len`（循环里 break 也不影响）。
- `render()` 用同一个顶点缓冲做 **3 次 draw**：`0..body_start`（顶栏/侧栏/行号槽）、
  `body_start..body_end`（正文，**只这一段** `set_scissor_rect(0,0,clip,height)`）、
  `body_end..total`（面板/终端/状态栏/模态/菜单/补全）。画完正文立刻把 scissor
  恢复成全幅，覆盖层不受影响。
- 顶点期裁剪删除：`push_rect` 不再裁剪，`push_text` 只跳过 `clip + 32px`
  （`GLYPH_CLIP_SLACK`）以外的字形——边界字形由 GPU 裁出"半个字"，这是与旧实现
  唯一可见差异。`rect_clip_x` 字段、`clip_rect_width()` 及其单测随之删除。
- 新增纯函数 `scissor_rect(clip, width, height)`：`clip<=0` / 非有限 / 覆盖整宽时
  返回 `None`（不设 scissor），单测 `scissor_rect_clamps_to_target_and_skips_full_width`。
- `MYNOVA_DEBUG_RENDER=1` 每帧打印
  `SCISSOR body=a..b clip=C width=W height=H applied=true`；`STATE.view` 暴露
  `client` 与 `clip_right`，E2E 交叉校验两者一致。
- E2E `scissor`（15 条里的最后一条）：`--region` 四段像素断言——
  正文列 ink 0.0693、裁剪线右侧面板空白处 **0.0000**、面板文字 0.1015、
  状态栏 0.3636。覆盖层若被误裁，后两项会掉到 ~0。
- 回归：`clip_right=None`（隐藏右侧面板）时 `scissor_rect` 返回 `None`，
  正文整段照常画；`panel` 用例覆盖这条路径。全量 15/15 E2E、201 测试。
- 注意：`Region` 坐标仍是**客户区**；`SCISSOR` 日志里的 `width/height` 也是客户区
  尺寸（1900×1000 窗口下为 1882×953），不是截图尺寸。

### 3.28 DAP 垂直切片：断点 / 调试面板 / mock 适配器（2026-12-05）

`mynova-debug` 从 14 行占位变成完整客户端，`mynova-app` 接上最小可用 UI。

- **协议层**（`crates/mynova-debug`）：
  - `dap_client.rs`：`write_message` / `read_message` 做 `Content-Length` 分帧；
    `DapClient::spawn` 起子进程并开读线程，消息经 channel 回传；
    `request()` 阻塞等 `request_seq` 匹配的 response（带超时，期间 event 入队），
    `poll_event()` 非阻塞取事件；`disconnect()` 发 disconnect + 杀子进程。
  - `breakpoints.rs`：按文件保存 `BTreeSet<usize>`（1-based），`toggle/lines_for/
    is_set/clear_file/total`。
  - `variables.rs`：`DebugFrame{id,name,path,line}`、`parse_stack_frames`、
    `parse_variables`、`format_variable`、`first_scope_reference`。
  - 单测 10 条：分帧往返/多帧/截断、断点增删/独立文件、变量与调用栈解析。
- **GUI 接线**（`gui.rs`）：
  - `DebugUi { client, breakpoints, active, status, frames, variables, output }`；
  - `F9` → `toggle_breakpoint()`（行号槽由 `Frame.breakpoints` 画淡红底）；
  - 命令 `调试开始/继续/单步/停止`（别名 `debug start/continue/step/stop`）；
  - `start_debug()`：候选 `MYNOVA_DAP`（"program args"）→ 否则 `python -m debugpy.adapter`；
    依次 `initialize → setBreakpoints → launch → configurationDone`；
  - `poll_debug_events()`：`stopped` 拉 `stackTrace → scopes(第一个) → variables`，
    `continued/terminated/output` 更新状态；`stop_debug()` 收尾；
  - 底部面板新增「调试（DAP）」分支（状态/帧/变量/输出），`STATE.debug` 暴露
    `active/status/stopped_at/frames/variables/breakpoints`。
- **轮询陷阱**：调试会话活着时在 `about_to_wait` 里**只**设 `WaitUntil(160ms)` 并主动
  `poll_debug_events()`，不要再无条件 `request_redraw()`——否则每个事件循环都重绘，
  实测 226 条 STATE/会话、CPU 空转；改成主动 poll 后同样会话只有 45 条。
- **E2E**：`tools/mock_dap.py` 是协议级假适配器（不跑 Python）：
  initialize → initialized、setBreakpoints 验回、configurationDone 后 `stopped` 在第一个
  断点行；stackTrace 返回 `compute` 帧、variables 返回 `value=42`；continue 后 `terminated`。
  用例 `debug`：F9 第 2 行 → `debug start` → 断言 `stopped_at=debug_demo.py:2` 且
  `variables=["value = 42  (int)"]` → `debug continue` → `active=false`。
- **test 计数**：`cargo test --workspace` **211 passed / 22 套件 / 0 warning**
  （+10 mynova-debug）；E2E 默认 16 条 + opt-in 1 条。
- **未验证 / 限制**：线程列表、单步后高亮当前行、条件断点/日志断点都没做；
  `DapClient::request` 是同步阻塞，适配器卡住时 UI 最多卡 2–5s（沿用 LSP 的做法）。

### 3.29 真实 debugpy 联调（2026-12-05）

装了 `debugpy 1.8.22`（`pip install debugpy`）后，用 `MYNOVA_DAP="python -m debugpy.adapter"`
跑同一个 fixture，暴露出三个只有真适配器才会踩的点：

- **顺序**：`debugpy` 要求 `launch` **先于** `setBreakpoints`——先 setBreakpoints 会返回
  `success:false "Server is not available"`（debugpy 的调试 server 是 launch 时才起的）。
  现在的顺序：`initialize → launch → setBreakpoints → configurationDone`。
- **launch 的 response 是延迟的**：debugpy 收到 `configurationDone` 之后才回 launch 的
  response（DAP 允许延迟回复）。客户端如果同步等 launch，会死锁。为此 `DapClient` 增加
  `send_request()`（只发不等），`start_debug()` 用它发 launch，之后照常等
  setBreakpoints/configurationDone；launch 的迟到 response 被 `request()` 丢弃。
- **telemetry**：debugpy 启动时先发 `category:"telemetry"` 的 output（ptvsd/debugpy 版本），
  面板里过滤掉，避免刷屏。
- **scopes 要用真实 frame id**：`stackTrace` 返回的帧 id 是 2 而不是 1；`poll_debug`
  用 `top.id` 去请求 `scopes`，才能拿到 `Locals`。
- **E2E**：新增 opt-in 用例 `debug-real`（`OptIn = $true`，默认套件跳过，`-Only debug-real`
  才跑；`debug start` 后等 6s 给真适配器启动）。默认 16 条仍用 mock，保证无依赖时也能跑。
  运行结果：`debug-real` 停在 `debug_demo.py:3`、`value = 42  (int)`，continue 后 terminated。

### 3.30 WASM 沙箱垂直切片（2026-12-05，按 software-dev.md 选角色）

任务：给 `mynova-wasm`（12 行占位）做垂直切片。按 `software-dev.md`「技术栈 → 角色」用
`agentctl.py tech "Rust wasmtime WebAssembly"` 收窄，采用 **1 主 + 2 辅**：

- 主：**WebAssembly 工程师**（`engineering-webassembly-engineer`）——边界/沙箱/运行时规则；
- 辅：**Rust 重构专家**（`engineering-rust-refactoring-specialist`）——去掉死依赖、0 warning；
- 辅：**测试自动化工程师**（`testing-test-automation-engineer`）——E2E 断言 STATE、留证据。

按 WebAssembly 角色的关键规则落地：

- **能力默认拒绝**：不链接 WASI；除 `mynova.log` 外的任何 import 直接报
  `链接失败：不支持的 import ...`；测试用 `wasi_snapshot_preview1.fd_write` 证明被拒。
- **有界执行**：`Config::consume_fuel(true)` + 每次运行 `set_fuel(1_000_000)`；
  死循环模块必须 *可恢复地 trap*（不是把宿主拖死）。
- **边界最小化**：只支持 i32 参数（≤8 个）、0/1 个 i32 返回值；日志单条上限 4096 B，
  越界/超长直接丢弃不 panic。
- GUI：命令面板「WASM 沙箱」跑内置 `DEMO_WAT`（先 `mynova.log("hello from wasm")`，
  再 `add(40,2)`），底部面板显示结果；`STATE.wasm` 暴露 `value/logs/visible`。

**踩到的坑（重要）**：Wasmtime **24** 的燃料耗尽 trap 在 Windows/MSVC 下会 abort——
`out_of_gas` libcall 的 longjmp 穿过 `catch_unwind`/SEH，触发 `/GS` 失败
（`panic_cannot_unwind` → `STATUS_STACK_BUFFER_OVERRUN`，`cargo test` 直接 0xc0000409）。
上游说明「27 的 fuel trap 用 longjmp，在 MSVC 上 abort；29 重做了 trap handling」，
所以把 workspace 的 `wasmtime = "24.0"` 升到 **29.0**（Cargo.lock 随之更新）；
升级后同一测试 `infinite_loop_runs_out_of_fuel` 正常返回可恢复错误。升级还顺带避开
WASI 资源耗尽一类老 advisories（我们本来就不用 WASI）。

- 单测 7 条：add/日志捕获/死循环燃料耗尽/缺 export/WASI import 被拒/超长日志丢弃/
  `unreachable` trap 可恢复。
- E2E：新增 `wasm`（命令面板执行 → 面板可见、`demo()=42`、`log=hello from wasm`）。
- 计数：`cargo test --workspace` **218 passed / 22 套件 / 0 warning**；E2E 默认 17 条
  （+opt-in `debug-real`）。

### 3.31 Notebook 垂直切片（2026-12-05，按 software-dev.md 选角色）

任务：`mynova-notebook`（12 行占位）做垂直切片。注意：`software-dev.md` 的
`agentctl route "Notebook ..."` 关键词匹配跑偏（返回 CEO），按 SKILL 的「灵活调用」
改用 `search`/`tech` 人工收窄，取 **数据工程师（主）+ Rust 重构专家 + 测试自动化工程师（辅）**。

按数据工程角色的规则落地：

- **schema 契约**：只接受 `nbformat == 4`；`cells` 必须是数组；`cell_type` 白名单
  （code/markdown/raw），错误必须带 cell 下标；`source` 同时支持字符串和行数组
  （Jupyter 两种写法都有）。绝不静默丢单元。
- **幂等**：每次「Notebook 演示」都新起一个内核、跑完即杀，不共享上一次的命名空间；
  同一输入得到同一输出（`x = 21` → `x * 2` → `42`）。
- **输出可核对**：执行结果进 `STATE.notebook {cells, outputs, visible}`，
  代码单元内 stdout 与最后一个表达式的 `repr` 分开记录。

实现：

- `notebook.rs`：`Notebook::parse` / `code_cells` / `to_json` 往返；`DEMO_NOTEBOOK`
  （markdown + `x = 21` + `print(...) / x * 2`）。4 条单测（含错误下标、版本、往返）。
- `kernel.rs`：持久 `python tools/notebook_kernel.py` 子进程，行 JSON 协议
  （`protocol=1`：请求 `{code}`，响应 `{stdout,result,error}`）；单元共享同一个
  `_globals`，`ast` 区分最后表达式并用 `repr` 返回；5s 超时；`Drop` 杀进程。
  2 条单测（持久状态 42、异常后内核仍可用）。
- GUI：命令面板「Notebook 演示」→ 面板显示 `单元 N：… → 42`，状态栏提示。
- E2E：新增 `notebook`（`STATE.notebook.cells=3`、输出含 42/hello notebook、面板可见）。

坑：Rust 原始字符串 `r#"..."#` 装 JSON 时，JSON 里的 `"#`（`source: "# 标题"`）会提前
终止字符串，必须用 `r##"..."##`。

计数：`cargo test --workspace` **224 passed / 22 套件 / 0 warning**；E2E 默认 18 条
（+opt-in `debug-real`）。

### 3.32 SSH 垂直切片：复用系统 OpenSSH（2026-12-05）

任务：最后一个占位 crate `mynova-remote`（36 行）。`agentctl route "SSH ..."` 仍把
关键词匹配到 CEO，按 SKILL 用 `search` 人工收窄，取 **网络工程师（主）+ 安全工程师 +
测试自动化工程师（辅）**。

决策：**不自己实现 SSH 加密**（引入 libssh2/OpenSSL 或 russh 都是新 native/async 面），
而是把 `ssh` 当传输层：

- `SshTarget::parse("user@host[:port]")`，端口可选；`ssh_args()` 固定
  `BatchMode=yes` / `ConnectTimeout=5` / `StrictHostKeyChecking=accept-new` /
  `IdentitiesOnly=yes`，可选 `-i key`，**命令永远是最后一个独立参数**（不拼 shell）。
- `SshSession::exec()` 起子进程收 stdout/stderr/状态；`connect()` 跑
  `echo mynova-ssh-ok`，没有标记就算失败。`MYNOVA_SSH` 可换可执行文件。
- 安全边界：主机密钥首次记录（accept-new），不做 `StrictHostKeyChecking=no`；
  私钥路径由调用方给（`MYNOVA_SSH_KEY`），不读/打印私钥内容。
- 单测 7 条：目标解析/拒绝非法目标/参数顺序与 `-i/-p`/假 ssh 执行/标记校验/
  可执行文件缺失报错。
- GUI：命令面板「SSH 演示」读 `MYNOVA_SSH_TARGET`/`MYNOVA_SSH_KEY`，面板显示目标、
  传输方式、远端输出；`STATE.remote {target,connected,stdout,visible}`。
- E2E：opt-in `ssh`——`Prepare` 里 `pip install asyncssh`（缺才装）+ 生成本地 ed25519
  私钥 + 起 `tools/ssh_fixture_server.py`（127.0.0.1:2222，任意公钥都接受），
  应用用系统 `ssh` 真连一次；断言 `STATE.remote.connected=true` 且 stdout 含
  `mynova-ssh-ok`。`Cleanup` 杀服务端、删私钥。

坑：测试里用 `python fake_ssh.py` 当假 ssh，`with_program("python")` 会把
`-o BatchMode...` 当成 Python 参数；改用 `with_command(program, prefix_args)`。
E2E 的 `Prepare` 跑 Python 会往 stderr 打 asyncssh 的 cryptography 弃用警告，
必须在该 scriptblock 里临时 `$ErrorActionPreference='Continue'`（否则被 Stop 当错误）。

计数：`cargo test --workspace` **231 passed / 22 套件 / 0 warning**；E2E 默认 18 条
（+opt-in `debug-real` / `ssh`）。

### 3.33 LSP / 终端迁到 crate 层（2026-12-05）

任务：`mynova-lsp`（5 行占位）、`mynova-terminal`（3 行占位）与 `mynova-app` 里的真实实现
并存。按 software-dev.md 取 **Rust 重构专家（主）+ 代码审查员 + 最小变更工程师（辅）**。

做法（保持行为不变的最小改动）：

- `app/src/lsp.rs`（24 KB）→ `crates/mynova-lsp/src/lsp.rs`，`lib.rs` 只剩
  `pub mod lsp; pub use lsp::*;`；删掉占位的 `client.rs` / `guardian.rs`。
- `app/src/pty.rs` + `ansi.rs` → `crates/mynova-terminal/src/{pty,ansi}.rs`；
  `lib.rs` 导出 `Screen` / `PtyTerminal` / `PTY_ROWS` / `PTY_COLS`；删掉占位 `pty.rs`。
- `app/src/main.rs` 不再 `mod ansi/lsp/pty`，改成：
  ```rust
  pub use mynova_lsp as lsp;
  pub use mynova_terminal::{ansi, pty};
  ```
  这样 `gui.rs` 里几十处 `crate::lsp::RenameEdit`、`crate::pty::PTY_ROWS`
  **一行都不用改**。注意要 re-export 整个**模块**（`pty`），只 re-export 类型不够。
- 依赖重排：`mynova-app` 去掉 `portable-pty`；`mynova-terminal` 加
  `portable-pty` + `anyhow`；`mynova-lsp` 只留 `serde_json` + `anyhow`（原来
  `tokio`/`jsonrpc-lite`/`tracing` 是占位期抄来的死依赖，删掉）。
- 测试跟着代码走：lsp 7 条、ansi/pty 15 条从 app 套件挪到两个 crate；总数仍是
  **231 / 22 套件**，`cargo test -p mynova-lsp`、`-p mynova-terminal` 可单独跑。
- 验证：`cargo check -p mynova-lsp -p mynova-terminal -p mynova-app` 0 warning；
  E2E 18/18 全过（`terminal` 用例证明 PTY 还活着，`settings`/`menu` 等截图里的
  LSP 诊断文本也还在）。

坑：`pty.rs` 里的 `use crate::ansi::Screen;` 在 app 里指 `app::ansi`，搬到
`mynova-terminal` 后 `crate` 变成 `mynova_terminal`，路径恰好仍成立——但别改名模块，
否则 pty/ansi 的交叉引用和测试里的 `crate::ansi::*` 都要跟着改。

计数：`cargo test --workspace` **231 passed / 22 套件 / 0 warning**；E2E 默认 18 条。

### 3.34 IME 内联预编辑（2026-12-05）

原来 `Ime::Preedit` 只把字符串塞进状态栏（`输入: …`），正文里看不到。现在：

- `Frame.preedit: Option<String>`；`renderer.rs` 在**主光标所在行**的画光标分支里，
  以 `caret_col()` 定位到列后，画半透明紫底 + 预编辑文本 + 下划线（`BODY_PX`，
  跟着正文 scissor 裁）。多光标时只有主光标行画（`caret_col` 只认主光标）。
- `gui.rs` 把 `self.preedit` 传给 Frame；`Ime::Preedit` 设置、`Ime::Commit` 清空，
  `main.rs` 的 Ime 分支已有 `request_redraw()`，所以真实输入法走同一条渲染路径。
- `STATE.ime.preedit` 暴露当前串，E2E 加 `ime` 用例：命令面板
  「IME 预编辑演示」（别名 `ime demo`）注入 `にほんご`（与真实 Preedit 同一路径），
  断言 `STATE.ime.preedit` 并截图（`docs/e2e/ime.png` 光标处可见）。
- 诚实标注：真实输入法（微软拼音/日语 IME）的 Preedit 事件没有在 E2E 里合成，
  自动化证据是"注入同一状态 + 渲染断言"；真机输入仍需手工确认。

顺带核对：「不恢复窗口位置」其实**早已实现**——`settings.rs` 存 `x/y/width/height`
（`session_roundtrip` 单测覆盖），`main.rs` 启动 `with_position(session.window_position())`，
`main.rs::exiting` 调 `app.save_session()`，`session_snapshot()` 用
`window.outer_position()`/`inner_size()` 写回。这条从"已知简化"里去掉。

计数：`cargo test --workspace` **231 passed / 22 套件 / 0 warning**；E2E 默认 19 条。

### 3.35 项目搜索加内容缓存（2026-12-05）

"搜索无索引"里最容易吃到成本的是**侧栏项目搜索**：`Ctrl+Shift+F` 后每敲一个字符都会
`search_project()` 一次，旧实现每次都把整棵树的文本文件重新 `read_to_string`。

- `explorer::SearchIndex`：`HashMap<PathBuf, CachedFile{mtime,len,lines}>`；查询时遍历
  同一套 skip/扩展名/大小规则，文件 `mtime + len` 未变就用缓存的行，变了才重读。
  本轮没遍历到的路径在查询结束时 `retain` 掉，避免删文件后缓存泄漏。
- `last_stats() -> (scanned, cached)`：本次查询读盘/命中缓存的文件数；GUI 写进
  `STATE.search {hits, scanned, cached}`，单测直接断言"第二次查询 scanned=0, cached=2"。
- GUI：`GuiApp.search_index` 跨查询复用；`search_project()` 保留为一次性索引的兼容包装
  （旧测试/调用方不变）。
- 单测 +2：`search_index_reuses_file_cache_across_queries`（第二次全命中缓存）、
  `search_index_invalidates_when_file_changes`（改文件后旧命中消失、mtime 变重读）。
- 诚实边界：**文件内查找（顶栏 find）仍是全文扫描**——正在编辑的文本每个按键都在变，
  建索引要每次重建，收益为负；它靠防抖限制频率，这条限制保留在 STATE。

计数：`cargo test --workspace` **233 passed / 22 套件 / 0 warning**；E2E 默认 19 条。

### 3.36 侧栏 E2E：项目搜索与方案面板（2026-12-05）

侧栏一直是 E2E 空白：用例都打开**文件**，而侧栏/方案面板需要**文件夹**。

- `cases.ps1` 新增用例字段 `Folder`（相对 `fixtures/` 或绝对路径）：启动时把文件夹
  作为 CLI 参数（`open_folder` 路径），窗口标题用 `未命名 - MyNova 编辑器`；`Title`
  可覆盖。`Fixture`/`Prepare` 仍可用于开文件用例，两者不冲突。
- `fixtures/project/`：`a.py`、`b.py`（都含 `def`），以及
  `.mynova/schemes/demo.json`（标题「演示方案」）。
- `projectsearch`：文件夹启动 → `Ctrl+Shift+F` → 输入 `def`；断言
  `STATE.search.hits>=2` 且 `cached>=2`（第一个字符读盘 2 个文件，后续字符走
  `SearchIndex` 缓存）——把 3.35 的缓存从单测带到真实 UI。
- `schemes`：文件夹启动 → 命令面板别名 `schemes`（方案列表）→ 底部面板；
  断言 `STATE.panel.visible` 且 `panel.lines` 含「演示方案」。
- 两条用例一次通过：`项目搜索：hits=2、cached=2（STATE #3）`、
  `方案面板：显示「演示方案」（STATE #6，面板可见）`。

计数：`cargo test --workspace` **233 passed / 22 套件 / 0 warning**；E2E 默认 21 条
（+opt-in `debug-real` / `ssh`），共 23 条。

### 3.37 逐块对比/三路合并 E2E、长行顶点压测、调试行高亮、查找去分配（2026-12-05）

按 STATE 下一步 1–4 连着做完：

1. **逐块对比 / 三路合并用例**（`hunks` / `merge`）
   - `open_hunks` 不需要对话框：先输入一个 `Z` 把缓冲区改脏，再命令面板 `hunks`，
     断言底部面板出现 `Zdef` 行。
   - `three_way_merge` 原来强制 `FileDialog` 选 theirs；加
     `MYNOVA_MERGE_THEIRS` 环境变量旁路（GUI 仍走对话框），E2E 用它指 fixture，
     断言合并结果含 `value = 99`。
2. **长行顶点压测**（`longline`）：`Renderer` 记 `last_vertices`，`STATE.frame_vertices`
   暴露；`Prepare` 生成 20000 字符单行，断言 `frame_vertices <= 20000` 且行数=1
   （实测 3024——GLYPH_CLIP_SLACK 之外的字形在顶点期就被跳过）。
3. **调试暂停行高亮**：`Frame.debug_line`（1-based），渲染器在正文行叠一层淡黄底；
   `STATE.debug.highlight_line`，E2E `debug` 断言暂停时 `highlight_line=2`。
4. **文件内查找去分配**：`Search::search_with` 的非正则路径不再 `text.chars().collect()`
   成 `Vec<char>`，改成"最近 N 个字符"的滑窗（保留重叠命中/整词/大小写语义）；
   新单测 10k 上限与整词+忽略大小写。大文件查询少一次 O(n) 拷贝，界面仍靠防抖限频。

计数：`cargo test --workspace` **235 passed / 22 套件 / 0 warning**；E2E 默认 24 条
（+opt-in 2 条，共 26 条）。

### 3.38 P0-1/P0-2：侧栏新建/刷新、标签 ×、Content 工具窗（2026-12-05）

**P0-1（侧栏/标签）**

- `explorer::create_file(parent, stem, ext)` / `create_dir(parent, stem)`：名字冲突自动
  `-2/-3` 后缀；单测覆盖冲突与目录创建。
- 命令面板新增 `侧栏：新建文件` / `侧栏：新建文件夹` / `侧栏：刷新`（别名
  `tree new file` / `tree new dir` / `tree refresh`）；目标目录 = 选中目录，或选中
  文件的父目录，或根目录；新建文件后自动打开并选中。重命名/删除之前已有（Delete、
  命令面板改名）。
- 标签右侧画 `×`，点击区 = 标签右侧 20px（`TAB_START_X + i*TAB_WIDTH + TAB_WIDTH-20`
  起），点击先 `switch_tab` 再 `close_tab`；`STATE.tabs` 暴露标签名。
- 侧栏拖宽其实早已实现（`sidebar_drag` + `clamp_sidebar_width`），这次只核对未改。
- **仍缺**：标签拖拽重排（P2），侧栏右键菜单（现在走命令面板/Delete）。

**P0-2（右侧 Content 工具窗）**

- `ContentMode { Info, Outline, Search }`；右侧工具窗按模式渲染
  `content_lines()`：文件信息 / 当前文件大纲（`mynova_core::outline`，命令触发时重算）/
  项目搜索命中（`SearchIndex` 结果，最多 40 条）。
- 右侧图标栏 index 1 → 大纲、index 2 → 搜索结果（原来提示「尚未实现」），标题变
  `Content · 大纲` / `Content · 搜索`；命令面板新增 `内容面板：大纲/搜索`
  （别名 `content outline` / `content search`）。
- `STATE.sidebar {root, rows, selected}`、`STATE.tabs`、`STATE.right_panel {visible, mode, lines}`
  供 E2E 断言。
- **仍缺**：大纲/搜索结果行还不能点击跳转（只读展示）；项目搜索面板不会自动切到
  Search 模式。

E2E：`treeops`（新建文件后侧栏出现 untitled.txt）、`contentpanel`（大纲含 compute）、
`tabclose`（点 × 回到未命名），三条一次通过。

计数：`cargo test --workspace` **236 passed / 22 套件 / 0 warning**；E2E 默认 27 条
（+opt-in 2 条，共 29 条）。

### 3.39 流程提效：Fast 档、结果自动生成、CI 接管全量（2026-12-05）

背景：每轮全量 E2E（27 条）约 7 分钟、重生成 37 张截图、手写结果表，11 轮累计约
100 分钟纯等待 + 405 张 PNG churn。这轮把固定成本拆掉：

- **`cases.ps1 -Fast`**：标记 `Fast = $true` 的 10 条语义用例（startup/menu/settings/
  find/folding/gitdiff/debug/contentpanel/tabclose/treeops），实测 **137 秒 / 10 条全过**；
  日常改动跑这个，全量留给里程碑或 CI。`-Only` 优先级更高。
- **`tools/e2e/summarize.ps1`**：从 cases 日志生成 `docs/e2e/RESULTS.md`
  （逐用例 PASS/FAIL、字节、断言/错误），**同名重试保留最后一次结果**（否则
  `scissor` 重试会算成 28 条）。`docs/e2e/README.md` 不再手写结果表，只链到它。
- **截图策略**：每轮仍重生成 PNG，但**只在功能行为变化时提交**；纯像素差异不提交。
- **CI**：删掉 job 级 `if: runner.os == 'Windows'`（job 级不能用 runner 上下文），
  去掉 `continue-on-error: true`（E2E 现在阻断），加 `timeout-minutes: 40`、
  `concurrency` 取消旧跑；E2E 日志 Tee 到 `docs/e2e/run.log`，随后生成 RESULTS.md 并
  上传 artifact。注意：hosted runner 的桌面稳定性只能在 CI 上验证，本地无法复现。
- **文档**：`docs/e2e/README.md` 的「本次运行结果」整表删除，改为自动摘要链接；
  快照尺寸/ink 不再进文档。

效果：日常一轮验证从 ~7 分钟降到 ~2.3 分钟；文档手写量 ~0；截图 churn 可控。

### 3.40 B：Content 面板点击跳转、补全前缀过滤、文档纠偏（2026-12-05）

- **Content 面板行点击**：`mynova-gpu` 导出 `RIGHT_PANEL_LINES_TOP` / `RIGHT_PANEL_LINE_H`
  （渲染与命中检测共用同一几何）；`activate_content_row(index)`：
  大纲行 → 设 `outline_selected` 并 `jump_outline()`；搜索行 → `open_search_hit()`。
  E2E `contentclick` 点第一行，断言状态栏「跳到 def compute」。
- **补全前缀过滤**：结果回来时用 `identifier_prefix(editor)`（光标前字母/数字/下划线）
  过滤 label/insert_text；无匹配就提示而不是弹空列表。抽成自由函数并加单测
  （`foo.bar_baz` 的三种光标位置）。
- **自动触发**：只在输入 `.` 且 LSP 就绪/有文件路径时触发一次（避免每个键都打 LSP，
  也避免干扰 E2E 的普通打字）。
- **纠偏**：README 说"外部修改没有覆盖/重载选择框"是过时的——代码里早有
  `conflict_modal`（覆盖/重载/取消），本次只改文档；也把"补全不按前缀过滤"改成实际行为。

计数：`cargo test --workspace` **237 passed / 22 套件 / 0 warning**；E2E 默认 28 条
（+opt-in 2 条，共 30 条）。

### 3.41 补全增强：detail/文档 + 250ms 防抖自动触发（2026-12-05）

- **协议字段**：`lsp::CompletionItem` 增加 `detail` 与 `documentation`（支持字符串和
  MarkupContent 的 `value`）；`parse_completion` 解析，单测覆盖两种文档形态。
- **弹层**：每行显示 `label  detail`（detail 截 40 字符）；↑↓ 选择时状态栏显示
  detail（没有则文档首行），Enter/Tab 插入。
- **自动触发**：`completion_deadline` + `schedule_completion()`：输入标识符字符后，
  若前缀 ≥2 且没有已开/在途补全，250ms 后触发；输入 `.` 仍然立即触发；
  `about_to_wait` 把 `completion_auto_pending()` 纳入唤醒条件；Esc/接受/继续打字
  都会清掉 deadline。不做每键触发，避免打 LSP 和干扰普通输入。
- **仍未做**：snippet/参数占位、markdown 文档渲染、按类型排序/去重。

计数：`cargo test --workspace` **237 passed / 22 套件 / 0 warning**；E2E 默认 28 条
（Fast 10/10 通过）。

### 3.42 标签拖拽、侧栏右键菜单、调试线程/条件断点/attach、About/Runs 用例（2026-12-05）

- **通用右键菜单**：`context_items`/`context_kind` 替换硬编码 `CONTEXT_ITEMS`；编辑器右键
  仍复制/剪切/粘贴/全选，侧栏右键改为「新建文件/新建文件夹/重命名/删除/刷新」
  （`run_sidebar_action`）。箭头/Enter 选择数量也改用动态条目。
- **标签拖拽重排**：`tab_drag` 记录按下标签，移动时按 `TAB_START_X/TAB_WIDTH` 计算目标并
  `swap`（同步 `active` 下标），松手清除；E2E `tabdrag`（Ctrl+N 后把第一个标签拖到第二个位置）。
- **调试增强**：
  - 线程：stopped 后请求 DAP `threads`，面板显示「线程：名字 (id)」，`STATE.debug.threads`；
    `debug` 用例断言含 `MainThread (1)`。
  - 条件断点：`Breakpoints` 增加 `set_condition/condition_for`（toggle 移除时清条件）；
    命令 `调试：条件断点`（`breakpoint condition`）在当前行弹内联输入，Enter 提交并
    `setBreakpoints` 带 `condition`；`STATE.debug.conditions`。
  - attach：`调试：附加`（`debug attach`）读 `MYNOVA_DAP_ATTACH=<pid 或 host:port>`，
    initialize → attach → configurationDone；`debugattach` 用例用 mock 断言暂停在 `:1`。
- **E2E 工具**：`e2e-core` 新增 `right_click_at` + `--right-click`，用于侧栏菜单；
  每次运行前 `ensure_capslock_off()`——CapsLock 开着会让字母全变大写，曾导致整轮
  `projectsearch`（查询 `DEF` 命中 0）莫名全红。
- **About/Runs**：`关于 MyNova` 现在打开真正的 `about_modal`（原来只有状态栏提示）；
  fixture 增加 `.mynova/runs/run-demo.json`，`runs` 用例断言「运行记录 (1)」标题。
- **CI**（第 4 项）：本地 `yaml.safe_load` 验证 jobs/steps、无 job 级 `if`、
  `continue-on-error=false`、timeout 40；GitHub 实跑仍需在远端观察（本地无法复现
  hosted runner 桌面）。

计数：`cargo test --workspace` **237 passed / 22 套件 / 0 warning**；E2E 默认 34 条
（+opt-in 2 条，共 36 条），新用例 6/6 通过。

### 3.43 调试线程切换、清除条件、运行记录删除（2026-12-05）

- **线程切换**：`DebugUi.thread_id/thread_selected`；暂停后 `threads` 列表里当前线程标 `▸`；
  面板可见且调试暂停时 ↑↓ 选线程、Enter 用 `stackTrace(threadId)` 换帧（`switch_debug_thread`）。
  `STATE.debug.thread_id/thread_selected/frame_names`；E2E `debugthreads` 切到 Worker，帧名 `worker`。
- **清除条件断点**：命令 `调试：清除条件断点`（`breakpoint clear condition`）清当前行条件并同步适配器；
  E2E `debugcondclear` 先设 `x` 再清除，断言条件空、断点行保留。
- **运行记录删除**：`run::remove` + 面板 Delete 键/命令 `删除运行记录`（`delete run`），删除后重载列表；
  单测覆盖“删掉再删返回 false”。UI 删除未做 E2E（会改动 fixture 仓库），只测了函数层。
- **回归守卫**：新增单测「每个 `PALETTE_ALIASES` 目标都必须在 `PALETTE_COMMANDS` 里」——
  本轮就踩了 `breakpoint clear condition` 命令存在但没进面板列表，输入后显示「没有匹配的命令」。
- **踩坑**：线程切换的 ↑↓/Enter 分支最初没排除命令面板，导致 `debug` 用例第三次 Enter 被
  当成「切换线程」（面板停在「已切换线程：MainThread」）。现在该分支要求
  `palette/completion/condition_input` 都为空才生效。
- **CI**：本机没有 git remote，也没有 `gh` CLI，无法观察 GitHub Actions 首跑；YAML 结构已本地
  `yaml.safe_load` 校验，远端结果待有 remote/CI 权限时补。

计数：`cargo test --workspace` **238 passed / 22 套件 / 0 warning**；E2E 默认 36 条
（+opt-in 2 条，共 38 条）。

### 3.44 补全 snippet/文档清洗、运行记录删除 E2E（2026-12-05）

- **snippet 展开**：`expand_completion_text` 去掉 `${n:label}`、`${n|a,b|}`、`$0` 标记，
  返回 (纯文本, 光标字符偏移)；`accept_completion` 插入后把光标放到首个占位符之后
  （不实现 Tab 跳转/多占位符选择）。
- **文档清洗**：`plain_documentation` 取首行并去掉 `* _ ` # >` 和 `[label](url)` 语法，
  状态栏不再显示原始 Markdown。
- **运行记录删除 E2E**：`cases.ps1` 新增 `FolderCopy` —— 把 fixture 文件夹复制到临时目录再启动，
  跑完删除副本；`runsdelete` 在副本里 Delete 唯一记录，断言标题变「运行记录 (0)」。
- 三个新单测：snippet 展开（含 `$0`/`${n|a,b|}`）、Markdown 清洗。

计数：`cargo test --workspace` **240 passed / 22 套件 / 0 warning**；E2E 默认 37 条
（+opt-in 2 条，共 39 条）。

### 3.45 snippet Tab 跳转、快捷键模态、CI 预检（2026-12-05）

- **多占位符 Tab 跳转**：`expand_completion_text` 返回占位符区间列表；`accept_completion` 把
  区间平移到插入位置并选中第一个；`advance_snippet` 在 Tab 时依次选中下一个，越过最后一个后
  收起并清空；任何非 Tab 按键清空跳转状态。新增 `normalize_completion_items`（按 label
  排序、同 label/insert_text 去重），单测覆盖排序去重。
- **快捷键模态**：命令 `键盘快捷键`（`shortcuts`）打开 `shortcuts_modal`，`STATE.shortcuts`；
  E2E `shortcuts`。
- **运行详情**：详情页增加 `duration` 秒数；E2E `runsdetail` 断言 `id: run-demo` + `duration:`。
- **CI 预检**：新增 `tools/ci_check.ps1`（秒级）：yaml 解析、E2E job 无 job 级 `if`、
  `continue-on-error=false`、timeout、摘要/artifact 步骤、`cases.ps1`/`summarize.ps1` BOM 与
  语法、E2E 日志路径一致；可选 `-RunBuild/-RunTests`。本机没有 remote/gh，远端首跑仍待观察。
- **真实 attach 尝试（未接入）**：用 `debugpy --listen --wait-for-client` + 内置断点做 opt-in
  用例，实测 attach 后只收到 terminated（脚本跑完），没有 stopped；已删除该未通过用例，
  保留应用侧改进（attach 参数带 `connect` 对象、attach 成功后再发 setBreakpoints）。
  结论：需要更完整的 debugpy attach 路径映射/断点时序，暂列未完成。

计数：`cargo test --workspace` **241 passed / 22 套件 / 0 warning**；E2E 默认 39 条
（+opt-in 2 条，共 41 条）。

### 3.46 补全按类型排序、运行记录导出、面板按键让位命令面板（2026-12-05）

- **补全类型权重**：`lsp::CompletionItem` 增加 `kind`（LSP kind）；`normalize_completion_items`
  按「方法/函数(2,3) → 构造/类/关键字(4,7,9) → 字段/变量(5,6) → 其它」排序，再按 label 排序、
  同 label+insert_text 去重；单测覆盖权重与去重。
- **运行记录导出**：`run::export` 写 `<root>/.mynova/exports/<id>.json`；命令
  `导出运行记录`（`export run`）；单测覆盖导出文件内容；E2E `runsexport`（临时副本）断言
  状态栏「已导出运行记录」。
- **又一个“面板抢 Enter”**：`runsexport` 第一次失败，原因是运行记录面板的 Enter 分支先于
  命令面板执行，把 Enter 当成“打开详情”。给 `show_runs/show_outline/show_conflicts/
  show_schemes` 四个键盘分支都加上 `palette.is_none()` 前置条件（和线程切换那次的修法一致）。
- **真实 attach 仍阻塞**：本地 DAP 探针（手写 Content-Length 帧）卡在阻塞读，未得出结论；
  结合上次「attach 后只收到 terminated」，暂不进用例，保持 HACKING 3.45 的结论。
- **CI 预检实跑**：`tools/ci_check.ps1 -RunBuild -RunTests` → 7/7 PASS。注意本机
  `mynova-mcp.exe` 被 DSH 的 MCP 服务占用，`cargo build --workspace` 无法替换它，
  所以本地 RunBuild 用 `cargo check --workspace` + `cargo build -p mynova-app`；CI 机器上没有这个占用。

计数：`cargo test --workspace` **241 passed / 22 套件 / 0 warning**；E2E 默认 40 条
（+opt-in 2 条，共 42 条）。

### 3.47 attach 根因（部分）、签名占位符、方案导出（2026-12-05）

- **attach 根因**：打开 `MYNOVA_DEBUG_DAP=1` 记录 DAP 收发后看到 debugpy 直接拒绝：
  `"connect" and "host"/"port" are mutually exclusive`。之前我们同时发了两者，所以 attach 一直失败。
  现在只发 `{"connect":{"host","port"}}`；attach 响应超时放宽到 20s。
- **仍阻塞**：connect-only 后 adapter 发 `debugpyWaitingForServer`，没有 stopped；
  改 processId attach 时 adapter 要 ~4s 才 `initialized`，之后仍未停到断点。
  真实 attach 用例依旧没有接入，`MYNOVA_DEBUG_DAP` 日志开关保留便于下次排查。
- **签名占位符**：服务器只给 `name()` + detail 签名时，`signature_placeholders` 从
  `def f(a: int, b=1)` 生成 `${1:a}, ${2:b}`（跳过 self/cls、支持 *args），再由 snippet
  展开逻辑插入；单测覆盖。
- **方案导出**：`scheme::export` 写 `<root>/.mynova/exports/scheme-<id>.json`；命令
  `导出方案`（`export scheme`）；单测 + E2E `schemeexport`（临时副本，状态栏「已导出方案」）。

计数：`cargo test --workspace` **243 passed / 22 套件 / 0 warning**；E2E 默认 41 条
（+opt-in 2 条，共 43 条）。

### 3.48 签名默认值、导出目录面板、attach 探针记录（2026-12-05）

- **签名默认值**：`signature_placeholders` 对 `b=1` 生成 `${2:1}`（默认值直接作为占位符
  文本，Tab 可保留默认）；仍跳过 `self/cls`、支持 `*args`；单测同步。
- **导出目录**：命令 `导出目录`（`exports`）读 `<root>/.mynova/exports`，底部面板标题
  「导出目录 (N)」，列文件，Esc 关闭；`show_exports` 分支独立于 runs/schemes。
  E2E `schemeexport` 扩成三步：导出方案 → 导出目录 → 断言列出 `scheme-demo.json`。
- **attach 探针**：换 `debugpy.listen` 目标后仍只到 `debugpyWaitingForServer`；
  `python -m debugpy.adapter --help` 只有 `--port`（debugServer 模式，DAP over TCP），
  没有 connect 参数。结论：要跑真实 attach，需要“stdio↔DAP-TCP 桥”或让 adapter 走 server 模式，
  当前 DapClient 只支持 stdio，暂不继续。

计数：`cargo test --workspace` **243 passed / 22 套件 / 0 warning**；E2E 默认 41 条
（+opt-in 2 条，共 43 条）。

### 3.49 E2E 组合键稳定性、占位符选中、CI 远端信息（2026-12-05）

- **组合键抖动（未完全解决）**：完整跑里 `folding`（Alt+V）、`git`、若干 Ctrl+Shift+P 偶发
  “按键进正文”。试过把 e2e-core 的 `MODIFIER_HOLD_MS` 35→60、`KEY_HOLD_MS` 35→50、
  `STEP_MS` 20→30，**没有改善**，已回退到 35/35/20。
- **真正的两个环境修复**：
  1. E2E 现在用 `MYNOVA_SETTINGS` 指向每轮唯一的临时文件——之前共享
     `%APPDATA%\MyNova\settings.json`，`recent` 文件/文件夹、窗口高度、`format_on_save`
     会串进下一轮，造成顺序相关的怪失败。
  2. 重试前先杀掉上一轮记录的应用 PID、`Wait-Process` 等它退出；旧 `*.app.log` 被占用时
     改用带随机后缀的日志名，避免 "file in use" 中断整轮。
  这两条之后全量 41/41 通过（8 条重试，见 RESULTS）。
- **占位符选中**：接受 snippet 后光标放到第一个占位符**起点**（selection=整个占位符），
  Tab 跳转同样把光标放在范围起点。
- **CI 远端信息**：`ci_check.ps1` 增加 INFO：无 `git remote`、无 `gh` 时明确打印
  “首跑无法在本地触发/查询”，不伪装成通过。
- **attach 仍阻塞**：`debugpy --connect` 要求目标主动连 server，adapter 又只有 `--port`
  server 模式；要打通得给 `DapClient` 加 TCP transport，当前只支持 stdio，继续列为未完成。

计数：`cargo test --workspace` **243 passed / 22 套件 / 0 warning**；E2E 默认 41 条
（+opt-in 2 条，共 43 条）。

### 3.50 文档纠偏 + 项目搜索大小写/全词（2026-12-05）

- **文档纠偏**：README 删掉过时的“终端命令面板”行；终端限制改回“只有 PTY，PTY 创建失败只提示
  错误”；“没有 LSP 之外的代码操作”改为“已有重命名符号/格式化文档，缺 quick fix、hover、
  签名帮助、跨文件诊断”；attach 行明确标注“真实 debugpy 链路未跑通，仅 launch 已验证”。
- **代码同步**：`toggle_terminal` 的失败提示从“回退命令面板”改为“PTY 不可用：{err}”
  （本来就没有命令面板回退），注释同步为“终端（PTY）”。
- **项目搜索增强**：新增 `explorer::SearchOptions { case_sensitive, whole_word }` 与
  `SearchIndex::search_with`；**默认改为忽略大小写**，全词匹配按 `\w/下划线` 边界判断。
  命令面板新增「项目搜索：区分大小写 / 全词匹配」（别名 `search case` / `search whole word`），
  `STATE.search` 增加 `case_sensitive/whole_word`。新单测覆盖默认忽略大小写、大小写敏感、
  全词（`order` 不命中 `orderly`）。
- **STATE 下一步刷新**：删掉已完成的线程/条件断点/标签拖拽，改为 attach TCP spike、搜索上下文、
  E2E 抖动、调试面板、P1/P2 清账、CI。

计数：`cargo test --workspace` **244 passed / 22 套件 / 0 warning**；E2E 默认 41 条
（+opt-in 2 条，共 43 条）。

### 3.51 attach TCP transport（spike 产物，2026-12-05）

- **DapClient 双传输**：`stdin` 改成 `Option<Box<dyn Write + Send>>`、`child` 改成
  `Option<Child>`；新增 `DapClient::connect_tcp(host, port)`（TcpStream + `spawn_reader`
  泛型化），stdio 路径行为不变。单测用本机 TcpListener 起一个假 DAP 端点，验证
  `initialize` 请求/响应能过 TCP。
- **GUI 接入**：`start_debug_attach` 支持 `MYNOVA_DAP_TCP=host:port` 直接连 DAP 端点
  （否则仍按 `MYNOVA_DAP`/debugpy.adapter  spawn），attach 超时 20s。
- **E2E 验证**：新增 `tools/mock_dap_tcp.py`（TCP DAP mock：initialize/attach/
  setBreakpoints/configurationDone/threads/stackTrace/scopes/variables/continue），
  用例 `debugattachtcp`：`MYNOVA_DAP_TCP=127.0.0.1:5682` + F9 + `debug attach`，
  断言暂停在 `tcp.py:1` —— **一次通过**，TCP 传输全链路可用。
- **真实 debugpy 仍不通**：`python -m debugpy.adapter --port 5683` 连上后同样只发
  `debugpyWaitingForServer`（internal port），说明 debugServer 模式还在等目标/内部握手，
  attach 语义不是“连上 DAP 端口就能停”。下一步要读 debugpy 源码/日志，或改用
  `debugpy --connect` 让目标连 adapter（方向反过来）。

计数：`cargo test --workspace` **245 passed / 22 套件 / 0 warning**；E2E 默认 42 条
（+opt-in 2 条，共 44 条）。

### 3.52 搜索正则/上下文、调试求值/异常过滤器/断点列表（2026-12-05）

- **项目搜索**：`SearchOptions` 增加 `regex`；`regex` crate 编译一次、大小写由
  `case_insensitive` 控制，`whole_word` 仍按 `\w` 边界；非法正则返回空并记录
  `last_error`（状态栏提示）。`SearchHit` 增加 `before/after` 上下文行，Content 面板
  Search 模式显示 `↑/↓`。命令面板新增 `项目搜索：正则`（`search regex`）与
  `项目搜索：命中上限`（200↔1000，`search limit`）；`STATE.search` 增加
  `regex/max_hits`。单测：正则命中、上下文、非法正则、上限。
- **调试面板**：断点列表（`● file:line` + 条件）与最近求值结果进面板；
  `调试：求值`（`debug evaluate`，输入表达式 → DAP `evaluate`，`STATE.debug.eval_result`）；
  `调试：异常过滤器`（`debug exceptions`，切换 `setExceptionBreakpoints` filters=raised，
  `STATE.debug.exception_filters`）；`调试：重启`（`debug restart`，stop + 重新 launch）。
  mock（stdio/TCP）都补了 `evaluate`/`setExceptionBreakpoints`。
  E2E `debugwatch`：F9 → debug start → debug evaluate 输入 x → 断言 `x = 42` + 面板 `●`。
- **踩坑**：线程切换分支只排除了 palette/completion/condition_input，没排除
  `eval_input`，导致求值输入里的 Enter 被当成“切换线程”。已补条件。
- **真实 attach**：又试了“目标 `debugpy --connect` 连 adapter server”的方向，adapter
  仍没有 DAP 事件（协议方向未定），继续列为阻塞。

计数：`cargo test --workspace` **245 passed / 22 套件 / 0 warning**；E2E 默认 43 条
（+opt-in 2 条，共 45 条）。

### 3.53 文档单一来源 + gui.rs 拆分（2026-12-06）

- **`tools/docs_check.ps1`**：跑 `cargo test --workspace` 汇总测试数、从 `cases.ps1` 数
  E2E 总数/默认/opt-in，检查三个 ps1 的 BOM+语法；`-Write` 时把 README/STATE/docs-e2e
  的计数与日期写回。默认 dry-run。先修了脚本自身一个坑：PowerShell 5.1 在
  `$ErrorActionPreference='Stop'` 下会把 cargo 的 stderr 当终止错误，调用 cargo 前后临时放宽。
- **gui.rs 拆分（include! 方案）**：`gui_terminal.rs`（终端面板 7 个方法）、
  `gui_debug.rs`（调试 14 个方法）、`gui_search.rs`（项目搜索 3 个方法），gui.rs 末尾
  `include!` 进来，保持同一模块作用域（避免整文件改 mod 的可见性大改）。
  gui.rs 从 ~390KB 降到 ~342KB；`cargo test` 245 全过、0 warning。
  注意：`rustfmt` 不会自动格式化 include 的文件，格式化时要手动带上。
- **Trust pass**：README/STATE/docs-e2e 的测试数、E2E 数已由脚本核对；README 里
  “20MB / 200 步 / 64MB / LSP 超时 10/4/3s”等数字与代码一致。

计数：`cargo test --workspace` **245 passed / 22 套件 / 0 warning**；E2E 默认 43 条
（+opt-in 2 条，共 45 条）。

### 3.54 真实 debugpy attach 打通 + 继续拆 gui.rs + CI 文档门禁（2026-12-06）

- **attach 语义（终于解开）**：读 `debugpy/adapter/clients.py` 后确认：
  - `attach` 的 `connect: {host, port}` 只做校验，adapter 内部仍 `servers.serve()` 并等
    目标连回来；真正“等目标连过来”的模式是 **`listen: {host, port}`**（adapter 监听，
    目标用 `debugpy --connect host:port` 连它）。
  - `attach` 的 response 会延后到 `configurationDone` 之后，**不能同步等**（否则死锁）。
  实现：`MYNOVA_DAP_LISTEN=host:port` → 发 `{"listen":{...}}`；attach 改用
  `send_request` 后紧接 setBreakpoints/configurationDone。手工验证：
  `MYNOVA_DAP_LISTEN=127.0.0.1:5679` + 目标 `python -m debugpy --connect 127.0.0.1:5679
  fixture.py` → `active=true`、暂停 `listen_demo.py:1`。
- **自动化暂缺**：opt-in E2E 尝试用后台 PowerShell 延时启动目标，出现连接过早被拒/
  重试挂起；已把该用例和 helper 撤掉（fixture `attach_demo.py` 留给手工）。
  要做稳定自动化，需要 harness 支持“attach 监听就绪后再启动目标”的编排。
- **gui.rs 继续拆**：`gui_content.rs`（content_lines/activate_content_row/show_exports_panel）
  与 `gui_modals.rs`（整段模态框链 → `fn modal_view`）；gui.rs 从 ~342KB 降到 ~332KB。
- **CI 文档门禁**：`ci.yml` 的 e2e job 增加 `docs_check.ps1 -SkipTests -FailOnChange`
  步骤；计数漂移会让 CI 直接失败。docs_check 增加 `-FailOnChange`。

计数：`cargo test --workspace` **245 passed / 22 套件 / 0 warning**；E2E 默认 43 条
（+opt-in 2 条，共 45 条）。

### 3.55 attach 自动化、Notebook 打开真实文件、gui.rs <300KB（2026-12-06）

- **真实 attach 自动化**：新增 `tools/attach_wait.py`：用 **bind 探测**（不是 connect，
  避免占用 adapter 的单客户端）等 `127.0.0.1:5679` 被 adapter 监听，再启动
  `debugpy --connect`。cases.ps1 增加 opt-in `debugattachreal`（Prepare 起 launcher，
  Cleanup 按 pid 文件杀目标），断言暂停 `attach_demo.py:1` —— 一次通过。
- **Notebook 产品化第一步**：`run_notebook_source(source)` 复用原 demo 逻辑；
  `Notebook：打开`（`notebook open`）从 `MYNOVA_NOTEBOOK` 或文件对话框读真实 `.ipynb`，
  解析并执行全部代码单元。E2E `notebookopen` 用 fixture `demo.ipynb`，断言 3 单元 +
  输出 42/hello notebook。
- **gui.rs 继续拆分**：`gui_panels.rs` 收纳 `panel_view`（底部面板）、`terminal_view`、
  `sidebar_view`、`build_status`（状态栏组装）；gui.rs 从 ~332KB 降到 **299.5KB**，低于 300KB 目标。
- 计数：E2E 现在 47 条（44 默认 + 3 opt-in：debug-real / debugattachreal / ssh）。

计数：`cargo test --workspace` **245 passed / 22 套件 / 0 warning**；E2E 默认 44 条
（+opt-in 3 条，共 47 条）。

### 3.56 手动编码、SSH 读远程文件、Notebook 原始 JSON、CI 预案（2026-12-06）

- **手动编码**：`fileio::read_file_as(path, encoding)` 支持 UTF-8 / UTF-8 BOM /
  UTF-16 LE/BE / GBK 强制解码；命令 `编码：UTF-8 / GBK / UTF-16`（`encoding utf8` 等）
  重开当前文件，`STATE.encoding` 暴露当前编码。fixture `gbk.txt` + E2E `encoding`。
- **SSH 读远程文件**：`SSH：读取远程文件`（`ssh read`）用 `MYNOVA_SSH_REMOTE`（默认
  `remote_demo.py`）`cat` 到本地临时副本并打开；fixture server 对 `remote_demo.py`
  返回 `print('remote')`。opt-in E2E `sshread` 通过。
- **Notebook**：`Notebook：编辑原始 JSON`（`notebook edit`）把 `.ipynb` 当 JSON 文本打开，
  可编辑/保存；单元格 UI 仍未做（执行用 `Notebook：打开`）。
- **CI 预案**：`ci.yml` 加 `workflow_dispatch`；新增 `docs/CI.md`（本地等价检查、opt-in
  用例、artifact、远端首跑步骤）；`ci_check.ps1` 增加“CI 含 docs_check 门禁”检查。
  本机仍无 remote/gh，远端首跑未发生。
- **未做**：右侧面板拖宽、栈帧点击切换、Watch 列表（本轮时间用在上面四项）。

计数：`cargo test --workspace` **245 passed / 22 套件 / 0 warning**；E2E 默认 45 条
（+opt-in 4 条，共 49 条）。

### 3.57 Notebook 文本优先：py:percent 源格式（2026-12-06）

- **`mynova-notebook::cells`**：`parse_percent` / `serialize_percent`——`# %%` 切 cell，
  `# %% [markdown]` 标 markdown，第一个标记前的内容算 code cell，空 cell 丢弃；3 条单测
  （含 roundtrip）。
- **统一打开**：`Notebook：打开` 现在看内容自动分流——以 `{` 开头走 `.ipynb` 解析，否则按
  py:percent 文本解析；两者都执行 code cell 并进 `notebook_outputs`。
- **E2E**：fixture `cells.py`（3 cell：code / markdown / code），`notebookpercent` 断言
  3 单元、输出 42 + hello notebook，与 ipynb 用例共用同一断言。
- **未做**（按“文本优先”路线）：`.py` 另存/序列化回写、sidecar 输出、cell UI、
  MCP `list_cells/edit_cell/run_cell`。

计数：`cargo test --workspace` **249 passed / 22 套件 / 0 warning**；E2E 默认 46 条
（+opt-in 4 条，共 50 条）。

### 3.58 Notebook 文本源闭环：另存 .py / 导出 .ipynb（2026-12-06）

- **`Notebook：另存为 .py`**（`notebook save py`）：用 `serialize_percent` 把当前
  Notebook 的 cells 写成 `# %%` 文本；**`Notebook：导出 .ipynb`**（`notebook export ipynb`）
  用 `Notebook::to_json` 写 nbformat 4.5。输出路径优先 `MYNOVA_NOTEBOOK_OUT`，否则文件对话框。
- `notebook_source` 记录最近一次打开的源文本；`notebook_cells()` 按内容自动区分
  ipynb/percent，两个命令共用。
- E2E：`notebooksavepy`（输出文件含 `# %%` 与 `hello notebook`）、`notebookexport`
  （读回 JSON：`nbformat=4`、3 cells），均一次通过。单测补 `to_json` roundtrip。
- **仍未做**：sidecar 输出、cell UI、MCP cell API、把 `.py` 保存回原文件而不是另存。

计数：`cargo test --workspace` **250 passed / 22 套件 / 0 warning**；E2E 默认 48 条
（+opt-in 4 条，共 52 条）。

### 3.59 Notebook 输出 sidecar（2026-12-06）

- **`mynova-notebook::sidecar`**：`sidecar_path(doc)` →
  `<doc_dir>/.mynova/notebook/<stem>/outputs.json`；`write_sidecar(doc, outputs)` 写
  `{source, outputs}` JSON。单测覆盖路径与内容。
- GUI：`notebook_doc` 记录最近打开的源文件；执行成功后自动写 sidecar，状态栏显示路径；
  内置 demo 不写（无源文件）。`STATE.notebook` 增加 `doc` / `sidecar`。
- E2E：`notebooksidecar`（Prepare 把 demo.ipynb 复制到临时目录，Env 用 **scriptblock**
  求值——cases.ps1 新增 Env 支持 scriptblock），断言 sidecar 含 `42`/`hello notebook`。
  为避免把 `.mynova` 写进 fixtures，cases.ps1 默认 `MYNOVA_NOTEBOOK_SIDECAR=0`，
  sidecar 用例显式设 `1`。
- 仍未做：保存回原文件、cell UI、MCP cell API。

计数：`cargo test --workspace` **251 passed / 22 套件 / 0 warning**；E2E 默认 49 条
（+opt-in 4 条，共 53 条）。

### 3.60 Notebook cell UI：只读列表 + 单 cell 执行（2026-12-06）

- 解析后的 cells 存 `notebook_cell_list`，面板改为 `单元 i/N：↑/↓ 选择，Enter 运行`
  + 每个 cell 一行（`>` 选中、kind、首行预览）+ 输出区。
- `↑/↓` 移动 `notebook_selected`，`Enter` 调 `run_notebook_cell`：按需启动**持久内核**
  （`MYNOVA_PYTHON` / `MYNOVA_NOTEBOOK_KERNEL`），只执行当前代码 cell，输出追加到
  `notebook_outputs` 并刷新面板；Esc 关闭面板。
- `STATE.notebook.selected` 暴露选择下标。E2E `notebookcells`：打开 cells.py → ↓↓ → Enter，
  断言选中第 3 个 cell、面板 `单元 3/3`、状态 `单元 3 执行完成`。
- 仍未做：cell 编辑/增删、保存回写、MCP cell API、富输出。

计数：`cargo test --workspace` **251 passed / 22 套件 / 0 warning**；E2E 默认 50 条
（+opt-in 4 条，共 54 条）。

### 3.61 MCP Notebook cell API（2026-12-06）

- `mynova-mcp` 依赖 `mynova-notebook`，新增 6 个工具：
  `notebook_cells`（index/kind/lines/chars/preview）、`notebook_read_cell`、
  `notebook_edit_cell`（按扩展名保留 `.py`/`.ipynb` 格式，临时文件 + rename 原子写回）、
  `notebook_run_cell`（新内核跑 0..=index，**确定性前缀**）、`notebook_run_all`、
  `notebook_outputs`（读 GUI 写的 sidecar）。
- `path` 支持相对 `root`；内核用 `MYNOVA_PYTHON` / `MYNOVA_NOTEBOOK_KERNEL`。
- 单测：`notebook_tools_edit_read_and_outputs`（list/read/edit/缺 sidecar 报错）+
  `notebook_run_all_uses_kernel`（真实 `tools/notebook_kernel.py`，无 python 时跳过），
  MCP crate 11 passed。
- 工具数 3 → 9；README MCP 小节同步（顺带修了旧的代码围栏/`root` 乱码）。

计数：`cargo test --workspace` **253 passed / 22 套件 / 0 warning**；E2E 默认 50 条
（+opt-in 4 条，共 54 条）。

### 3.62 cell 增删/写回、外部修改自动重载、安全用例、CI 本地预检（2026-12-06）

- **cell 增删 + 写回**：新命令 `Notebook：保存回源文件` / `新增代码 cell` / `删除选中 cell`；
  `persist_notebook_cells()` 按扩展名序列化（`.py` percent、`.ipynb` nbformat）并写源文件；
  删除后 clamp 选中。E2E `notebookedit`（临时副本删 2 加 1，断言 count/selected/文件内容）。
  坑：e2e 的 `delete` token 会被解析成 DELETE 键，所以另加别名 `notebook remove cell`。
- **MCP/GUI 状态互通（轮询）**：`poll_notebook_file()` 每 500ms 看源文件 mtime，
  变化则重读、重解析、刷新面板并提示“检测到文件变化，已重新加载”；`main.rs` 在
  notebook 打开时保持 160ms 周期唤醒。手工验证：外部 append 一个 cell 后 GUI 自动变成
  4 个 cell。**不共享内核会话**。
- **安全**：新增单测 `drops_outputs_and_rich_types_on_import`——导入含
  `application/javascript` / `<script>` / 未知 output 的 ipynb，解析只保留 cell 文本，
  `to_json` 输出不含这些富输出（当前渲染本来就只渲染文本）。
- **CI**：本机无 remote/gh，无法跑 GitHub Actions 首跑；已跑本地等价预检
  `ci_check.ps1 -RunBuild`：5 项静态 + `cargo check --workspace` + `cargo build -p mynova-app`
  全 PASS。`docs/CI.md` 已写明远端首跑步骤。
- 仍未做：cell 源码内联编辑（现在只能改文件/另存 JSON）、MCP 与 GUI 共享内核。

计数：`cargo test --workspace` **254 passed / 22 套件 / 0 warning**；E2E 默认 51 条
（+opt-in 4 条，共 55 条）。

### 3.63 cell 内联编辑、MCP→GUI sidecar、富输出白名单（2026-12-06）

- **cell 内联编辑**：`F2` 或 `Notebook：编辑选中 cell` 把 cell 源码放进新标签（`file_path=None`，
  标题 `cell N 编辑`），`Ctrl+S` 拦截：写回 `notebook_cell_list` → 按格式写源文件 → 清 modified
  并 `update_title()`（否则标题一直带 `*`，E2E 标题守卫会抓）。E2E `notebookcelledit`：
  临时副本 F2 → Ctrl+A → 输入 99 → Ctrl+S，断言源文件含 99、状态“cell 已写回源文件”。
- **MCP→GUI 互通**：MCP 的 `notebook_run_*` 现在把输出写 sidecar，返回 `{cells, sidecar}`；
  GUI `poll_notebook_sidecar()` 每 500ms 看 sidecar mtime，变化就把 outputs 载入面板并提示。
  手工验证：外部写 `outputs.json`（**无 BOM**）后 GUI 显示 `from-mcp-77`。
- **富输出白名单**：`mynova_notebook::safe_outputs()` 只取 `text/plain` / `text/markdown` /
  图片占位符 / 去标签后的 `text/html`（不执行 HTML/JS），JS MIME 输出 `[omitted: script output]`；
  `Notebook：查看已有输出` 展示。单测覆盖 rich-42 / image / html / javascript；E2E `notebookoutputs`。
- **CI**：仍无 remote/gh，第 4 项**无法远端首跑**，只保留本地预检与 `docs/CI.md` 步骤。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 53 条
（+opt-in 4 条，共 57 条）。

### 3.64 共享内核 IPC、图片查看、表格富输出（2026-12-06）

- **共享内核（GUI ↔ MCP）**：命令 `Notebook：启动本地内核服务` 在 127.0.0.1:0 起 TCP
  （非阻塞，render 里 poll），每连接一行 JSON：`{"cmd":"run_cell","index":N}` →
  用 GUI 的持久内核执行，输出进面板，回 `{"ok":true,"stdout":...,"result":...}`。
  MCP 新工具 `notebook_gui_run_cell {port,index}` 连过去；单测用假 TCP server 验证协议，
  手工验证 `run_cell index=2` 回 `hello notebook` 且 GUI 状态更新。
  注意：只绑 127.0.0.1，端口由 GUI 每次随机分配，`STATE.notebook.ipc_port` 可读。
- **图片输出**：`safe_images()` 白名单 `image/png`、内联 base64 解码、单张上限 8MB；
  命令 `Notebook：打开图片输出` 导出到 `%TEMP%/mynova-notebook-images/<stem>/` 并用系统
  查看器打开第一张。**不做 GPU 纹理渲染**（避免引入图片解码依赖）。
- **表格富输出**：`text/html` 先按 `<tr>/<td>` 解析成 `[table] a | b` 行，行内再去标签；
  解析失败退回 `[html] ...`。E2E fixture `outputs.ipynb` 含表格，断言 `[table] a | b`。
- **CI**：仍无 remote/gh，第 4 项无法远端首跑；本地预检已过。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 53 条
（+opt-in 4 条，共 57 条）。

### 3.65 IPC token、表格对齐、PNG 字符缩略图（2026-12-06）

- **IPC 握手**：启动内核服务时生成一次性 `ipc_token`（时间戳⊕pid），写进
  `STATE.notebook.ipc_token` 和状态栏；服务端校验 `request["token"]`，不匹配回
  `{"ok":false,"error":"unauthorized"}`。MCP `notebook_gui_run_cell` 增加必填 `token`，
  单测假 server 断言 token 被带上。边界：token 在状态栏可见，同机进程仍可读 STATE
  环境（调试开关 `MYNOVA_DEBUG_STATE` 才输出），不是跨用户安全边界。
- **表格对齐**：`html_table_rows` 先收集二维 cells，按列宽补空格，再拼 ` | `；
  多行表格输出等宽文本。单测仍覆盖单行，E2E `notebookoutputs` 断言 `[table] a | b`。
- **PNG 缩略图**：新增 `png` 依赖与 `thumbnail_lines(bytes, max_w, max_h)`：解码 PNG
  （EXPAND/STRIP_16）、按亮度映射 ` .:-=+*#%@`，最多 40×10；命令 `Notebook：图片缩略图`
  把前两张图画进面板。**这是字符缩略图，不是 GPU 纹理内嵌**。
- **CI**：无 remote/gh，仍无法远端首跑；本地 `ci_check -RunBuild` 已过。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 53 条
（+opt-in 4 条，共 57 条）。

### 3.66 面板内嵌 RGB 图片、CJK 宽度、token 生命周期（2026-12-06）

- **内嵌图片（真颜色）**：`Frame` 增加 `panel_image: Option<PanelImage>`（width/height/
  行优先 RGB）。Renderer 在面板区域把每个像素画成 `scale×scale` 的矩形（复用
  `push_rect` 颜色管线，不新增纹理/着色器），最多 96×48；面板标题变「图片预览（PNG）」。
  `mynova_notebook::inline_image()` 用 `png` 解码并最近邻采样；命令 `Notebook：图片内嵌`
  （`notebook inline image`）。E2E `notebookimage` 用 8×4 PNG，断言 `STATE.notebook.image`。
- **CJK 表格对齐**：`display_width()` 把 CJK/全角/emoji 记 2 列，列宽与补齐都用它；
  单测 `table_pads_cjk_display_width`（`中文` 与 `x` 对齐）。
- **token 生命周期**：新增 `Notebook：关闭本地内核服务`（`notebook stop serve`）；
  窗口 exiting 时 `stop_notebook_ipc()` 自动关；token 只写日志 + `STATE.ipc_token`，
  不再出现在状态栏。
- **CI**：无 remote/gh，第 4 项仍无法远端首跑。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 54 条
（+opt-in 4 条，共 58 条）。

### 3.67 wgpu 纹理图片、图文共存、token 只走 stdout（2026-12-06）

- **wgpu 纹理管线**：新增 `ImageVertex {pos,uv}` + `IMAGE_SHADER`（textureSample）+ 独立
  `image_pipeline`，复用 text 的 bind group layout（texture+sampler）；面板图片按
  `image_key`（尺寸+像素 hash）上传 `Rgba8Unorm` 纹理并缓存，每帧画 6 个顶点。
  坑：图片顶点最初用屏幕像素坐标，被画到裁剪空间外；改为
  `x/width*2-1, 1-y/height*2` 后可见。
- **图文共存**：图片占面板右侧最多 40% 宽、垂直居中；文本行按剩余宽度 `fit_text`，
  左边 cell 列表/输出、右边图片同屏（E2E `notebookimage` 截图可见渐变图）。
- **token 只走 stdout**：启动服务时打印一行
  `MYNOVA_NOTEBOOK_IPC=127.0.0.1:<port> MYNOVA_NOTEBOOK_IPC_TOKEN=<token>`；
  `STATE.notebook` 不再含 token。MCP 调用方从 stdout 读这一行。
  同时修了 IPC 读请求的坑：`reader.take(64K).read_line` 在带读超时时会直接 Err 关闭连接，
  改成 `BufReader::read_line` + 10s 超时后手工验证 `run_cell` 正常回 `hello notebook`。
- **CI**：无 remote/gh，仍无法远端首跑。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 54 条
（+opt-in 4 条，共 58 条）。

### 3.69 图片 box-filter 降采样、IPC 文件 + bundle 环境变量（2026-12-06）

- **图片质量**：`inline_image` 从最近邻改成 **box filter 面积平均**（按输出像素覆盖的
  源块求均值），仍 256×128 上限、纹理线性采样；单测加 4×2→2×1 的平均值断言。
- **IPC 文件交付**：`Notebook：启动本地内核服务` 同时写 `.mynova/notebook/ipc.json`
  （`{"port","token"}`），关闭/退出时删除；MCP `notebook_gui_run_cell` 解析顺序：
  args → 环境变量 → IPC 文件（`MYNOVA_NOTEBOOK_IPC_FILE`，默认 `.mynova/notebook/ipc.json`）。
  单测新增 `notebook_gui_run_cell_reads_ipc_file`（清空 env、只留文件，假 server 断言 token）。
- **bundle 配置**：`integrations/dsh-mynova-mcp/cordis.patch.yml` 给 mcp-client 加
  `env.MYNOVA_NOTEBOOK_IPC_FILE` 指向仓库内 ipc.json，装 bundle 后无需手工 export。
- **CI**：无 remote/gh，仍无法远端首跑。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 54 条
（+opt-in 4 条，共 58 条）。

- **图片布局**：改为面板底部独立一行（水平居中，占内容高度 50%），文本行按剩余高度
  截断，不再挤在文本右侧；`inline_image` 上限提到 **256×128**，纹理采样仍为线性
  （未生成 mipmap）。
- **token 交付**：MCP `notebook_gui_run_cell` 的 `port/token` 改为可选，缺省从
  `MYNOVA_NOTEBOOK_IPC`（`host:port`）和 `MYNOVA_NOTEBOOK_IPC_TOKEN` 读；单测用
  `EnvGuard` 设置环境变量、只传 `index`，假 server 断言 `tok-env`。
- **CI**：无 remote/gh，仍无法远端首跑。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 54 条
（+opt-in 4 条，共 58 条）。
### 3.70 图片 mipmap、E2E 组合键后停顿（2026-12-06）

- **mipmap**：`build_image_mips` 在 CPU 生成 2×2 box-filter 链（RGB→RGBA），纹理
  `mip_level_count` = 链长度，逐 mip 上传；新增 `image_sampler`（mag/min/mipmap 都 Linear），
  图片 bind group 改用它。适用于面板缩小时避免锯齿/摩尔纹。
- **E2E 稳定性**：`send_key_sequence` 在**组合键后额外停 100ms**，给 UI 切面板的时间；
  直接针对“Ctrl+Shift+P 后字母落进正文（标题变 `*`）”的偶发失败。`key_delay` 默认仍 300ms。
- **CI**：无 remote/gh，仍无法远端首跑。

计数：`cargo test --workspace` **259 passed / 22 套件 / 0 warning**；E2E 默认 54 条
（+opt-in 4 条，共 58 条）。
### 3.72 对标 JupyterLab：cell 命令模式操作（2026-12-06）

- **调研**（三案）：JupyterLab 的 command/edit 双模式与 Shift+Enter 运行并前进
  （<https://www.waveshare.com/wiki/01_Introduction_to_JupyterLab_And_Robotics_Basics>）；
  marimo 的响应式 `.py` notebook 与隐藏状态消除（<https://docs.marimo.io/getting_started/key_concepts.md>）；
  Zed 的自动化/headless 测试思路（<https://github.com/liuyanghejerry/zed-arkts/blob/main/docs/AUTOMATION_DESIGN.md>）。
- **选型**：套用 **JupyterLab 的 command-mode cell 操作**（成本低、直接补 notebook UX 缺口）。
- 实现：`Shift+Enter` 运行当前 cell 并前进到下一格；`Alt+↑/↓` 上移/下移 cell 并写回源文件；
  命令面板新增 `Notebook：上移 cell` / `Notebook：下移 cell`；面板提示同步。
- E2E：`notebookadvance`（Shift+Enter 后 `selected=1`、状态“单元 1 执行完成”）。
- 未套用 marimo 的响应式重算与 Zed 的 headless harness（前者是架构级，后者需要 CI/无桌面环境）。
### 3.73 本地全量 E2E 改为显式 -Full（2026-12-06）

- **默认只跑 Fast**：`cases.ps1` 不带参数时自动等价 `-Fast`（10 条），避免日常随手跑全量。
- **全量需 -Full**：本地全量前检查残留 `mynova-app`/`e2e` 进程，发现即退出 2，防止输入串窗；
  全量要求干净桌面、运行期间不操作鼠标键盘。
- **CI 固定 -Full**：`.github/workflows/ci.yml` 的 E2E 命令加 `-Full`；GitHub 的 `CI=true`
  也会绕过默认 Fast。
- **理由**：连续长时间 GUI 测试后桌面输入会丢字符/丢焦点（本轮实测），本地默认全量不可靠；
  全量交给 CI 或专用干净会话。
- Fast 复跑：**10/10 通过**；`-Full -Only startup`：1/1 通过。
### 3.74 CI 首跑助手（2026-12-06）

- 新增 `tools/ci_first_run.ps1`：先跑 `docs_check -SkipTests -FailOnChange` 与 `ci_check`，
  检查 git remote，再按需 `git push` 并 `gh workflow run ci.yml`。
- 退出码：0 就绪/已触发，1 预检失败，2 没有 remote。
- 本机无 remote/gh，实测输出“建仓库 → git remote add → push”的下一步命令，退出 2（符合预期）。
- `ci_check.ps1` 增加对该脚本的 BOM + 解析检查（6 项 PASS）。
### 3.75 GitHub 首次远端运行（2026-12-06）

- 创建并推送仓库 <https://github.com/hhmdir123456789/MyNova>（`937739d`）。
- 结果：`test (ubuntu-latest)` ✅、`test (windows-latest)` ✅；
  `e2e-windows` 的 build + 文档门禁通过，但**全量 E2E 跑 36.7 分钟后被 40 分钟 job timeout 取消**，
  artifact 已上传。hosted runner 明显比本地慢（本地约 12–15 分钟）。
- 修复：`e2e-windows.timeout-minutes` 40 → 90（提交 `6278ff6`）；推送时 GitHub 网络间歇性
  `Connection reset`，正在后台重试推送，推送成功后会自动触发新一轮。
- 顺带发现：push 与 workflow_dispatch 同时触发会被 `concurrency` 取消其一，后续只保留一种触发。
### 3.76 CI E2E 降级为 Fast smoke（2026-12-07）

- 全量在 hosted runner 上约 56 分钟，且 `menu/settings/terminal` 等依赖前台焦点的用例
  反复因 `SetForegroundWindow` 被系统拒绝而失败（0 字节截图、step 1 exit 1）。
- 处理：`ci.yml` 默认 `-Fast`，并通过 `MYNOVA_E2E_SKIP=menu,settings,terminal` 跳过
  焦点敏感用例；全量保留为 workflow_dispatch 的 `full: true`。
- 尝试过的焦点修复：`ShowWindow(SW_RESTORE)` + `MoveWindow`（解决最大化窗口 930×650 问题）、
  `SetWindowPos` 置顶/恢复、`SwitchToThisWindow`；Alt 键点击前台锁反而导致更多失败，已回退。
- 本地：Fast **10/10** 通过；CI 最新 run（47676059391）在本地网络/DNS 故障前未能确认结果。
### 3.77 CI 最终策略：测试阻断、GUI E2E advisory（2026-12-07）

- 远端实测：Windows hosted runner 上前台窗口会被系统/runner 进程抢占，
  `SetForegroundWindow` 失败不是代码能稳定规避的；同一批用例每次 run 随机不同失败
  （startup/find/menu/settings 轮换），本地 10/10 全过。
- 决策：`test` 矩阵（ubuntu/windows）作为阻断门禁；`e2e-windows` 设
  `continue-on-error: true`，仍跑 Fast + 上传 artifact，但失败不阻断 CI。
- 全量 `-Full` 保留 `workflow_dispatch` 的 `full: true`；日常/发布前在干净桌面跑本地全量。
- 这样 CI 绿色代表“构建 + 测试通过”，GUI E2E 信号以 artifact 与本地为准，不假装稳定。
- **首次绿色 run**：<https://github.com/hhmdir123456789/MyNova/actions/runs/47679774760>
  （commit `82f3c56`）：test 矩阵通过，workflow 结论 success；e2e-windows 仍展示失败但被
  `continue-on-error` 放行，artifact 照常上传。
### 3.78 Windows 安装包（2026-12-07）

- `scripts/build_installer.ps1`：release 构建 → 组装 `dist\MyNova-0.6.0\` → 便携 zip →
  调用本机 Inno Setup 6 的 `ISCC.exe` 生成 `dist\MyNova-Setup-0.6.0.exe`。
- `packaging/mynova.iss`：per-user（`PrivilegesRequired=lowest`，装到
  `{localappdata}\Programs\MyNova`）、开始菜单/可选桌面快捷方式、卸载项、启动项；
  `SetupIconFile` 用脚本生成的 `packaging/mynova.ico`（256 PNG-in-ICO）。
- 实测：release `mynova-app.exe` 20.7 MB、`mynova-mcp.exe` 0.7 MB；安装包 **6.99 MB**，
  便携 zip 7.8 MB；`/VERYSILENT /DIR=...` 静默安装 → 文件齐全 → `unins000.exe` 静默卸载后目录清空；
  安装后的 `mynova-app.exe` 启动正常。
- 坑：本机 Inno 6.7.3 不自带 `ChineseSimplified.isl`，安装向导暂用英文（任务描述仍中文）；
  换中文需补该语言文件。
### 3.79 发布/社区/合规补齐（2026-12-07）

针对“发给别人就报毒、没有 Release、协议不清”等发布盲点：

- **未签名说明**：README 顶部加 SmartScreen 警示（更多信息 → 仍要运行 / 自行编译），
  安装包与 Release 说明沿用同一口径；不伪装成已签名。
- **自动化 Release**：`.github/workflows/release.yml`，推送 `v*` tag 时：
  Windows 构建 release + Inno 安装包 + 便携 zip；macOS 构建 zip（`continue-on-error`，暂未验证）。
  资产自动挂到 GitHub Release。
- **许可证**：新增 `LICENSE`（MIT）与 `THIRD_PARTY_NOTICES.md`（winit/wgpu/wasmtime/
  portable-pty/encoding_rs 等）；安装包内也带这两份文件。
- **英文入口**：`README_EN.md`（概览/安装/构建/许可），README 顶部互链。
- **预期管理**：README 明确“原型、非生产 IDE”；新增
  `.github/ISSUE_TEMPLATE/bug_report.md` / `feature_request.md` / `config.yml`，
  bug 必须附日志与系统信息。
- **MCP 上手**：`examples/mcp-config/claude_desktop_config.json` + README 的 Claude Desktop 配置段。
- **已有兜底**：字体候选含 Windows/macOS/Linux 常见路径；LSP 缺失只在状态栏提示、不崩溃；
  自动备份/崩溃恢复已实现（`backup.rs` + 启动恢复模态）。
- 安装包重新打包，含 LICENSE/README_EN/THIRD_PARTY_NOTICES；静默安装 → 卸载复测通过。
  （首次测试 exit 2 是上一轮安装残留/占用，重跑 exit 0，目录与快捷方式均清理。）
- 未做：代码签名证书、真正的多语言 UI、pyright 一键安装按钮；这些需要外部证书/较大改造。
### 3.80 内置字体兜底（2026-12-07）

- 之前“所有候选字体都缺 → 启动失败”；现在 `mynova-gpu` 用 `include_bytes!` 嵌入：
  - `fonts/DMHeiSongPixel-Regular.ttf`（DM HeiSong Pixel，OFL 1.1）作中文兜底；
  - `fonts/DejaVuSansMono.ttf`（DejaVu/Bitstream Vera）作 ASCII/标点兜底。
- 加载顺序不变：`MYNOVA_FONT` → 系统字体（consola/simhei/msyh/…）→ 内置字体；
  三者都没有才会报错。`MYNOVA_FORCE_EMBEDDED_FONT=1` 可强制走内置字体做回归。
- DM 像素字体不含中文标点（，。：；等），`glyph()` 对缺失标点退化为 ASCII 标点，
  避免画方块；Latin 用 DejaVu，不再出现全大写。
- 回归：`MYNOVA_FORCE_EMBEDDED_FONT=1` 跑 `-Only startup` 通过，截图中文/英文/标点可读；
  默认（系统字体）startup 也通过；`cargo test --workspace` 无失败。
- 安装包含 `fonts/OFL.txt`、`NOTICE.md`、`DejaVu-LICENSE.txt`；版本升到 **0.6.1**。
### 3.81 文件树图标 + Ctrl+Shift+L（2026-12-07）

- 文件树：文件按扩展名显示两字符图标（`Py`/`Rs`/`M`/`{}`/`< >`/`T`/`Y`/`JS`/`Tx`/`Im`），
  目录保持 `v`/`>`；颜色沿用 `file_type_color`。ASCII 图标在缺系统字体时也能显示。
- `Ctrl+Shift+L`：有选区时按选区文本，否则取光标所在标识符（`is_alphanumeric`/`_`），
  调用 `Editor::select_all_occurrences`：首个匹配为主选区，其余加额外光标 + 选区；
  输入即同步替换，Esc 清多光标。
- 单测：`select_all_occurrences_adds_cursors_and_selection`（3 处匹配 → 2 个额外光标）；
  全套 **260 passed**；E2E `treeops` 通过（截图可见 `Py`/`Tx` 图标）。
- 审计说明：用户清单里“文件树没有右键菜单”已过时——已有菜单（新建/重命名/删除/刷新）。
### 3.82 标签页右键菜单 + 固定（2026-12-07）

- 标签右键菜单：**关闭其他标签 / 关闭右侧标签 / 固定标签页（或取消固定）/ 关闭**。
- 固定标签：`TabState.pinned`；`close_tab` 拒绝关闭固定标签；关闭其他/右侧时保留固定与**有未保存修改**的标签，
  状态栏提示保留策略，避免静默丢改动。
- 标题栏固定标记用 `[P] `（ASCII，缺系统字体也能显示）；右键菜单复用现有 `context_kind/context_items`。
- E2E 新增 `tabmenu`（Ctrl+N 开第二标签 → 右键 → 截图），结果通过；截图 `docs/e2e/tabmenu.png`。
- 计数：单测 **260**；E2E **60（默认 56 + opt-in 4）**。
### 3.83 B2：标签溢出滚动 + Problems 面板（2026-12-07）

- 标签栏溢出：`tab_scroll` + `tab_capacity()`，滚轮在顶栏滚动标签；`tab_titles()` 只渲染可见窗口，
  点击/右键/拖拽都换算成全局索引；切换标签时自动保证可见。
- Problems 面板：`Ctrl+Shift+M`（或 视图 → 问题）打开底部面板，聚合
  `LspClient::all_diagnostics()`（按文件/行/列排序），标题显示 `问题 (N)`；
  空列表提示“LSP 未启动或没有报错”。当前为只读列表，双击跳转下一步做。
- E2E 新增 `problems`（打开面板 + 断言 `panel.title` 以“问题”开头），通过；
  截图 `docs/e2e/problems.png`。
- 计数：E2E **61（默认 57 + opt-in 4）**。
### 3.84 B2：面包屑（2026-12-07）

- 编辑区顶部新增 **22px 面包屑条**（`EDITOR_TOP = TOP_H + 22`），显示 `文件 > class X > def y`；
  基于 `mynova_core::outline()` 与当前光标行缩进推导嵌套链，Python 文件才显示。
- 点击面包屑的 class/def 段跳到对应行（`breadcrumb_hit` 用 `Renderer::text_width` 算命中）；
  文件段无动作。侧栏/顶栏布局不变，只下移编辑区；`visible_lines`、行号槽、正文、命中测试全部改用 `EDITOR_TOP`。
- E2E 新增 `breadcrumb`（fold.py → 断言 STATE.breadcrumbs 含 `def first`），截图 `docs/e2e/breadcrumb.png`。
- 回归：`startup`、`folding`、`tabmenu`、`problems` 均通过；E2E **62（默认 58 + opt-in 4）**。
- 注意：面包屑条改变了编辑区 y 偏移，后续新增的硬编码点击用例要用 STATE 几何。
### 3.85 B2 收尾：Notebook 折叠 / 状态栏入口 / Problems 点击（2026-12-07）

- Notebook 输出折叠：选中 Notebook 面板时按 `Z` 切换 `notebook_output_collapsed`；
  折叠只显示首行 + `… 已折叠 N 行（按 Z 展开）`，长输出不再刷屏。
- 状态栏点击（底栏任意位置）打开三项菜单：**编码（跳到命令面板 "编码" 过滤）/ 切换 LF/CRLF / 切换主题**；
  `LineEnding` 切换后标记 modified，保存时按新换行写盘。
- Problems 面板点击诊断行：打开对应文件（必要时切标签），把光标移到 `line/col` 并滚动到可见。
- E2E 新增 `notebookfold`（按 Z 后 panel.lines 含“已折叠”）与 `statusmenu`（点状态栏出菜单），均通过；
  E2E **64（默认 60 + opt-in 4）**。B2 六项完成。
### 3.86 B3-1：LSP Hover（2026-12-07）

- `LspClient::hover(path,line,col)`：发 `textDocument/hover`，把 MarkupContent / MarkedString 数组压平成纯文本，
  去掉代码围栏；超时 3s。
- GUI：鼠标在正文停留 500ms 自动请求（`update_hover`，每位置只试一次）；`Ctrl+Shift+H` 立即对光标请求。
- 渲染：新增 `HoverView`（Frame.hover），浮窗最多 12 行、宽 460，显示在鼠标下方/快捷键固定位置。
- E2E：`hover`（Ctrl+F 定位 compute → Ctrl+Shift+H → 断言状态栏“悬停信息”），截图 `docs/e2e/hover.png`。
- E2E **65（默认 61 + opt-in 4）**。下一步 B3-2 Signature Help。
### 3.87 Agent OS 起点：MCP 安全沙箱工具（2026-12-07）

- 新增 MCP 工具 `sandbox_run`：AI/客户端只能提交 WAT 文本，MyNova 在 **Wasmtime + 燃料上限 + 无 WASI**
  的既有沙箱里执行；没有文件/网络/环境变量，只有 `mynova.log`。
- 返回结构化 JSON：`{ok:true,value,logs}` 或 `{ok:false,error}`；死循环/燃料耗尽不 panic，
  以 trap 文本返回给调用方（便于 LLM 读懂并改代码）。
- 每次调用（若带 root）追加 `.mynova/audit.log`；工具数 10→11。
- 测试：`sandbox_run_returns_value_and_logs`、`sandbox_run_traps_dead_loop_as_structured_error`；
  全套 **262 passed**。
- 边界：这是“AI 提权”的安全底座，不是完整 Agent OS；虚拟 FS/审批 Diff/Ghost Text/TTD/多智能体
  仍按后续批次实现，未做之前不放宽任何 shell/文件权限。
### 3.88 B3-2：LSP Signature Help（2026-12-07）

- `LspClient::signature_help()`：`textDocument/signatureHelp`，解析 activeSignature/activeParameter，
  参数 label 支持字符串与 UTF-16 range（`slice_utf16`），当前参数用 `[...]` 标出。
- GUI：`Ctrl+Shift+I` 触发（`Ctrl+Shift+Space` 在 E2E token 里被当成普通空格，故保留但以 I 为主）；
  复用 HoverView 浮窗，状态栏提示“签名帮助”。
- E2E：`signature`（跳到第 6 行 10 列 → Ctrl+Shift+I → 断言状态栏“签名”）通过；
  截图 `docs/e2e/signature.png`（显示 print 的签名与 1/5 参数）。
- E2E **66（默认 62 + opt-in 4）**。
### 3.89 B3-3：Quick Fix 框架（2026-12-07）

- `LspClient::code_actions()`：`textDocument/codeAction`，客户端 capability 增加
  `codeActionLiteralSupport`；上下文带上当前文件诊断（含 range/code）。
- GUI：`Ctrl+.` / `Ctrl+Shift+K` 打开浮窗动作列表（↑/↓ 选择、Enter 应用、Esc 关闭）。
- 应用策略（安全）：只允许编辑**当前缓冲区**；WorkspaceEdit 涉及其他文件时拒绝并提示
  “需要审批流程”；无 edit 的 command 动作提示不可应用。`set_text` 应用后标记 modified。
- E2E：`quickfix` 打开动作列表并断言状态栏，通过；截图 `docs/e2e/quickfix.png`。
- 已知限制：pyright 在本地 fixture（未使用 import / json auto-import）返回 0 个 code action，
  因此“实际应用动作”暂未有 E2E 证据；框架/审批边界已就位，标为**部分完成**。
- E2E **67（默认 63 + opt-in 4）**。
### 3.90 B3-4：多终端实例（标签切换，**未做分屏**）（2026-12-07）

- `GuiApp.terminal_sessions: Vec<TerminalState>` + `terminal_active`；
  当前终端仍在 `self.terminal`，切换时与 sessions 槽位交换，所有既有绘制/输入代码零改动。
- 快捷键（在 PTY 输入前全局处理，终端聚焦也有效）：
  - `Ctrl+Shift+T` 新建终端（保留旧 PTY 输出）
  - `Ctrl+Shift+1..9` 切换（兼容 Shift+数字产生的 `! @ # …`）
- 标题显示 `终端 [i/N]`，状态栏同步；STATE 增加 `terminal {active,total,rows}` 供 E2E。
- E2E `terminaltabs`：终端 1 跑 `echo t1` → 新建终端 2 跑 `echo t2` → 切回 1，
  断言 total=2 且 rows 含 t1，通过；截图 `docs/e2e/terminaltabs.png`。
- **明确未做**：左右/上下分屏（renderer 单 TerminalView）；当前是“多实例 + 标签切换”。
- E2E **68（默认 64 + opt-in 4）**。
### 3.91 B4-1：Tree-sitter 语义高亮（Python + JSON）（2026-12-07）

- 新增 `treesitter_hl`：`tree-sitter 0.27` + `tree-sitter-python 0.25` + `tree-sitter-json 0.24`，
  按语法树叶子分类 comment/string/number/keyword/decorator/function-name（def/class 的 name 字段）。
- GUI 每帧 `update_ts_spans()`：按文件语言（Python / .json）解析全文并缓存（文本不变直接复用）；
  `highlight_line(index,text)` 用行级 span 切分，缺口补 Plain；语法树不可用/无语言时回退原 `syntax.rs` 行级词法。
- Python 跨行字符串/注释、JSON key/value/boolean 都进入语义着色；TOML/Markdown 暂未接 grammar（会回退）。
- E2E：`tshighlight`（debug_demo.py）、`jsonsyntax`（syntax.json）通过，截图
  `docs/e2e/tshighlight.png` / `docs/e2e/jsonsyntax.png`；单测 `python_marks_def_name_and_number`、
  `json_marks_string_number_and_bool`；测试 **264 passed**，E2E **70（默认 66 + opt-in 4）**。
### 3.92 B4-2：Minimap（2026-12-07）

- `MinimapView { colors, total, view_start, view_end }`：每行取该行首个 Tree-sitter token 的颜色
  （没有语法树时退化为前景色），最多绘制全部行。
- Renderer：在编辑区右侧绘制 60px 缩略条（`clip_right` 左移 64px，正文先被 scissor 裁掉，
  不再被 minimap 覆盖），半透明视口矩形。
- 点击 minimap：y → 行号，设置 `scroll_offset` 并把光标移到该行（`Minimap 跳到第 N 行`）。
- E2E `minimap`：打开 README（412 行），点 1570,600，断言光标行 > 50，通过；
  截图 `docs/e2e/minimap.png`（右侧缩略条 + 视口）。
- 限制：缩略条按“行首 token 色”单色绘制，不是逐字重建；Markdown 无 grammar 时全是前景色。
- E2E **71（默认 67 + opt-in 4）**，单测 **264**。
### 3.93 B4-3：主题 JSON（2026-12-07）

- 启动首帧 `load_theme_json()`：优先 `MYNOVA_THEME` 环境变量，否则 `<cwd>/.mynova/theme.json`；
  `#RRGGBB` 解析；缺字段回退当前 dark/light。
- 可覆盖：`bg/fg/cursor/selection/line_highlight/gutter_bg/status_bg/status_fg` 与
  `builtin/keyword/string/comment/number/function/decorator`；`syntax_color` 优先用自定义色。
- 状态栏显示 `已加载主题：<路径>`；STATE 增加 `custom_theme`、`theme_bg` 供 E2E。
- E2E `themejson`：fixture theme.json（bg #101418 / 红关键字 / 绿注释 / 黄函数），
  断言 custom_theme=true 且 theme_bg=16,20,24，通过；截图 `docs/e2e/themejson.png`。
- 限制：只从 cwd 或 env 加载；没有 UI 主题选择器/热重载；切换内置主题不会清除自定义色。
- E2E **72（默认 68 + opt-in 4）**。
### 3.94 B4-4：Inlay Hints（字面量类型）（2026-12-07）

- `LineItem.hint` + renderer 在行末绘制淡色提示（`fit_text` 160px，不进入 buffer）。
- `inlay_hint()`：Python 且 `name = literal` 时推断 `str/bool/None/int/float/list/dict/tuple`；
  跳过 `def/class/#`、`==`、非标识符赋值。
- E2E `inlay`：fixture `inlay.py`（42/"nova"/[1,2]/True/3.14），断言 STATE.inlay_hints>=4，
  截图 `docs/e2e/inlay.png`（`: int/: str/: list/: bool/: float`）。
- 限制：**不是 LSP `textDocument/inlayHint`**，只做字面量推断；函数返回类型/参数名提示未做；
  没有开关命令（默认开）。
- E2E **73（默认 69 + opt-in 4）**，单测 264。
### 3.95 B4 收口：TOML + Markdown 语法树（2026-12-07）

- 增加 `tree-sitter-toml-ng`、`tree-sitter-md`；`treesitter_hl` 支持 python/json/toml/markdown。
- 非叶子 token：whole-node 处理 `string/basic_string/literal_string`、Markdown
  `atx_heading/setext_heading`、`fenced_code_block/indented_code_block/code_span`、`block_quote`；
  TOML `bare_key/quoted_key/dotted_key` 着色为 Function，`boolean` 为 Keyword。
- 修复：之前只处理叶子，TOML `string` 节点有子节点导致字符串不着色；改为整节点 push。
- E2E：`tomlsyntax`、`mdsyntax` 通过，截图 `docs/e2e/tomlsyntax.png`、`docs/e2e/mdsyntax.png`；
  单测新增 `toml_marks_key_string_and_bool`、`markdown_marks_heading_and_code_block`；
  测试 **266 passed**，E2E **75（默认 71 + opt-in 4）**。
- 限制：Markdown 多行 fenced code 只着色首行（push_range 按起始行）；粗体/斜体未单独着色。
### 3.96 B3-3 收口：Quick Fix 真正应用（mock LSP）（2026-12-07）

- `tools/mock_lsp.py` 增加 `codeActionProvider` 与 `textDocument/codeAction`：
  返回一个 quickfix WorkspaceEdit（第 3 行 0..4 替换为 `GOOD`），用于验证 apply 链路。
- E2E `quickfixapply`：`MYNOVA_LSP="python tools/mock_lsp.py"` → Ctrl+Shift+K → Enter；
  断言状态栏“已应用”且缓冲区出现 `GOOD`；`AllowModified=true`（标题 `*` 是预期）。
- 截图 `docs/e2e/quickfixapply.png`（第 3 行显示 `GOODreturn value`，按 mock 的 range 替换）。
- 这补上了之前“pyright 返回 0 个 action”的空白：**apply 链路已验证**；真实 pyright 场景仍取决于服务端是否返回 action。
- E2E **76（默认 72 + opt-in 4）**，测试 266。
### 3.97 B3-4 收口：终端左右分屏（2026-12-07）

- `terminal_secondary: Option<TerminalState>` + `terminal_secondary_view()`：
  临时 swap 主/副状态复用 `terminal_view()`，Frame 增加 `terminal_secondary`。
- Renderer：右半屏不透明覆盖 + 分隔线 + 独立标题/行文本（主窗仍按全宽绘制，被右窗遮住）。
- 快捷键：`Ctrl+Shift+D` 开关分屏，`Ctrl+Shift+J` 交换焦点（self.terminal 始终是焦点窗）；
  PTY 分屏时列数减半（resize_terminal）。
- E2E `terminalsplit`：左窗 left1/left2，切焦点后右窗 right1；断言 focused/secondary rows，通过；
  截图 `docs/e2e/terminalsplit.png`。
- 限制：固定 50/50，不能拖动分隔线；副窗输入通过交换焦点实现；标题都显示 `[1/1]`。
- E2E **77（默认 73 + opt-in 4）**。
### 3.98 0.6.2 发布（2026-12-07）

- 版本 0.6.2：汇总 B2/B3/B4 全部本地改动（标签溢出/面包屑/Problems/Notebook 折叠/状态栏菜单、
  LSP Hover/Signature/QuickFix（mock 验证 apply）/多终端标签/左右分屏、
  Tree-sitter Python+JSON+TOML+Markdown、Minimap、主题 JSON、Inlay Hints）。
- release 构建 + Inno 安装包重新生成：`MyNova-Setup-0.6.2.exe` 9.6 MB、便携 zip 12.1 MB；
  静默安装通过（首次 exit 2 为瞬时占用，重跑 exit 0）；卸载在非提权 shell 下等待 UAC，未完成自动化复测。
- 全量 E2E **73/73**（默认用例；opt-in 4 条另计），单测 **266 passed**。
### 3.99 Agent OS A0：AI 提案/审批链（2026-12-07）

- MCP 新增工具（工具数 15）：`agent_propose_patch`（只写 staging，不碰项目文件）/
  `agent_list_patches` / `agent_apply_patch`（需 `authorized=true`，readonly 拒绝）/
  `agent_reject_patch`。
- 路径 jail：拒绝绝对路径、`..`、盘符；已存在目标与祖先 canonicalize 后必须仍在项目根内；
  content <= 1 MiB；每次 propose/apply/reject 写 `.mynova/audit.log`。
- 落盘用临时文件 + rename；提案存 `.mynova/agent/proposals/<id>.json`。
- GUI：命令面板 `AI 提案`（别名 `agent proposals`）打开底部面板，↑/↓ 选择、Enter 批准落盘、
  `R` 刷新、Esc 关闭；批准后再校验路径并原子写入。
- 测试：MCP `agent_*` 3 个（防穿越/未授权拒绝/readonly/apply 写入与列表清空）；
  E2E `agentpanel`（Prepare 造提案 → 面板 → Enter → 断言文件内容 AGENT OK）通过。
- 测试 **269 passed**，E2E **78（默认 74 + opt-in 4）**。
- 未做：WASM 虚拟 FS host function、幽灵文本（Ghost Text）与 Diff 弹窗、沙箱透视面板。
### 3.100 Agent OS B1：TTD 快照时间轴（2026-12-07）

- `DebugUi.snapshots: Vec<DebugSnapshot>`（seq/line/file/variables/exception/status），
  渲染时 `maybe_record_debug_snapshot()`：暂停/单步后变量或状态变化即记录，**环形上限 50**。
- 每次记录写 `.mynova/debug/timeline.json`（AI 可读的崩溃前变量轨迹）。
- 命令面板 `调试：时间轴`（别名 `debug timeline`）打开底部面板：`#seq file:line 变量...`，
  异常快照红色；↑/↓ 选择，Esc 关闭。
- E2E `debugtimeline`（mock DAP：断点 → start → step → timeline）断言快照数≥2、面板打开，通过；
  截图 `docs/e2e/debugtimeline.png`。
- 未做：时间轴滑条、AI 根因卡片、变量 diff 高亮；当前是“快照列表 + JSON 导出”。

### 3.101 Agent OS C1：多 Agent 文件锁（2026-12-07）

- MCP 工具（15 → 18）：`agent_lock_file` / `agent_unlock_file` / `agent_list_locks`；
  锁存 `.mynova/agent/locks.json`（path/owner/expires_at，TTL 默认 60s，过期自动清理）。
- `agent_apply_patch` 对仍被锁定的路径直接拒绝；lock/unlock 写审计。
- 测试：`agent_locks_prevent_other_owners_and_apply`（A 锁 → B 拒绝 → apply 拒绝 → unlock → apply 成功）；
  MCP 测试 **19 passed**，全套 **270 passed**；E2E **79（默认 75 + opt-in 4）**。
- 未做：MCP 并发路由/tokio、看板侧栏、三方合并中心；当前是 advisory 锁 + 提案审批。
### 3.102 Agent OS A0-3：只读虚拟 FS + staging 写入（2026-12-07）

- MCP 新工具 `agent_read_file`（工具数 18 → **19**）：相对路径、路径 jail、≤64 KiB、只读；
  所有写入仍然只能走 `agent_propose_patch` → `agent_apply_patch`（审批）。
- 因此当前“虚拟文件系统”边界是：**读走 jail；写走 staging + 人类批准**，没有给 Agent 直接写盘能力。
- 测试：`agent_read_file_jails_paths`（读正常文件 + 拒绝 `../`）；MCP **20 passed**，全套 **271 passed**。
- **未做**：WASM 内部的 `mynova.read_file/stage_write` host function、燃料/内存透视面板；
  尝试过 host 侧实现，但 ABI 改造风险大，本轮回退，保持“沙箱只跑纯计算”的安全边界。
### 3.103 Agent OS C1：MCP 并发 + Agent 看板（2026-12-07）

- MCP stdio 主循环改为**每请求一个线程**，响应用 stdout mutex 串行化；长任务（task_run/sandbox_run）
  不再阻塞其它 JSON-RPC 请求（响应按 id 关联，允许乱序）。
- 新增工具（19 → **22**）：`agent_register` / `agent_update` / `agent_board`；
  注册表 `.mynova/agent/agents.json`，看板聚合 agents + proposals + locks。
- GUI：`Agent 看板`（别名 `agent board`）复用 AI 面板，显示 `● name [role] status task` 与待批准提案；
  提案仍 Enter 批准落盘。
- 测试：`agent_board_lists_agents_proposals_and_locks`（2 agents / 1 proposal / 1 lock）；
  MCP **21 passed**，全套 **272 passed**；E2E 79，`agentpanel` 截图已含看板。
- 未做：三方合并中心、左侧 Kanban 页签、跨进程 agent 心跳超时回收；看板是底部面板而非侧栏。
### 3.104 Agent OS A0-3 收口：WASM 内存上限 + 燃料/内存指标（2026-12-07）

- `SandboxState` 加 `StoreLimits`（`StoreLimitsBuilder::memory_size(64 MiB)`），
  `store.limiter(...)` 生效；`memory.grow` 超限返回 -1 而不是无界增长。
- `RunOutcome` 新增 `fuel_used / fuel_limit / memory_bytes`；MCP `sandbox_run` 结果一并返回。
- 测试新增：`reports_fuel_and_memory_usage`（fuel_used>0、memory_bytes≥64KiB）、
  `memory_growth_is_limited`（grow 4096 → -1）；wasm 9 passed，全套 **274 passed**。
- 仍未做：WASM 内部文件 host function（读写仍走 MCP jail/staging）、独立沙箱透视面板；
  当前指标通过 `sandbox_run` JSON 返回，GUI 的 WASM 面板只显示值/日志。
### 3.105 0.6.3 发布：Agent OS 三块闭环（2026-12-07）

- 0.6.3 汇总：MCP 提案/审批链、路径 jail、审计；只读虚拟 FS；文件锁；每请求线程并发；
  Agent 注册/看板；TTD 快照环 + timeline.json + 面板；WASM 64MiB 内存上限 + fuel/memory 指标。
- 版本 0.6.3，release 构建 + Inno 安装包（9.6 MB）/便携 zip（12.2 MB）；静默安装 exit 0，
  卸载未做自动化（UAC 限制）。
- 测试 **274 passed**，E2E **79（默认 75 + opt-in 4）**，Fast **27/27**；全量 E2E 之前 73/73（旧用例集），
  本轮新增用例均已单独通过。
### 3.106 Agent OS A0-3 补齐：WASM 虚拟 FS + 真实 MCP stdio（2026-12-07）

- Wasmtime host 新增（仅 `run_wat_in_root` 注入项目根时开放）：
  - `mynova.read_file(path_ptr,path_len,buf_ptr,cap)->i32`：相对路径/无 `..`、canonicalize 后必须在根内、≤64 KiB；
  - `mynova.stage_write(path_ptr,path_len,data_ptr,data_len)->i32`：只写
    `<root>/.mynova/agent/staging/<sanitized>`，不碰项目文件，≤256 KiB；
  - 无根调用仍拒绝这两个 import，保持“沙箱只跑纯计算”的默认边界。
- `RunOutcome.staged` 返回 staged 文件列表；MCP `sandbox_run` 支持 `root` 字段并回传 `staged`。
- 并发/审计修复：MCP 增加 `AGENT_STATE_LOCK`（agents/locks 读改写）与 `AUDIT_LOCK`
  （audit.log 单行写入），避免多请求线程把 JSON 写花。
- 测试：wasm `stage_write_only_touches_staging`（项目无 out.txt、staging 有 hello）、
  `read_file_is_jailed_to_root`（读 5 字节 + `../` 返回 -1）；MCP `sandbox_run_with_root_stages...`；
  wasm 11、MCP 22，全套 **277 passed**。
- 真实 stdio 验证：`tools/mcp_agent_e2e.ps1` 启动 `target/release/mynova-mcp.exe`，走
  initialize → register → propose → lock → apply（被拒绝）→ unlock → apply → board，输出
  `PASS real-mcp stdio...`。
### 3.107 0.6.4 发布（2026-12-07）

- 0.6.4：WASM 虚拟 FS（jailed read_file + staging stage_write，仅注入根时开放）、
  MCP 并发状态/审计锁、真实 stdio 回归脚本 `tools/mcp_agent_e2e.ps1`。
- release 构建 + Inno 安装包（9.7 MB）；静默安装 exit 0，卸载仍受 UAC 限制未自动化。
- 测试 **277 passed**，E2E 79；Fast 27/27 本轮未变。
### 3.108 0.6.5：CI 跨平台路径修复（2026-12-07）

- CI Ubuntu 失败原因：测试用 `C:\evil.txt` 在 Unix 上不是绝对路径，被当成项目内文件名。
- `jailed_path` / `safe_relative` 现在无条件拒绝含 `:` 的路径（Windows 盘符/ADS），
  Unix 上也能挡住 `C:\...`；Windows 行为不变。
- 0.6.5 release 构建 + 安装包（9.7 MB）重新生成；静默安装 exit 0。
- 单测仍 **277 passed**；E2E 79。
### 3.109 CI：LSP 用例改用 mock，去掉 pyright 依赖（2026-12-07）

- CI 全量 E2E 失败原因：hosted runner 没装 pyright，`hover/signature/quickfix` 状态为
  “LSP 不可用”，三条断言失败。
- `tools/mock_lsp.py` 增加 `hoverProvider` / `signatureHelpProvider` 与
  `textDocument/hover`、`textDocument/signatureHelp` 固定响应；
- `hover/signature/quickfix` 三个 E2E 用例统一 `MYNOVA_LSP="python tools/mock_lsp.py"`，
  不再依赖本机 pyright；本地 `-Only hover,signature,quickfix` 3/3，Fast **27/27**。
- 真实 pyright 仍由 `quickfixapply` 之外的本地手工/`-Full` 场景覆盖；CI 关注协议链路。
### 3.110 CI E2E 收尾：mock 绝对路径 + hosted runner 跳过 minimap（2026-12-07）

- 3.109 只改了 mock 响应，但三个用例的 `MYNOVA_LSP` 仍用相对路径且未真正写入 Env；
  CI 上 cwd 不是仓库根，mock 起不来，状态停在“LSP 启动中”。
- 现在 `hover/signature/quickfix` 统一：
  `MYNOVA_LSP = "python " + (Join-Path $Root 'tools/mock_lsp.py')`。
- hosted runner 的 DPI/窗口缩放导致 `minimap` 点击坐标失配（光标仍第 19 行），
  CI 的 `MYNOVA_E2E_SKIP` 增加 `minimap`；本地 `-Fast` 仍覆盖。
- 本地 `-Fast` **27/27**；cases.ps1 保持 UTF-8 BOM，避免 Windows PowerShell 5.1 解析中文乱码。
### 3.111 AI Diff 审阅：逐 hunk 接受/拒绝（2026-12-07）

- 新增 `crates/mynova-app/src/agent_diff.rs`：行级 LCS（>4M 行对退化为前后缀单块），
  连续变更行归为一个 hunk；`apply()` 按每个 hunk 的 accepted 重建内容。
- GUI：Agent 看板选中提案按 `D` 进入 Diff 面板（底部统一视图）：
  - 红 `-` 删除行、绿 `+` 新增行，`── hunk N [接受]/[拒绝]` 标记；
  - `↑/↓` 选 hunk，`A` 切换接受/拒绝，`Enter` 只把接受的块写盘，`Esc` 取消；
  - 写盘用临时文件 + rename；若当前标签是目标文件则重新从磁盘加载。
- 单测：`change_is_one_hunk_and_applies`、`rejecting_one_hunk_keeps_old_lines`、`identical_is_empty`。
- E2E `agentdiff`：两 hunk 提案 → D → A 拒绝 hunk1 → Enter；断言磁盘只应用 hunk2；
  截图 `docs/e2e/agentdiff.png`。
- 测试 **280 passed**，E2E **80（默认 76 + opt-in 4）**。
- 未做：左右分屏 wgpu 视图、词级高亮、逐行（而非逐块）选择；当前是底部统一 diff。
### 3.112 环境探测：项目 venv / conda / 系统（2026-12-07）

- 新增 `envdetect.rs`：探测顺序 `MYNOVA_PYTHON` → 激活的 `VIRTUAL_ENV` → 项目
  `.venv/venv/env` → `CONDA_PREFIX` → PATH 上的 python；返回标签 + canonical 解释器。
- GUI：启动时探测；状态栏菜单新增 `Python：<label>（切换）`，重复点击轮换；
  运行（F5）与 LSP 启动/重启都使用当前选中解释器（LSP 依次尝试 `<python> -m pyright`、
  `<python> -m pylsp`，再回退全局 pyright/pylsp）。
- 状态栏文本显示环境标签；STATE 增加 `python_envs` / `python_env`。
- 测试：`detects_project_venv`、`missing_venv_is_not_reported`；E2E `pythonenv` 断言
  `MYNOVA_PYTHON` 出现在候选且状态栏含 Python，通过；截图 `docs/e2e/pythonenv.png`。
- 限制：Conda 只探测 `CONDA_PREFIX`；Poetry 通过 `.venv` 间接支持；未运行解释器做版本号展示。

### 3.113 本地代码索引（轻量符号 RAG）（2026-12-07）

- MCP 新工具（22 → **24**）：`code_index_build` 扫描项目 Python/Rust 的
  `def/class/fn/struct/enum/trait`，写 `.mynova/index/symbols.json`；
  `code_index_search` 按符号/路径子串检索，前缀命中优先，limit 1..50。
- 跳过 `.git/target/.mynova/node_modules/.venv/venv/dist`；单文件 ≤2 MiB；不是完整 AST。
- 测试 `code_index_builds_and_searches_symbols`（4 符号；alpha/gamma 命中）。
- 限制：无引用关系/调用图、无向量检索、无增量更新；需显式 build。

### 3.114 #7 自动保存/恢复：已有实现，补记录（2026-12-07）

- `poll_backup()` 每 2 秒在 `is_modified` 时写备份（临时文件 + rename）；
  `prompt_restore()` 启动时列出备份，Enter 恢复为标签、Esc 忽略；干净退出会清空备份。
- 模块测试：`backup_write_and_list`、`clear_all_removes_backup_files`。
- 本轮未新增实现；**没有新增“异常退出判定”逻辑**，靠“备份存在 + 干净退出清理”推断。
### 3.115 反馈打包：诊断 ZIP + Issues 入口（2026-12-07）

- 新增 `feedback.rs`：手写 stored ZIP（无压缩，CRC32），打包
  `.mynova/audit.log`、`.debug/timeline.json`、`.agent/agents.json`、`.agent/locks.json`、
  `environment.txt`、`README.txt` 到 `.mynova/feedback/feedback-<secs>.zip`。
- 命令面板 `反馈 Bug`（别名 `feedback`）：生成后打开 GitHub Issues 新建页，用户自己上传 zip。
- 测试：`bundle_writes_zip_with_environment`、`empty_project_still_gets_readme`。
- 限制：不自动上传、不附带截图/最近日志；ZIP 未压缩。

### 3.116 更新检查：GitHub Release 静默提示（2026-12-07）

- 新增 `update.rs`：启动后台线程用系统 `curl` 请求 releases/latest，比较版本；
  发现新版本时状态栏提示；命令面板 `检查更新` / `打开下载页`。
- `is_newer` 支持 `v` 前缀与 `-pre` 后缀；无 curl/无网络静默失败。
- 测试 `compares_versions`；不做自动替换 exe（self_update 未引入）。

### 3.117 MCP over HTTP/SSE（最小 HTTP）（2026-12-07）

- `mynova-mcp` 新增 HTTP 模式：设置 `MYNOVA_MCP_HTTP=127.0.0.1:PORT` 启动，
  必须设置 `MYNOVA_MCP_TOKEN`；只允许 loopback，`Authorization: Bearer <token>`。
- 路由：`GET /health`（无认证）、`POST /mcp`（JSON-RPC，body ≤1 MiB，header ≤128 KiB）。
- 每连接一线程；token 比较为等长 XOR；无认证返回 401。
- 验证脚本 `tools/mcp_http_e2e.ps1`：health + 无 token 401 + Bearer initialize 成功，
  输出 `PASS HTTP MCP...`。
- 限制：未实现 SSE/流式；TLS/公网由 Tailscale/Cloudflare Tunnel 负责；不是 MCP 官方 HTTP transport 全实现。

### 3.118 #5 三向合并：已有实现，E2E 复核（2026-12-07）

- 已有 `three_way_merge()`（palette `merge`）+ `open_conflicts()`（`冲突块`，o/t/b 选择）；
- E2E `merge` 本轮复跑通过（结果含 theirs 的 `value = 99`）；截图 `docs/e2e/merge.png`。
- 未做：三栏并排 wgpu 视图、逐块差异高亮；当前是冲突块面板 + 新标签结果。
### 3.119 0.6.6 发布（2026-12-07）

- 0.6.6 汇总：AI Diff 逐 hunk、Python 环境探测（venv/conda + LSP/Run 复用）、
  轻量代码索引、反馈 ZIP、启动更新检查、Bearer HTTP MCP。
- release 构建 + Inno 安装包（9.7 MB）；静默安装 exit 0，卸载仍受 UAC 限制。
- 测试 **286 passed**，E2E **81**；Fast 27/27（manifest 未变）。
### 3.120 WASM 插件加载（最小版，2026-12-07）

- 新增 `plugins.rs`：扫描 `.mynova/plugins/*.wasm`；逐个用 `Sandbox::run_wasm` 尝试
  `on_load` → `run`（仍是 100 万燃料 / 64 MiB / 只允许 `mynova.log`）。
- GUI：命令面板 `插件：运行`（文件选择）、`插件：扫描`（列出插件）；
  拖入 `.wasm` 直接运行（`WindowEvent::DroppedFile`），其它文件按普通文件打开。
- 插件大小上限 8 MiB；没有 manifest/ABI 版本/权限声明；没有热重载。
- 测试：`scans_wasm_files_only`、`runs_on_load_export`（wat 编译的 42 + log）、
  `invalid_wasm_is_rejected`；新增 dev-dependency `wat`。
- 测试总数 **289 passed**。
### 3.121 离屏快照：headless Renderer + PNG 对比（2026-12-07）

- Renderer 重构：`surface: Option<Surface>`；构造拆成 `assemble(device,queue,config,surface,...)`，
  `Renderer::new(window)` 走原路径，新增 `Renderer::new_headless(w,h)`（无 surface/无 winit）。
- `render_offscreen(frame,w,h)`：渲染到 `Rgba8UnormSrgb` 纹理，256B 行对齐 readback，返回 RGBA；
  `save_png()` 用 png crate 落盘。draw pass 复用同一套 pipeline/atlas。
- CLI：`mynova-app --snapshot out.png` 生成 1200×800 的无窗口快照（无焦点、无桌面输入）；
  基线 `docs/e2e/headless-snapshot.png`。
- 工具：`tools/snapshot_compare.ps1`（逐像素容差比较）、
  `tools/snapshot_check.ps1`（重新离屏渲染 + 对比基线）。实测 **pixels=960000 diff=0 PASS**。
- 单测 `headless_offscreen_renders_and_writes_png`（无 GPU 环境自动跳过）；gpu 5 passed。
- 限制：离屏 draw 暂不绘制 panel_image；快照 Frame 目前是简化 frame（无正文行）；
  固定 1200×800；依赖本机 wgpu adapter，CI 未接入。
### 3.122 0.6.7 发布（2026-12-07）

- 0.6.7：WASM 插件加载（扫描/运行/拖入）+ Renderer headless 离屏快照
  （`--snapshot`、PNG 基线比较、单测）。
- release 构建 + Inno 安装包（9.7 MB）；静默安装 exit 0。
- 测试 **290 passed**；E2E 81；snapshot_check 实测 diff=0。
### 3.123 离屏快照：真实编辑器 Frame + CJK 首帧（2026-12-07）

- `--snapshot` 不再用空 Frame，改为 `snapshot_frame()`：标签、面包屑、侧栏、5 行 Python
  （语法色）、底部“输出”面板、状态栏，都是真实 Frame 结构。
- 新增 `Renderer::wait_for_cjk(2s)`：离屏首帧等待后台中文字体加载，避免 tofu；加载后清 glyph cache。
- 基线 `docs/e2e/headless-snapshot.png` 更新；`snapshot_check` 实测 **960000 像素 diff=0**。
- 限制：Frame 仍是手写 demo 状态，不是 GuiApp 实时状态；离屏仍不绘制 panel_image；
  1200×800 固定。
### 3.124 真实 UI 快照 + 离屏图片 + CI 对比（2026-12-07）

- `--snapshot-ui out.png`：隐藏 winit 窗口 + `Renderer::new_headless`，打开
  `tools/e2e/fixtures/debug_demo.py`，调用 `GuiApp::build_frame()` 后 `render_offscreen`，
  结果就是真实编辑器 UI（非 demo Frame）；基线 `docs/e2e/headless-ui.png`。
- `render` 拆成 `build_frame()` + `render()`；`snapshot_to()` 等 CJK 字体、构建真实 frame。
- 离屏 pass 补 `panel_image`：同一套 mip/纹理/bind group，单测
  `offscreen_draws_panel_image`（红色图片可见）。
- `tools/snapshot_check.ps1` 优先 `--snapshot-ui`，失败回退 `--snapshot` demo；
  实测 `pixels=960000 diff=68 ratio=0.007% PASS`（LSP 状态文字带来的少量差异）。
- CI 增加“无头快照对比（无 GPU 自动跳过）”步骤。
- gpu 6 passed，全套 **291 passed**。
- 限制：隐藏窗口仍需桌面/事件循环；CI 无 GPU 会 skip；快照含少量 LSP 启动状态差异。
### 3.125 0.6.8 发布（2026-12-07）

- 0.6.8：真实 GuiApp `build_frame` 离屏快照（`--snapshot-ui`）、离屏 `panel_image`、
  CI 无头快照对比（无 GPU skip）。
- release 构建 + Inno 安装包（9.7 MB）；静默安装 exit 0。
- 测试 **291 passed**；E2E 81；snapshot_check 真实 UI 模式 diff=68/960000（0.007%）。
### 3.126 LSP WorkspaceEdit：跨文件重命名 E2E（2026-12-07）

- 已有 `LspClient::rename` + `apply_symbol_rename`：按 URI 分组写回多个文件，
  当前文件改内存（需 Ctrl+S），其它文件直接落盘。
- mock LSP 增加 `textDocument/rename`，同时返回 `debug_demo.py` 与 `rename_second.py` 两处编辑。
- E2E `workspaceedit`：光标定位 compute → 命令面板 `重命名符号` → 输入 calc；
  断言当前 buffer 变成 `def calc()`，第二文件变成 `calc()`，通过；截图 `docs/e2e/workspaceedit.png`。
- 限制：**提取函数/自动导入未实现**；自动导入依赖 LSP codeAction 返回带 edit 的 quickfix，
  当前 Quick Fix 链路可直接应用，但没有独立“自动导入”命令。
- E2E 总数 **82（默认 78 + opt-in 4）**。
### 3.127 #4 收尾：跨文件重命名 + 最小提取函数（2026-12-07）

- 跨文件重命名：`workspaceedit` E2E 已验证（当前 buffer + 第二文件），见 3.126。
- 新增 `refactor.rs::extract_function`：把选中行（或无选区时的当前行）搬进
  `def name():`，原地替换为 `name()`；按最小缩进对齐，不做参数/返回值推断。
- GUI：命令面板 `提取函数`（别名 `extract function`）、快捷键 `F12`/`Ctrl+Shift+U`；
  输入函数名 Enter 应用（未保存）。
- 单测：`extracts_top_level_lines`、`rejects_invalid_name_and_empty_selection`；
  全套 **293 passed**。
- **未完成/未验证**：自动导入仍没有独立命令（Quick Fix 可应用 LSP codeAction）；
  提取函数的 E2E 因按键注入/选区问题未落地，只做了单测；F12/命令面板未做截图。
- E2E 总数 **82（默认 78 + opt-in 4）**。
### 3.128 自动导入：codeAction only 过滤（2026-12-07）

- `LspClient::code_actions_with_only(path,line,col,only)`：请求 context.only；
  `code_actions` 保留原行为（空 only）。
- GUI 命令 `自动导入`（别名 `auto import`）：以
  `["source.organizeImports","quickfix"]` 请求动作，结果复用 Quick Fix 列表
  （↑/↓ 选择，Enter 应用）；没有动作时状态栏提示。
- 未新增单测/E2E；依赖真实 LSP 返回 organizeImports/auto-import codeAction。
### 3.129 0.6.9 发布：重跑 macOS 资产（2026-12-07）

- 0.6.8 的 macOS job 因 **hosted runner 容量**被取消，不是代码失败；
  0.6.9 重新构建并再触发 macOS 任务。
- 0.6.9 包含：跨文件重命名 E2E、自动导入命令、最小提取函数、真实 UI 快照等。
- 本地安装包 `MyNova-Setup-0.6.9.exe` 9.7 MB，静默安装 exit 0。
- 测试 **293 passed**；E2E 82。
### 3.130 提取函数：自由变量/return 推断 + headless 文件测试（2026-12-08）

- `extract_function` 现在做启发式分析：
  - 识别赋值/import/for/with 绑定，剔除关键字/内建名，剩余标识符作为参数；
  - 选中块最后一行 `return expr` 搬进新函数作为返回值；
  - 调用处生成 `name(params)`；
- 单测新增：`infers_free_variables_and_return`（`def add_one(a)`）、
  `writes_extracted_file_headlessly`（临时文件写入/读回）；refactor 4 passed。
- 限制：不是完整作用域分析，属性/闭包/多返回/async 未处理；提取后不会自动替换调用方之外的引用。

### 3.131 自动导入 E2E（mock codeAction only，2026-12-08）

- mock LSP：当 `context.only` 含 `source.organizeImports` 时返回“插入 import os”的 WorkspaceEdit；
- E2E `autoimport`：命令面板 `auto import` → Enter 应用，断言 buffer 第一行 `import os`，通过；
  截图 `docs/e2e/autoimport.png`。
- E2E 总数 **83（默认 79 + opt-in 4）**；单测 **295 passed**。
### 3.132 提取函数：tree-sitter AST 版（2026-12-08）

- `refactor.rs` 改用 `tree_sitter_python`：
  - 按行范围取 byte 区间，遍历 AST 的 identifier；
  - 区分 store（赋值/for/with/参数/import）与 load，排除属性名、关键字、内建名；
  - load 且未被选中块绑定的名字作为参数；
  - 选中块中的多个 `return` 原样保留进新函数；
  - 选中块整体缩进进 `def`，原位置替换为 `name(params)`（调用点替换）。
- 单测 5 个：顶层提取、自由变量、多 return、headless 临时文件、非法输入；
  全套 **296 passed**。
- 限制：不处理闭包/global/nonlocal/async；不更新选区之外的调用点；
  选区必须是整行；属性级副作用不分析。
### 3.133 0.7.0 发布：AST 提取函数（2026-12-08）

- 0.7.0：tree-sitter AST 提取函数（自由变量、多个 return、调用点替换），
  自动导入 E2E，跨文件重命名 E2E，真实 UI 离屏快照。
- release 构建 + Inno 安装包（9.7 MB）；静默安装 exit 0。
- 测试 **296 passed**；E2E 83。
### 3.134 项目级调用点重命名（AST，2026-12-08）

- `refactor::rename_callsites(root, old, new)`：递归扫描 `.py`（跳过 .git/target/.mynova/venv），
  tree-sitter 找 `call` 节点的 identifier callee，只替换 `old(...)`，不动定义/属性调用；
  逆序 byte 替换，返回 (files, edits)。
- GUI 命令 `项目重命名调用`（别名 `rename callsites`）：光标处取标识符 → 输入新名 → 全项目替换。
- 单测 `renames_callsites_across_files`：a.py 定义不变，b.py 两处调用变 bar()。
- 限制：只改 callee 标识符，不处理 `obj.old()`、字符串引用、跨语言；不做备份。

### 3.135 提取函数 GUI E2E（2026-12-08）

- 之前失败的 `extractfunc` 重新启用：当前行 → 命令面板 `extract function` → 输入 taken；
- 断言 buffer 出现 `def taken():` 与 `taken()`，通过；截图 `docs/e2e/extractfunc.png`。
- E2E 总数 **84（默认 80 + opt-in 4）**；单测 **297 passed**。
### 3.136 完整 AST 重命名：定义点 + 调用 + 属性（2026-12-08）

- `refactor::rename_symbols(root, old, new)`：递归 `.py`，替换所有 identifier 等于 old 的
  AST 节点（定义名、调用 callee、`obj.method` 的属性名、变量引用），逆序 byte 替换。
- GUI 新命令 `项目重命名符号`（别名 `rename symbols ast`）：
  光标处标识符 → 输入新名 → 全项目替换；与仅 callee 的 `项目重命名调用` 并存。
- 单测 `renames_definitions_calls_and_attributes`：
  `def foo` → `def bar`，`foo()` → `bar()`，`obj.foo()` → `obj.bar()`，`x = foo` → `x = bar`；
  2 文件 4 处。
- 测试 **298 passed**；E2E 84。
- 限制：仍是文本/作用域无关重命名，同名不同作用域会一起改；不处理字符串、跨语言、动态属性。
### 3.137 作用域感知 AST 重命名（2026-12-08）

- `rename_symbols_scoped`：遍历 identifier 时检查祖先 function/class/lambda 是否局部绑定同名
  （参数/赋值/for/with），被遮蔽的 load 不替换；定义名、属性名（obj.method）仍替换。
- GUI `项目重命名符号` 改用 scoped 版本；`rename_symbols` 保留为无作用域 fallback（dead_code allow）。
- 单测 `scoped_rename_skips_shadowed_locals`：
  `def foo` 与 `foo()`/`obj.foo()` 改名，`def local(foo): return foo` 保持不动；2 文件 3 处。
- 测试 **299 passed**；E2E 84。
- 限制：只按词法作用域近似；不处理闭包捕获、global/nonlocal、跨文件导入别名解析。
### 3.138 0.7.1 发布：作用域感知 AST 重命名（2026-12-08）

- 0.7.1：作用域感知重命名（跳过局部遮蔽）、完整 AST 重命名、提取函数 AST/多 return、
  项目调用点替换。
- release 构建 + Inno 安装包（9.7 MB）；静默安装 exit 0。
- 测试 **299 passed**；E2E 84。
### 3.139 P0：提案 base hash + 重构备份（2026-12-08）

- `agent_propose_patch` 记录目标文件 `base_sha256`；`agent_apply_patch` 在未 `force` 时
  比对当前 hash，不一致拒绝；目标从“不存在”变为存在也拒绝。
- GUI 批准提案同样校验 `base_sha256`，不再盲目覆盖。
- `rename_symbols/callsites/scoped` 写盘前备份到
  `.mynova/refactor/<secs>/<相对路径>`（临时目录测试覆盖）。
- 未做：多文件事务回滚、重构 dry-run 预览/确认；当前是“写前备份 + 直接执行”。

### 3.140 P1：崩溃标记 + 虚拟环境激活（2026-12-08）

- `backup` 新增 session marker：启动 `begin_session`，干净关闭 `end_session`；
  只有 marker 存在（异常退出）才 `prompt_restore`。
- `runner` 对 venv 解释器设置 `VIRTUAL_ENV`、prepend `Scripts/bin` 到 PATH、移除 `PYTHONHOME`。
- 未做：LSP/Notebook 同样注入环境变量；`conda` 根目录 python 探测修正；
  插件/重构移出 UI 线程；LLM provider 与签名更新。
### 3.141 环境注入扩展到 LSP/Notebook + conda 路径（2026-12-08）

- `mynova-lsp` / `mynova-notebook` 在启动子进程时识别 venv 的 Scripts/bin 解释器，
  设置 `VIRTUAL_ENV`、前置 PATH、移除 `PYTHONHOME`；`runner` 已有同样逻辑。
- `envdetect::venv_python` 增加 `<prefix>/python.exe` / `<prefix>/python`，支持 conda 根目录。
- 未做：作用域重构 dry-run/确认、插件/重构异步、LLM provider、签名更新。
### 3.142 重构确认 + 插件异步（2026-12-08）

- 项目重命名调用/符号改为两步：输入新名后进入确认面板，Enter 才执行，Esc 取消；
  状态栏/面板显示 from → to。
- 插件运行改为 worker thread + mpsc：UI 立即返回“运行中”，`poll_plugin` 收结果；
  仍不能中途取消 Wasmtime（燃料上限兜底）。
- 未实现：重构扫描仍同步；LLM provider、签名更新未做。
- 测试 **300 passed**；E2E 84。
### 3.143 LLM provider：OpenAI 兼容解释（2026-12-08）

- 新增 `llm.rs`：`MYNOVA_LLM_URL/KEY/MODEL` → curl POST `/chat/completions`，
  解析 `choices[0].message.content`；12000 字符上限、60s 超时。
- GUI 命令 `AI：解释选中`（别名 `ai explain`）：有选区用选区，否则当前行；
  worker thread 请求，`poll_llm` 结果写底部面板；**不注册工具、不自动改文件**。
- 测试：请求体结构、响应/错误解析（2 个，不联网）。
- 限制：无流式、无 token 计费、无 provider 多选；prompt 只做代码解释。

### 3.144 更新包 SHA-256 校验（2026-12-08）

- `update::sha256_file/verify_sha256`；CLI `mynova-app --verify-sha256 <file> <hash>`。
- 单测 `verifies_sha256_of_file`。
- 限制：**不是签名更新**；没有 Authenticode/Apple 公证，也没有自动下载/替换 exe。
  签名需要密钥与 CI secret，当前只做完整性校验。
- 测试 **303 passed**；E2E 84。
### 3.145 签名更新 manifest（Ed25519，2026-12-08）

- `update` 增加 Ed25519：
  - `verify_with(pubkey,payload,sig)` / `verify_manifest(payload,sig)`；
  - `sign_manifest(payload,private_hex)`；
  - 内嵌生产公钥 `UPDATE_PUBKEY_HEX`；私钥只应放 CI secret。
- CLI：
  - `mynova-app --verify-manifest <manifest> <sig.hex>`
  - `mynova-app --sign-manifest <manifest> <private-hex>`（维护者/CI 用）
- Release workflow 增加可选签名步骤：设置 `MYNOVA_UPDATE_KEY` 后生成
  `dist/update-manifest.txt`（version + 每个安装包 SHA-256）和 `.sig` 并上传；
  secret 未设置时跳过，Release 仍可发布但无签名 manifest。
- 单测 `ed25519_manifest_roundtrip`：正确签名通过、篡改失败；另用 CLI 实测签名/验签 roundtrip。
- 限制：**代码签名/公证仍未做**；内嵌公钥对应的私钥必须由维护者转入 CI secret，
  当前 0.7.1 及之前 Release 没有签名 manifest。
### 3.146 实用化补丁：脱敏 / 插件权限 / 崩溃日志 / 基准 / 跨平台 CI（2026-12-08）

- 反馈包脱敏：新增 `redact.rs`，对 audit/timeline/环境路径中的 token、Bearer、API key、
  `C:\Users\<name>`、`/home/<name>` 打码；feedback bundle 使用脱敏后的内容。
- 插件权限：`<name>.plugin.json` 可声明 permissions；只允许
  `log/read_file/stage_write`，出现 `network/shell/write_file` 直接拒绝运行。
- panic hook：写 `.mynova/crash.log`（时间、panic、backtrace），不覆盖原默认 hook 输出。
- 基准：`tools/bench.ps1` 用 release 版离屏快照测 3 次，写 `.mynova/bench.json`；
  本机热身约 **2.06s**，冷启动约 4.2s。
- 文档：`docs/QUICKSTART.md` 5 分钟上手。
- CI：test matrix 增加 `macos-latest`（单元测试，不含 GUI E2E）。
- 测试 **305 passed**；E2E 84。
- 仍未做：Authenticode/公证、自动下载+验签替换、多文件事务、左右分屏 Diff、全异步。
### 3.147 多文件事务：agent_propose_batch / agent_apply_batch（2026-12-08）

- MCP 工具 24 → **26**：
  - `agent_propose_batch`：1..50 个文件，逐个记录 `base_sha256`，总大小 ≤4 MiB；
  - `agent_apply_batch`：预检所有 base hash/文件锁，备份到 `.mynova/agent/txn/<id>/`，
    再逐文件写临时文件+rename；任一失败回滚已写文件。
- 仍是 staging → 人类 `authorized=true` 才落盘；readonly 拒绝。
- 测试 `batch_apply_is_all_or_nothing`：改一个文件后 batch 拒绝且两个文件都不变；
  `force=true` 才覆盖。
- 测试 **306 passed**；E2E 84。
- 未做：GUI batch 审阅、左右分屏 Diff、真实 pyright 矩阵、Authenticode/公证。
### 3.148 左右分屏 Diff（2026-12-08）

- `mynova-gpu` 新增 `SideDiffRow` / `SideDiffView`，`Frame.side_diff`；
  面板区画左右两列、中缝分隔线，左右各自截断。
- GUI：Agent 提案 Diff 按 **V** 在统一视图/左右分屏间切换；`A` 仍接受/拒绝 hunk，
  Enter 应用；左右视图按行号对齐（old 侧 Same+Delete，new 侧 Same+Add），
  自动滚到当前 hunk 的上一行上下文。
- 状态栏/标题提示：`Diff 左右分屏 · path · V 切回统一 · A 接受/拒绝`。
- E2E `agentdiff` 增加 V 步骤，截图 `docs/e2e/agentdiff-side.png`（1/1 PASS）。
- 测试 **307 passed**；E2E 84。
- 限制：按行号对齐，纯插入/删除后行会错位；没有词级高亮、没有左右独立滚动/行号。
### 3.149 逐行 diff 综合测试文件（2026-12-08）

- 抽出纯函数 `agent_diff::side_rows(lines, selected)`，GUI 只做颜色映射；
  左右分屏按“同一变更块内 Delete/Add 顺序配对”，纯插入/删除只占一侧。
- 新增 `crates/mynova-app/src/diff_tests.rs`（`#[cfg(test)]`，单文件 11 个测试）：
  - 替换按块配对（a/a、b/B、c/c、d/D）；
  - 纯插入/纯删除只占一侧；
  - 多行删除/新增按顺序配对；
  - 滚动带一行上下文；
  - 全部接受/只接受一个 hunk/全部拒绝；
  - 相同输入无行无 hunk；
  - 无尾换行不合并；
  - 越界 hunk 滚到顶部。
- E2E `agentdiff` 仍 1/1 PASS，截图 `docs/e2e/agentdiff-side.png`。
- 测试 **318 passed**；E2E 84。
- 说明：只合并了 diff/左右分屏相关测试到单文件；没有把所有 crate 单测塞进一个文件（那会破坏模块隔离）。
### 3.150 Diff 应用安全：base hash / 锁 / 备份 / 审计（2026-12-08）

- `open_agent_diff` 记录目标文件 `base_sha256`，`agent_diff_side` 重置；
- `apply_agent_diff` 应用前：
  - 校验路径 jail；
  - 检查 `.mynova/agent/locks.json` 的活动锁；
  - 比对当前文件 hash，变化则拒绝并提示重新打开；
  - 写前备份到 `.mynova/diff/<秒>/<相对路径>`；
  - 写临时文件 + rename；失败用内存原字节恢复；
  - 成功写 `.mynova/audit.log`（`agent_diff_apply`，含 accepted/total）。
- 标题/状态栏显示 `已接受 N/M`；新增 `Shift+A` 全接受、`Shift+R` 全拒绝，
  `A` 仍是切换当前 hunk；Enter 应用，Esc 取消。
- 测试：`diff_lock_owner_reads_active_lock`、`diff_backup_copies_file`；
  E2E `agentdiff` Check 增加“备份存在 + audit 含 agent_diff_apply”断言。
- 测试 **324 passed**；E2E 84。
- 限制：锁是 advisory；备份没有自动清理/保留策略；stale hash 只有代码路径，
  没有独立 E2E 篡改用例；Shift+A/R 只有实现，没有键盘 E2E。
### 3.151 设置页侧栏左右位置（2026-12-16）

- 会话字段：`settings::Session.sidebar_right`（默认 `false` = 左侧）；`load_from`
  对旧版 settings.json（没有该字段）回退左侧；`save_to` 写入 `sidebar_right`。
  `session_roundtrip` 往返 + `sidebar_right_defaults_to_left_and_reads_old_settings` 旧文件兼容各一条测试。
- GUI：`GuiApp.sidebar_right`；`apply_session` 读取、`session_snapshot` 写回；
  设置模态第 3 个按钮「侧栏位置」（`SETTINGS_BUTTONS` 3 → 4，`activate_setting(2)` 切换 +
  `save_session()` 立即保存），`setting_step` 测试改为 4 按钮循环。
- 几何统一在 `mynova_gpu::layout_columns(width, sidebar_w, has_sidebar, sidebar_right, right_total)`
  → `(sidebar_x, editor_left, editor_right)`：
  - 左：`sidebar_x = ACTIVITY_W`，`editor_left = ACTIVITY_W + sidebar_w`；
  - 右：`sidebar_x = width - right_total - sidebar_w`，`editor_left = ACTIVITY_W`；
  - 右侧工具窗 `right_total` = Content 面板（显示时 `RIGHT_PANEL_WIDTH`）+ 图标栏 `RIGHT_RAIL_WIDTH`。
- `Frame` 新增 `sidebar_right: bool`。renderer 的 gutter / text_x / 折叠标记 / 侧栏绘制全部按
  `editor_left` / `sidebar_x` 算；`clip_right`（gui 计算）在右侧有侧栏时也扣掉侧栏宽度，
  body scissor 裁掉编辑区右边（否则正文/选区会压到右侧侧栏上）。
- 顺手修正：侧栏的标题/行/选中条以前按 `0` 起点绘制（背景在 `ACTIVITY_W` 起、命中区也在
  `ACTIVITY_W` 起），在活动栏 + 侧栏并存时会错位；现在统一 `sidebar_x` 起点。
- GUI 命中：`sidebar_x()` / `editor_right_x()` / `right_dock_width()` / `editor_sidebar_width()`；
  鼠标按下（行点击、右键菜单）与拖宽分隔线都改用右侧几何；右侧时拖宽
  `clamp_sidebar_width(width - right_dock_width() - x)`。
- 证据：`mynova-gpu` 单测 `layout_columns_places_sidebar_left_or_right`、
  `headless_sidebar_right_draws_sidebar_on_right_with_title_inside`（离屏像素断言）；
  手动 E2E（tools\e2e\target\debug\e2e.exe 发键 + 截图）：
  `docs/editor-sidebar-left.png`、`docs/e2e/sidebar-settings-modal.png`、
  `docs/e2e/sidebar-settings-right.png`、`docs/e2e/sidebar-right.png`、
  `docs/e2e/sidebar-right-persisted.png`；`MYNOVA_DEBUG_STATE` 的 `sidebar.right/x`
  与 `settings.json` 的 `sidebar_right` 都断言过（重启后仍为右侧）。
- 限制：没有新增 E2E 用例到 `tools/e2e/cases.ps1`（本次是手动 e2e.exe 流程）；
  窄窗口下编辑器会先被压到最小宽度，侧栏不参与自适应折叠。
### 3.151 AI 生成应用（MyNova 内置，2026-12-18）

- 命令 `AI：生成应用`（别名 `ai generate`）：
  - 弹出输入框，输入应用需求，Enter 生成 / Esc 取消；
  - `llm::ask` 在 worker thread 调 OpenAI 兼容接口；系统提示要求输出
    “单文件 HTML、原生 HTML/CSS/JS、无 CDN、localStorage、表单校验”；
  - `llm::clean_html` 去掉 markdown 围栏、截取 `<!DOCTYPE html>...</html>`；
  - 生成成功后新标签 `generated.html`（modified），不自动落盘，需检查后 Ctrl+S；
  - 无 LLM 配置时只提示配置环境变量，不影响编辑器其他功能。
- 新增 `tools/mock_llm.py` + E2E `aigen`（mock 返回带围栏 HTML）：
  - 断言 tab 出现 `generated.html`、编辑器行内容含 `Mock App`；
  - 截图 `docs/e2e/aigen.png`（1/1 PASS）。
- 单测 `cleans_markdown_fences_and_extracts_html`。
- 测试 **325 passed**；E2E **85**。
- 限制：生成依赖外部 LLM；不流式、不自动保存、不内置 HTML 预览/运行沙箱；
  不生成多文件工程；模型输出需人工审查。
### 3.152 离线模板生成应用（2026-12-18）

- 新增 `appgen.rs`：不联网、不调用 LLM，按需求关键词生成单文件 HTML：
  - 总账/工资/考勤/收支/流水/记账/ledger → 总账管理（`include_str!` 内置 examples/ledger.html）；
  - 待办/todo/任务/清单 → 待办清单（localStorage）；
  - 笔记/note/记事/日记 → 笔记（localStorage）；
  - 计算器/calculator/算账 → 计算器（localStorage）；
  - 其他 → 通用页面（标题转义，localStorage 草稿）。
- GUI 命令：
  - `AI：离线生成应用`（别名 `ai offline`）：始终走本地模板；
  - `AI：生成应用`：已配置 `MYNOVA_LLM_*` 走 LLM，未配置自动回落本地模板。
- 结果仍写入新标签 `generated.html`（modified），不自动保存。
- 测试：appgen 3 个单测（匹配、单文件/无外链/localStorage、通用模板转义）；
  E2E `aigenoffline`（无 LLM 环境）断言 `generated.html` + 内容含 `总账管理`，截图
  `docs/e2e/aigen-offline.png`。
- 测试 **328 passed**；E2E **86**。
- 限制：离线只能生成内置模板，不能理解任意需求；LLM 路径仍需外部接口；
  生成结果不自动保存/不内置预览。
### 3.153 离线生成完善：自定义模板 + 生成预览（2026-12-18）

- `appgen::custom_template(prompt, root)`：优先扫描项目
  `.mynova/templates/*.html`；文件名按 `-_. ` 分词，任意词命中需求即使用该模板；
  `generate_with_root` 先自定义、后内置（总账/待办/笔记/计算器/通用）。
- GUI `AI：生成应用` / `AI：离线生成应用` 改为 `generate_with_root(prompt, cwd)`。
- 新命令 `AI：预览生成页面`（别名 `preview app`）：
  - 当前缓冲区必须以 `<!DOCTYPE` / `<html` 开头；
  - 写入 `.mynova/preview/<文件名>.html`（文件名做 ASCII 清洗）；
  - 用系统默认浏览器打开，不修改原文件。
- 修复 `mynova-notebook` 在新 `png` 下 `output_buffer_size()` 返回 `Option<usize>`
  导致的编译错误（`unwrap_or(0)`）。
- 测试：`uses_custom_template_before_builtin`；全套 **329 passed**；
  E2E `aigenoffline` 仍 1/1 PASS（E2E 86）。
- 未专门验证：预览命令的浏览器打开动作（会拉起外部浏览器，未做 E2E）；
  自定义模板语法/安全由用户负责，只校验文件含 `<html`/`<!doctype`。
### 3.154 离线模板扩展 + 模板列表（2026-12-28）

- `appgen.rs` 新增 3 个内置模板：
  - 库存/进销存/inventory/仓库 → 库存管理（品名/数量/单价/总值，localStorage）；
  - 发票/报价/invoice/quote → 报价单（客户/项目/数量/单价/合计/打印，localStorage）；
  - 问卷/调查/报名/survey → 问卷报名（姓名/联系方式/方案/备注/查询/删除）。
- 新增 `list_templates(root)`：返回内置模板名 + `.mynova/templates/*.html` 自定义模板名。
- GUI 新命令 `AI：模板列表`（别名 `template list`）：底部面板列出内置/自定义模板与关键词说明。
- 单测 `matches_known_templates` 扩展覆盖库存/报价/问卷；全套 **329 passed**。
- E2E `aigenoffline` 仍 1/1 PASS（E2E 86；模板列表命令只做单元/构建验证，未加独立 E2E）。
### 3.155 AI 生成闭环：校验 / 多文件 / 追问（2026-12-28）

- `appgen::validate_html`：静态校验 DOCTYPE/html 闭合、title/viewport 警告、
  script/style 标签配对、外链引用警告、localStorage 缺失警告；不执行 JS。
- 生成成功（LLM/离线）后自动校验：有错误/警告时面板显示 `AI 生成校验`，否则隐藏面板。
- `appgen::split_html`：抽取第一个 `<style>` 和最后一个内联 `<script>` 为
  `style.css`/`app.js`，`index.html` 保留引用；无 style/script 时仍生成对应文件。
- GUI 命令：
  - `AI：校验当前 HTML`（`check html`）：面板显示错误/警告；
  - `AI：保存为多文件项目`（`multi file`）：写入 `generated_app/`（冲突自动 `_2`），需先通过校验；
  - `AI：继续修改生成`（`ai iterate`）：把上一次生成 HTML + 修改要求发给 LLM，重新生成；
  - 生成结果记录在 `last_generated_html`。
- 测试：`appgen` 6 个单测（新增 validate/split）；
  E2E `aigenmulti`（离线生成 → 多文件拆分）断言 `index.html/style.css/app.js` 且引用正确，
  截图 `docs/e2e/aigen-multi.png`。
- 测试 **331 passed**；E2E **87**。
- 限制：校验是静态检查，不执行 JS；多文件拆分只拆单文件 HTML；
  追问修改依赖 LLM；预览仍是外部浏览器。
### 3.156 内置预览接入用户 DM_LL 渲染器（2026-12-28）

- `AI：内置预览`（`preview inline`）：
  - 先校验当前 HTML；
  - 优先调用用户自己的 `MY_MUSE/DM_LL/dm_browser/src/render/dm_render_test.exe <html> 1200 800 --png <png>`；
  - 可用 `MYNOVA_DM_RENDERER` 覆盖路径；找不到时回退系统 Edge headless；
  - 结果 PNG 用 `mynova_notebook::inline_image` 解码后放进底部图片面板（标题“图片预览（内置）”）。
- 新增 `preview_pending()` 并接入 `about_to_wait` 的 `WaitUntil` 轮询：
  - 修复后台渲染完成但无事件唤醒导致面板一直停在“正在生成内置预览…”的问题。
- `request_redraw` 覆盖预览结果与失败状态。
- E2E `aigeninline`：离线生成总账 → `preview inline` → 断言面板标题含“图片预览”；
  截图 `docs/e2e/aigen-inline.png`，1/1 PASS。
- 测试 **331 passed**；E2E **88**。
- 限制：DM_LL 自研渲染器当前跳过 JS，生成页的 JS 交互数据不会在截图里执行；Edge 回退可执行 JS。