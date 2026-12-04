# docs/e2e — 十二条窗口用例的截图证据

由 `tools/e2e/cases.ps1` 生成（2026-12-05 02:43–02:46）。脚本只做 **tools/e2e*** 范围内的
自动化，不重新编译主应用，直接使用现有的 `target\debug\mynova-app.exe`。

覆盖 12 类冒烟：`startup` / `menu` / `settings` / `find` / `terminal` / `panel` /
`folding` / `git` / `multicursor` / `settingskeys` / `altclick` / `foldclick`。

## 用例与期望

| 用例 | 启动/按键 | 期望截图 |
|---|---|---|
| `startup` | `mynova-app.exe README.md`，按 `Esc` 关掉「恢复最近备份」提示 | README 正文 + 标签栏 + 菜单栏 + 右侧 Content 面板 |
| `menu` | 关恢复提示 → 命令面板输入 `toggle` 关右侧面板 → `Alt+E` | 右上角出现「编辑」下拉（撤销/重做/…/格式化文档），状态栏「已隐藏右侧面板」 |
| `settings` | `Ctrl+Shift+P` → 输入 `settings` → `Enter` | 居中「设置」模态：主题、保存时格式化、切换主题/格式化保存/关闭 |
| `find` | `Ctrl+F` → `Alt+C`（区分大小写：关）→ 输入 `mynova` → 点一下正文 | 顶部查找栏「查找: MYNOVA  1/41」+ 正文黄色命中高亮 |
| `terminal` | `F6` 聚焦终端 → 输入 `echo e2e` + `Enter` → 等 2s | 底部终端面板（PTY cmd.exe）回显 `ECHO E2E` 和输出 `E2E` |
| `panel` | `Ctrl+Shift+P` → 输入 `toggle right panel` → `Enter` | 右侧面板收起为图标栏，编辑器区域变宽，状态栏「已隐藏右侧面板」 |
| `folding` | 打开 `fixtures/fold.py` → `Alt+V` → 7×`↓` → `Enter`（视图菜单第 8 项「折叠/展开当前块」） | 第 1 个 `def` 折叠为一行：行号 `1,5,6,7,8`（`STATE.gutter`），状态栏「已折叠」 |
| `git` | `%TEMP%` 临时仓库（`git init` + 基线提交 + 1 处未提交改动）→ `Ctrl+Shift+P` → `git commit` → `Enter` → 输入 `e2e commit` → `Enter` | `git log` 出现第 2 个提交且工作区干净；状态栏「已提交：[master …] …」+ `⎇ master`（无 ±N） |
| `multicursor` | 打开 `fixtures/multi.py` → `Ctrl+Shift+P` → `add cursor` → `Enter` → 输入 `X`；第二步 `Ctrl+Z` | `multicursor-typed.png`（两行 `Xaaa`/`Xbbb` + 2 个光标）；`multicursor.png`（一次撤销回到 `aaa`/`bbb`） |
| `settingskeys` | 打开设置模态 → 按 `a`（应被吞掉）→ `↓`+`Enter`（切「保存时格式化」）→ `↓`+`Enter`（关闭） | 4 张截图；无标题 `*`、`modified` 始终 false；`settings.format_on_save` 由 false→true |
| `altclick` | 打开 `fixtures/multi.py` → `Alt`+点击第 3 行行中心 → 输入 `Y` | `altclick.png`（2 个光标，行 0 与行 2）；`altclick-typed.png`（`Yaaa` + `cccY` 两行同改） |
| `foldclick` | 打开 `fixtures/fold.py` → 点第 6 行 `def second` 行号槽的 `-` → 再点同一位置 | `foldclick.png`（行号 1..6，`folded_starts=[6]`）；`foldclick-open.png`（展开回 1..8） |

`panel` 的按键串在脚本里写成
`ESC,CTRL+SHIFT+P,toggle,SPACE,r,i,g,h,t,SPACE,p,a,n,e,l,ENTER`，原因见下文
「命令面板输入 toggle right panel 的两个坑」。

## 本次运行结果（2026-12-05 02:43–02:46）

`powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1` 退出码 **0**，
12/12 PASS，单次运行约 3 分 10 秒（`foldclick` 因共享桌面被抢前台重试 1 次后通过）：

| 用例 | PNG | 大小 | 中心非白比例 | 画面 / 断言 |
|---|---|---|---|---|
| `startup` | `docs/e2e/startup.png` | 833,776 B | 1.0000 | README 正文 + 标签栏 + 菜单栏 + 右侧 Content 面板 |
| `menu` | `docs/e2e/menu.png` | 852,314 B | 1.0000 | 右上角「编辑」下拉（撤销/重做/…/格式化文档），状态栏「已隐藏右侧面板」 |
| `settings` | `docs/e2e/settings.png` | 779,939 B | 1.0000 | 居中「设置」模态：主题 深色、保存时格式化 关、三个按钮 |
| `find` | `docs/e2e/find.png` | 839,024 B | 0.9999 | 查找栏「查找: MYNOVA  1/41」+ 正文 `MyNova`/`mynova` 黄色高亮；状态栏「区分大小写: 关」 |
| `terminal` | `docs/e2e/terminal.png` | 640,325 B | 1.0000 | 终端面板「终端（PTY cmd.exe）」+ `C:\...\MyNova>ECHO E2E` / `E2E` / 新提示符 |
| `panel` | `docs/e2e/panel.png` | 831,393 B | 1.0000 | 右侧 Content 面板消失、只剩图标栏；状态栏「已隐藏右侧面板」 |
| `folding` | `docs/e2e/folding.png` | 114,727 B | 1.0000 | 行号 `1,5,6,7,8`（`STATE.gutter`），`STATE.folded=1`，状态栏「已折叠」；行号槽显示 `-`/`+` |
| `git` | `docs/e2e/git.png` | 113,327 B | 1.0000 | `git log` 第 2 个提交 `e2e commit`、工作区干净；状态栏 `⎇ master`（无 ±N） |
| `multicursor` | `docs/e2e/multicursor-typed.png` + `multicursor.png` | 103,027 B | 1.0000 | `STATE` 序列：`lines=Xaaa,Xbbb` + `cursors=2`（两行同改）→ 一次 `Ctrl+Z` 后回到 `aaa,bbb` |
| `settingskeys` | `docs/e2e/settingskeys-{open,swallow,format,closed}.png` | 832,947 B | 1.0000 | 模态期间 `modified=false`（字母没进正文）；`settings.format_on_save` false→true；再 `↓+Enter` 关闭 |
| `altclick` | `docs/e2e/altclick{,-before,-typed}.png` | 109,938 B | 1.0000 | `Alt`+点击 → `cursors=[0,2]`；输入 `Y` → `Yaaa` + `cccY` 两行同改 |
| `foldclick` | `docs/e2e/foldclick{,-before,-open}.png` | 124,936 B | 1.0000 | 点行号槽 `-` → 行号 1..6、`folded_starts=[6]`；再点 → 行号 1..8 |

截图均为 1900×1000（DPI 感知后的物理像素）。同目录 `.log` 是 e2e 的
`center_nonwhite` / 退出码信息；`*.app.log` 是应用 stderr（含每帧 `STATE` JSON，
体积大、每次运行重新生成，已加入 `.gitignore`），Git 用例的临时仓库跑完即删。

## cases.ps1 新增的校验

沿用原来的白帧校验/前台校验/只杀自己 PID，另外补了语义检查，避免「截图不白但
画面不对」被误判成 PASS：

1. **标题守卫**：每条用例截图后读 MyNova 窗口标题，若以 `*` 开头（正文被改）
   直接判 FAIL。这能抓住「命令面板/查找栏没打开、按键落进正文」以及按键串窗。
   主动改正文的 `multicursor` 用例用 `AllowModified = $true` 显式放行。
2. **e2e 退出码 + PNG 存在 + 大小 ≥ 10 KB + `center_nonwhite` 比例**（原有）。
   新用例把比例下限提高到 0.2（白帧阈值 0.005 太松，见「已知坑」）。
3. **STATE 语义断言**（2026-12-05 新增）：应用以 `MYNOVA_DEBUG_STATE=1` 启动时，
   `GuiApp::render()` 每帧往 stderr 写一行
   `STATE {"gutter":[…],"cursors":[…],"lines":[…],"folded":N,"git":"⎇ 分支 ±N",…}`。
   `cases.ps1` 把应用 stderr 重定向到 `<case>.app.log`，用例的 `Check` 脚本块
   对 STATE 做顺序断言：
   - `folding`：最后一帧 `gutter` 必须是 `1,5,…` 且 `folded ≥ 1`；
   - `git`：提交后 STATE 的 `git` 必须匹配 `⎇ (master|main)`（无 `±N`），
     并另跑 `git log` / `git status --porcelain` 做磁盘断言；
   - `multicursor`：先出现 `lines=xaaa,xbbb` 且 `cursors` 有 2 个的 STATE，
     之后出现 `lines=aaa,bbb` 的 STATE（一步撤销）。
   这比"截图不是白帧"强一档：能断言**行号、行文本、光标数、Git 摘要**。

失败会重试一次；仍失败则该条记 FAIL（退出码 1），不会伪造 PASS。

## 用例参数：`-File` / `-FixtureDir` / `-Only`（2026-12-05）

```powershell
# 默认：老用例打开 README.md，folding/foldclick 打开 fold.py，multicursor/altclick 打开 multi.py
powershell -File tools\e2e\cases.ps1

# 临时用某个文件跑全部用例（手工复现时用）
powershell -File tools\e2e\cases.ps1 -File tools\e2e\fixtures\fold.py

# 只跑某几条（调试时不必等 12 条跑完）
powershell -File tools\e2e\cases.ps1 -Only folding,git,multicursor,settingskeys,altclick,foldclick
```

用例结构（`$cases` 里的 hashtable）新增字段：

| 字段 | 作用 |
|---|---|
| `Fixture` | 打开 `tools/e2e/fixtures/` 下的哪个文件（默认 README.md） |
| `Steps` | 多步：`@{ Keys=…; PostMs=…; Png=… }`，每步单独截图；第一步用标题精确锁窗，后续只按 pid |
| `Click` / `ClickModifiers` | 点击坐标（`"x,y"`）与点击时按住的修饰键（`ALT/CTRL/SHIFT`） |
| `Prepare` / `Cleanup` | 用例前后钩子（`git` 用例用它在 `%TEMP%` 建临时仓库并在跑完删除） |
| `Check` | 接收 `States`（STATE 对象数组）、`Pngs`、`AppLog` 的断言脚本块，失败即抛异常 |
| `AllowModified` | 允许正文被改（跳过标题守卫） |
| `MinNonWhite` | 该用例的白帧比例下限（新用例 0.2） |

`Click` 也可以写成脚本块：`param($ctx)` 里拿 `$ctx.States`，用应用上报的
`STATE.layout`（`top/pad_top/line_h/fold=[左,右]`）**现算**点击坐标，
而不是把行高、行号槽宽度复制进 PowerShell（`altclick`、`foldclick` 即如此）。

脚本还会把 `MYNOVA_BACKUP_DIR` 指到 `%TEMP%\mynova-e2e-backup-*` 并在结束时删除：
否则用户真实备份里的旧 `.bak` 会在启动时弹「恢复最近备份」，把后续按键吃掉
（实测出现过一次串到旧文件、标题变成 `* multi.py`）。恢复功能由 `recovery.ps1` 专测。

fixture：`fixtures/fold.py`（两个 `def`，第一个占 1–4 行）、`fixtures/multi.py`（`aaa/bbb/ccc`）。

## `--click` 以前不移动鼠标（2026-12-05 修复）

`e2e-core::click_at` 原来只发 `MOUSEEVENTF_LEFTDOWN/UP`，`MOUSEINPUT.dx/dy` 在不带
`MOUSEEVENTF_MOVE|ABSOLUTE` 时被系统忽略——点击总是落在**当前物理光标位置**，
而 MyNova 的 `on_mouse_down` 取的是上一条 `CursorMoved` 的坐标（`cursor_pos`）。
结果：`--click 400,112` 在自动化里可能点不到目标，甚至因为 `cursor_pos` 停在 (0,0)
而落在顶栏上被忽略。

修复：`click_at` 先 `SetCursorPos(ClientToScreen(...))` 并等 80ms（让 Windows 生成
`WM_MOUSEMOVE`、应用更新 `cursor_pos`），再发按下/抬起。`find`/`altclick`/`foldclick`
都依赖这条路径；`Alt+点击` 的修饰键在点击前按下、点击后逆序松开。

## P0-02 裁剪决策：保留顶点裁剪，不引入 GPU scissor（2026-12-05，已验收）

`Frame.clip_right`（右侧面板遮挡正文时设置）目前由**顶点生成期**裁剪实现：

- `push_text` 在 `px == BODY_PX && x >= clip_right` 时跳过后续字形；
- `push_rect` 对正文层矩形做 `clip_rect_width()`：起点越界丢弃、跨界收窄；
- 正文行循环结束后 `rect_clip_x` 复位为 `f32::MAX`，侧栏/面板/状态栏/菜单不受影响。

决策：**不**改成「正文层与覆盖层两次 draw call + `set_scissor_rect`」。理由与证据：

1. 语义等价：可见像素边界就是 `clip_right`，与右边界 scissor 结果一致；差别只在
   跨边界字形是整字丢弃还是半个字形，属亚像素视觉差异。
2. 没有自动判据兜底：深色主题下 `center_non_white_ratio` 恒为 1.0（背景本身不是白），
   截图断言抓不住"scissor 坐标写错导致整屏被裁"的回归；改成 GPU scissor 等于引入
   一个只能靠人眼验收的路径，违背「做法与结果一致」。
3. 语义被单测锁住：`mynova-gpu/src/renderer.rs` 的
   `clip_rect_width_drops_fully_hidden_and_clamps_crossing`（无裁剪/跨界收窄/
   起点在裁剪线上/完全越界四种情况）。
4. 实机证据：`menu.png`、`panel.png`、`multicursor*.png` 里正文在右侧面板/图标栏处
   截断，面板不透明、不被正文覆盖。

后续若要做真正的 scissor，前置条件是先有像素级断言（例如"右侧面板区域内的非背景色
比例 < ε"），否则不允许合并。

## 多光标渲染 panic：`cur - line.start_char` 下溢（2026-12-05 修复）

`multicursor` 用例第一次运行时窗口在输入 `X` 后直接消失，`e2e` 报"截图前目标窗口不在
前台"；应用 stderr 里有 `panicked at renderer.rs: attempt to subtract with overflow`。

原因：`cursor_here` 的语义是"本行有任意光标（含额外光标）"，但主光标准星分支仍然
`let col = cur - line.start_char`。主光标在第 1 行、额外光标在第 2 行时，画第 2 行会
拿主光标（pos=0）减该行起点（pos=4）→ `usize` 下溢 panic。

修复：抽出 `caret_col(cur, line_start, char_count) -> Option<usize>`，主光标不在本行
返回 `None`，不再绘制主光标准星；额外光标仍按各自位置画。回归测试
`caret_col_rejects_primary_cursor_from_another_line`。修后 `multicursor` 用例
连续两次通过（`STATE #52` 两行同改、`STATE #72` 一步撤销）。

## tools/e2e CLI 新增 `--post-keys-ms`

`tools/e2e/src/main.rs` 增加 `--post-keys-ms`：全部按键发完后、截图前额外等待。
原因：`terminal` 用例要在 `echo e2e` + `Enter` 之后等 2s 让 cmd 回显，而 e2e 原来只在
两条按键描述之间等待（`--key-delay-ms`），按键发完就立刻截图会抓不到输出。
命令面板/查找栏用例也用它给 UI 状态切换留时间（600–900ms）。

## 桌面互斥锁（与 recovery-e2e 对齐）

共享桌面（用户 + 多个子代理同时在跑 GUI 自动化）时，`SendInput` 只发给前台窗口，
两个脚本同时「抢前台 + 发按键」会串窗：实测出现过 `toggle ` 被输入进另一个 MyNova
窗口、按 `Ctrl+Shift+P` 后字符落进正文。只靠每条用例「发键前校验前台」挡不住
「校验通过后前台被抢走」的瞬间。

因此 `cases.ps1` 在启动 GUI 前先拿桌面锁：

- 路径：`%TEMP%\mynova-desktop-e2e.lock`（可用 `-LockPath` 覆盖）
- 创建：`CreateNew + FileShare.None` 原子创建，内容 `pid=… / ts=<ISO> / case=cases.ps1`
- 兼容：能解析 recovery.ps1 的单行锁 `recovery.ps1 pid=<PID> at <ISO>`
- 陈旧：锁超过 `-LockStaleSec`（默认 600s）视为陈旧并接管
- 等待：`-LockWaitSec`（默认 600s）内轮询；超时以**退出码 2** 放弃，不启动 GUI
- 收尾：`finally` 只删除自己 pid 的锁；`-NoLock` 可显式跳过（确认桌面空闲时用）

失败/超时不会留下锁，也不会在没锁的情况下开跑。

## find 用例为什么多按了 Alt+C、点了一下正文

这两步都是为了绕过**现有 exe 的行为**，不是 e2e 的缺陷：

1. **CapsLock + 大小写敏感**：`e2e` 的按键走 `SendInput` 的 VK 码、不带 shift，
   字母大小写取决于宿主 CapsLock。当前宿主 **CapsLock=ON**，输入 `mynova` 在
   winit 里变成 `MYNOVA`；查找默认「区分大小写」，README 里没有全大写的
   `MYNOVA`，会得到 0/0。所以先按 `Alt+C` 把查找切成「区分大小写：关」
   （截图状态栏可见），`MYNOVA`/`MyNova`/`mynova` 都能命中（41 处）。
   截图里查找栏显示 `MYNOVA` 也是这个原因。
2. **120ms 防抖 + `ControlFlow::Wait`**：README 是 15,121 字符（> 2000），
   `update_find` 只设置 `find_pending` 并等下一帧 `poll_find`；输入完最后一路按键后，
   事件循环进入 `ControlFlow::Wait`，没有后续重绘，搜索就一直不跑（查找栏停在
   `0/0`）。`cases.ps1` 用 `--click 700,600` 在正文里点一下触发重绘，此时 120ms
   已过，`poll_find` 立即执行，得到 `1/41`。
   这是主应用可修的 bug：防抖到期后应主动 `request_redraw()`（或每帧轮询）；
   修好后 `find` 用例的 click 可以删掉，`Alt+C` 也能按 CapsLock 状态决定是否保留。

点击正文只会移动光标，不会修改文件，不影响「标题守卫」。

## 命令面板输入 toggle right panel 的两个坑

1. **词形 token 会被当具名键**：`tools/e2e-core` 的按键解析先查具名键表，
   `right/left/up/down/home/end/enter/escape/space/tab/delete/insert/pageup/pagedown/f1..f24`
   这些词会被当成对应按键。写 `right` 会发方向键 Right，命令面板把它当
   「选中项下移」，查询串里不会出现 `right`——实测会变成「没有匹配的命令」。
   所以脚本把 `right` 拆成 `r,i,g,h,t` 逐字符输入；`toggle`/`panel`/`settings`
   不是具名键，整词输入没问题。
2. **大小写**：面板查询内部 `to_lowercase()` 再匹配别名，CapsLock=ON 时输入
   `TOGGLE RIGHT PANEL` 也能命中别名 `toggle right panel` → `切换右侧面板`。

## 为什么 menu 用例要先关右侧面板

当前可执行文件里，「编辑」菜单栏右对齐在窗口最右侧（`menu_label_rects`），
下拉菜单也画在那里（x ≈ 1668–1878）。但同一版本新增的右侧 `Content` 面板
（宽 260 + 图标栏 34）在渲染顺序上画在 `context_menu` **之后**，正好把下拉整块
盖住——按 `Alt+E` 后菜单确实被激活（「编辑」标签背景变亮、方向键/Enter 能执行
菜单项），但像素上看不到下拉。

为了在现有 exe 上拿到「下拉可见」的截图，`menu` 用例先通过命令面板
`toggle` → `切换右侧面板` 把右侧面板关掉，再按 `Alt+E`。这是工作区 UI 的
临时规避，不是 e2e 工具的缺陷；等主应用修复面板/菜单的绘制顺序后，这一步
可以去掉。

## 白帧判断

旧版按 PNG 文件大小 > 120 KB 判断「已绘制」。现在改为：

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

# 跑十二条用例（默认会先拿桌面锁）
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1

# 只跑某几条 / 临时换文件
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -Only settingskeys,altclick,foldclick
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -File tools\e2e\fixtures\fold.py

# 确认桌面空闲、不想等锁时：
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -NoLock
```

脚本输出 `docs/e2e/{startup,menu,settings,find,terminal,panel,folding,git,settingskeys-*,altclick*,foldclick*}.png`
和 `multicursor-{typed,}.png`，以及同名 `.log`（e2e 的 `center_nonwhite` 与退出码）
和 `<case>.app.log`（应用 stderr，含 `STATE` 行）。退出码：0 = 全部 PASS，
1 = 有用例失败，2 = 没拿到桌面锁（未启动 GUI）。

## 反例验证（确认白帧不会被放过）

用一个纯白 WinForms 窗口作为目标，
`e2e --title e2e-white-frame --max-attempts 2 --min-nonwhite-ratio 0.005`
连续两次得到 `center_nonwhite=0.0000`，退出码 1，报错「连续 2 次截图为白帧」。

## 工具单测

`tools/e2e-core` 10 passed（含 3 条像素比例断言）、`tools/e2e` 的 CLI 测试 3 passed
（新增「坏修饰键在找窗口前就失败」）；`mynova-gpu` 4 passed（模态几何 + 顶点裁剪 +
光标列边界 + 折叠标记范围）；`cargo build` 0 warning。

## 崩溃恢复用例（`tools/e2e/recovery.ps1`）

2026-12-05 新增。脚本在 `$env:TEMP\mynova-recovery-<随机>` 里造 `crash.py`，把
`MYNOVA_BACKUP_DIR` 指向它的 `backup` 子目录（不碰用户真实备份），验证三条路径：

| 路径 | 步骤 | 断言 / 证据 |
|---|---|---|
| 1 自动备份 | 启动打开 crash.py → 前台校验 → SendKeys `x` → 等 3.5s → 强杀进程 | 备份目录出现 `.bak`，内容 = `x`/`X` + 原文；`.meta.json` 1 个 |
| 2 恢复最近 | 重启打开同一 crash.py → 截恢复模态 → `e2e --keys ENTER` | 窗口标题含「恢复副本」（原路径已打开时的既定行为），`recovery-restore.png`、`recovery-copy.png` |
| 3 清空备份 | 新实例（未修改）`ESC` → `Ctrl+Shift+P` → 逐字符输入 `clear backups` → `ENTER`×2 | 备份目录 0 个文件；状态栏「已删除 N 个备份文件」，`recovery-cleared.png` |

设计要点：

- **路径 1 为什么要多发一个 `RIGHT`**：应用只在 `render()` 里 `poll_lsp → poll_backup`
  （`crates/mynova-app/src/gui.rs`），闲置时不重绘；SendKeys 后的那次重绘如果距上次
  poll 不足 2 秒，备份计时器就不会执行。`RIGHT` 不修改文本，只再触发一次重绘。
- **路径 3 为什么用新实例**：恢复副本的 `is_modified = true`，同一个实例里清空后 2 秒
  又被自动备份写回；新实例打开未修改的 crash.py，清空后目录保持为空。
- **前台安全**：SendKeys 前用 `GetForegroundWindow` 校验目标窗口；`e2e` 自身在每步
  按键/截图前也 `ensure_foreground`，不匹配就非 0 退出，避免按键落进别的应用。
- **共享桌面**：脚本先拿 `%TEMP%\mynova-desktop-e2e.lock`（与 `cases.ps1` 同一路径/
  协议，见上文「桌面互斥锁」，两侧已双向兼容；`>10 分钟`视为陈旧锁），每条路径最多
  重试 3 次。2026-12-05 实测：与另一条 E2E 并发时，对方的 `toggle` 键入会落进本用例
  窗口，备份内容被污染成 74 字符（首字符 `T`）；加锁串行后一次通过。
- **大小写**：宿主 CapsLock=ON 时，SendKeys/SendInput 到 winit 的 `logical_key` 是
  `Character("X")` 而不是 `"x"`（`mods=0`）。所以路径 1 的首字符接受 `x`/`X`；
  命令面板查询内部 `to_lowercase()`，`clear backups` 不受影响。
- 只写 `tools/e2e/` 与 `docs/e2e/`，不修改 `crates/`，不提交 git。

运行（退出码：3/3 通过为 0，否则 1）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\recovery.ps1
# 可选：-MaxAttempts 3 -LockTimeoutSeconds 120 -KeepTemp -NoLock
```

产物都在 `docs/e2e/`：`recovery-{prompt,restore,copy,cleared}.png`、同名 `.log`
（e2e 的 `center_nonwhite`/退出码）、`recovery-app-N.{stdout,stderr}.log`
（含「发现 N 个崩溃备份」）、`recovery-summary.log`。临时目录跑完即删。

### recovery.ps1 本次运行结果（2026-12-05 02:20–02:21，退出码 0）

| 路径 | 结果 | 证据 |
|---|---|---|
| 1 自动备份 | PASS | `59e4d69857ac819a.bak` 68 B，内容 = `x/X` + 原文，`.meta.json` 1 个；强杀 pid 模拟崩溃 |
| 2 恢复最近 | PASS | 标题 `* crash.py (恢复副本) - MyNova 编辑器`；`recovery-prompt.png` 140,177 B（模态「发现 1 个未保存备份」）、`recovery-restore.png` 143,346 B、`recovery-copy.png` 142,191 B |
| 3 清空备份 | PASS | 清空前 4 个文件（路径 2 的恢复副本又自动写了 1 份）→ 0；状态栏「已删除 4 个备份文件」；`recovery-cleared.png` 125,763 B |

截图均为 1900×1000。
