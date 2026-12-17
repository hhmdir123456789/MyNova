# docs/e2e — 五十九条窗口用例的截图证据（55 条默认 + 4 条 opt-in）

由 `tools/e2e/cases.ps1` 生成（最近一次 2026-12-05 12:47–12:55）。脚本只做 **tools/e2e*** 范围内的
自动化，不重新编译主应用，直接使用现有的 `target\debug\mynova-app.exe`。

覆盖 16 类冒烟：`startup` / `menu` / `settings` / `find` / `terminal` / `panel` /
`folding` / `git` / `multicursor` / `settingskeys` / `altclick` / `foldclick` /
`gitdiff` / `altdrag` / `scissor` / `debug` / `wasm` / `notebook` / `ime` / `projectsearch` / `schemes` / `hunks` / `merge` / `longline` / `treeops` / `contentpanel` / `tabclose`；opt-in：`debug-real`（真实 debugpy）、`ssh`（真实 OpenSSH 连本地 fixture）。

## 用例与期望

| 用例 | 启动/按键 | 期望截图 |
|---|---|---|
| `startup` | `mynova-app.exe README.md`，按 `Esc` 关掉「恢复最近备份」提示 | README 正文 + 标签栏 + 菜单栏 + 右侧 Content 面板 |
| `menu` | 关恢复提示 → 命令面板输入 `toggle` 关右侧面板 → `Alt+E` | 右上角出现「编辑」下拉（撤销/重做/…/格式化文档），状态栏「已隐藏右侧面板」 |
| `settings` | `Ctrl+Shift+P` → 输入 `settings` → `Enter` | 居中「设置」模态：主题、保存时格式化、切换主题/格式化保存/关闭 |
| `find` | `Ctrl+F` → `Alt+C`（区分大小写：关）→ 输入 `mynova`（**不点击**） | 顶部查找栏「查找: MYNOVA  1/42」+ 正文黄色命中高亮；`STATE.find.total=42, pending=false` |
| `terminal` | `F6` 聚焦终端 → 输入 `echo e2e` + `Enter` → 等 2s | 底部终端面板（PTY cmd.exe）回显 `ECHO E2E` 和输出 `E2E` |
| `panel` | `Ctrl+Shift+P` → 输入 `toggle right panel` → `Enter` | 右侧面板收起为图标栏，编辑器区域变宽，状态栏「已隐藏右侧面板」 |
| `folding` | 打开 `fixtures/fold.py` → `Alt+V` → 7×`↓` → `Enter`（视图菜单第 8 项「折叠/展开当前块」） | 第 1 个 `def` 折叠为一行：行号 `1,5,6,7,8`（`STATE.gutter`），状态栏「已折叠」 |
| `git` | `%TEMP%` 临时仓库（`git init` + 基线提交 + 1 处未提交改动）→ `Ctrl+Shift+P` → `git commit` → `Enter` → 输入 `e2e commit` → `Enter` | `git log` 出现第 2 个提交且工作区干净；状态栏「已提交：[master …] …」+ `⎇ master`（无 ±N） |
| `multicursor` | 打开 `fixtures/multi.py` → `Ctrl+Shift+P` → `add cursor` → `Enter` → 输入 `X`；第二步 `Ctrl+Z` | `multicursor-typed.png`（两行 `Xaaa`/`Xbbb` + 2 个光标）；`multicursor.png`（一次撤销回到 `aaa`/`bbb`） |
| `settingskeys` | 打开设置模态 → 按 `a`（应被吞掉）→ `↓`+`Enter`（切「保存时格式化」）→ `↓`+`Enter`（关闭） | 4 张截图；无标题 `*`、`modified` 始终 false；`settings.format_on_save` 由 false→true |
| `altclick` | 打开 `fixtures/multi.py` → `Alt`+点击第 3 行行中心 → 输入 `Y` | `altclick.png`（2 个光标，行 0 与行 2）；`altclick-typed.png`（`Yaaa` + `cccY` 两行同改） |
| `foldclick` | 打开 `fixtures/fold.py` → 点第 6 行 `def second` 行号槽的 `-` → 再点同一位置 | `foldclick.png`（行号 1..6，`folded_starts=[6]`，像素区域 ink=0.0000）；`foldclick-open.png`（展开回 1..8，同一区域 ink=0.0306） |
| `gitdiff` | `%TEMP%` 临时仓库（base 已提交 + 1 处未提交改动）→ `Ctrl+Shift+P` → `compare with disk` → `Enter` | 底部面板显示 `git diff` 的 patch（`diff --git` / `---` / `+++` / `@@` / `-print('base')` / `+print('changed')`），状态栏「git diff：+1 -1」 |
| `altdrag` | 打开 `fixtures/multi.py` → `Alt`+拖拽：第 1 行第 1 列 → 第 3 行第 2 列 → 输入 `Z` | `STATE`：`cursors=[0,1,2]` + `extra_selections=2`；输入后 `aZa`/`bZb`/`cZc`（三行同改） |
| `scissor` | 打开 README（右侧 Content 面板可见）；`MYNOVA_DEBUG_RENDER=1` | `SCISSOR body=192..6900 clip=1584/1882 applied=true`；区域 ink：正文 0.2694、面板空白 0.0000、面板文字 0.1124、状态栏 0.3651 |
| `debug` | 打开 `fixtures/debug_demo.py` → `↓` → `F9`（第 2 行断点）→ `Ctrl+Shift+P` → `debug start` → 等 mock 停住 → `debug continue` | `STATE.debug.breakpoints=[2]`；`stopped_at=debug_demo.py:2`、`variables=[value = 42  (int)]`；continue 后 `active=false`；`debug.png` 显示「调试（DAP）」面板 |
| `wasm` | 打开 README → `Ctrl+Shift+P` → `wasm sandbox` → Enter | `STATE.wasm.value=42`、`logs=["hello from wasm"]`、面板可见；`wasm.png` 显示「WASM 沙箱（fuel 上限 · 无 WASI）」 |
| `notebook` | 打开任意文件 → `Ctrl+Shift+P` → `notebook demo` → Enter | `STATE.notebook.cells=3`、`outputs` 含 `42` 与 `hello notebook`、面板可见；`notebook.png` 显示「Notebook（nbformat 4 · Python 内核）」 |
| `ime` | 打开任意文件 → `Ctrl+Shift+P` → `ime demo` → Enter | `STATE.ime.preedit=にほんご`；`ime.png` 里预编辑串画在主光标处（半透明底 + 下划线） |
| `projectsearch` | 打开 `fixtures/project` **文件夹** → `Ctrl+Shift+F` → 输入 `def` | `STATE.search.hits=2`、`cached=2`（第二次查询命中内容缓存）；`projectsearch.png` 侧栏两处命中 |
| `schemes` | 打开 `fixtures/project` 文件夹（含 `.mynova/schemes/demo.json`）→ 命令面板 `schemes` → Enter | `STATE.panel.visible=true` 且 `panel.lines` 含「演示方案」；`schemes.png` 底部面板 |
| `hunks` | 打开文件 → 输入 `Z`（改脏）→ 命令面板 `hunks` → Enter | `STATE.panel.visible=true` 且 `panel.lines` 含 `Zdef`；`hunks.png` 底部 diff 面板 |
| `merge` | 打开文件，`MYNOVA_MERGE_THEIRS` 指 fixture → 命令面板 `merge` → Enter | 合并结果含 `value = 99`（theirs）；`merge.png` |
| `longline` | `Prepare` 生成 20000 字符单行 → 打开 | `STATE.frame_vertices<=20000`（实测 2256）且行数=1；`longline.png` |
| `treeops` | 打开 `fixtures/project` 文件夹 → 命令面板 `tree new file` → Enter | `STATE.sidebar.rows` 出现 `untitled.txt`；`treeops.png` |
| `contentpanel` | 打开 `debug_demo.py` → 命令面板 `content outline` → Enter | `STATE.right_panel.mode=outline`、`lines` 含 `compute`；`contentpanel.png` |
| `contentclick` | 同上，再点击面板第一行（客户区 `1700,90`） | 状态栏「跳到 def compute」，光标到定义处；`contentclick.png` |
| `tabclose` | 打开文件 → 点击标签右侧 `×`（客户区 `166,16`） | `STATE.tabs=[未命名]`；`tabclose.png` |
| `tabdrag` | 打开文件 → Ctrl+N 新标签 → 把第一个标签拖到第二个位置 | `STATE.tabs` 顺序变为 `未命名, debug_demo.py`；`tabdrag.png` |
| `about` | 命令面板 `about` → Enter | `STATE.about=true`（关于模态）；`about.png` |
| `runs` | 打开 `fixtures/project`（含 `.mynova/runs/run-demo.json`）→ 命令面板 `runs` | `STATE.panel.title` 以「运行记录」开头；`runs.png` |
| `runsdelete` | `FolderCopy=project`（临时副本）→ `runs` 面板 → Delete | 标题变「运行记录 (0)」；`runsdelete.png` |
| `shortcuts` | 命令面板 `shortcuts` → Enter | `STATE.shortcuts=true`（快捷键模态）；`shortcuts.png` |
| `runsdetail` | `runs` 面板 → Enter | 详情含 `id: run-demo` 与 `duration:`；`runsdetail.png` |
| `runsexport` | `FolderCopy=project` → `runs` 面板 → 命令面板 `export run` | 状态栏「已导出运行记录」；`runsexport.png` |
| `schemeexport` | `FolderCopy=project` → `schemes` 面板 → `export scheme` → `exports` | 状态栏「已导出方案」+ 导出目录列出 `scheme-demo.json`；`schemeexport.png` |
| `debugcond` | 打开 `debug_demo.py` → 命令面板 `breakpoint condition` → 输入 `x` → Enter | `STATE.debug.conditions["1"]=x`；`debugcond.png` |
| `debugattach` | `MYNOVA_DAP_ATTACH=1` + mock 适配器 → 命令面板 `debug attach` | 暂停在 `:1`、`STATE.debug.active=true`；`debugattach.png` |
| `debugattachtcp` | `MYNOVA_DAP_TCP` 连 `tools/mock_dap_tcp.py` → F9 → `debug attach` | 暂停 `tcp.py:1`；`debugattach-tcp.png` |
| `debugwatch` | F9 → `debug start` → `debug evaluate` 输入 `x` | `STATE.debug.eval_result="x = 42"` + 面板 `●` 断点；`debugwatch.png` |
| `notebookopen` | `MYNOVA_NOTEBOOK=fixtures/demo.ipynb` → 命令面板 `notebook open` | 3 单元、输出 42/hello notebook；`notebookopen.png` |
| `notebookpercent` | `MYNOVA_NOTEBOOK=fixtures/cells.py`（py:percent）→ `notebook open` | 3 单元、输出 42/hello notebook；`notebookpercent.png` |
| `notebooksavepy` | `cells.py` → `notebook open` → `notebook save py`（`MYNOVA_NOTEBOOK_OUT`） | 输出 `.py` 含 `# %%` 与 hello notebook；`notebooksavepy.png` |
| `notebookexport` | `demo.ipynb` → `notebook open` → `notebook export ipynb` | 输出 JSON `nbformat=4`、3 cells；`notebookexport.png` |
| `notebooksidecar` | `demo.ipynb` 临时副本 → `notebook open` | `.mynova/notebook/demo/outputs.json` 含 42/hello notebook；`notebooksidecar.png` |
| `notebookcells` | `cells.py` → `notebook open` → ↓↓ → Enter | 选中第 3 cell、`单元 3/3`；`notebookcells.png` |
| `notebookedit` | 临时副本 → `notebook open` → 删除 2 次 → 新增 1 次 | count=2、selected=1，源文件写回；`notebookedit.png` |
| `notebookcelledit` | 临时副本 → `notebook open` → F2 → Ctrl+A → `99` → Ctrl+S | 源文件含 99、状态「cell 已写回源文件」；`notebookcelledit.png` |
| `notebookoutputs` | `outputs.ipynb` → `notebook open` → `notebook show outputs` | 显示 `rich-42`，JS 输出变 `[omitted]`；`notebookoutputs.png` |
| `notebookimage` | `image.ipynb` → `notebook open` → `notebook inline image` | `STATE.notebook.image=[8,4]`；`notebookimage.png` |
| `notebookadvance` | `cells.py` → `notebook open` → Shift+Enter | 执行单元 1 并 `selected=1`；`notebookadvance.png` |
| `encoding` | 打开 GBK fixture → 命令面板 `encoding utf8` | `STATE.encoding="UTF-8"`、状态栏「已按 UTF-8 重新打开」；`encoding.png` |
| `sshread`（opt-in） | `MYNOVA_SSH_TARGET/KEY/REMOTE` + fixture server → `ssh read` | 标签打开 `remote_demo.py`；`sshread.png` |
| `debugattachreal`（opt-in） | `MYNOVA_DAP_LISTEN=127.0.0.1:5679` + `tools/attach_wait.py` → F9 + `debug attach` | 暂停 `attach_demo.py:1`；`debugattach-real.png` |
| `debugthreads` | 打开 `debug_demo.py` → `debug start` → ↓ 选 Worker → Enter | `STATE.debug.thread_id=2`、帧名 `worker`；`debugthreads.png` |
| `debugcondclear` | 设条件 `x` → 命令面板 `breakpoint clear condition` | 条件清空、断点行保留；`debugcondclear.png` |
| `sidebarmenu` | 文件夹启动 → 右键 `a.py` 行（`60,97`）→ 点「新建文件」 | 侧栏出现 `untitled.txt`；`sidebarmenu.png` |
| `ssh`（opt-in） | 命令面板 `ssh demo`；`Prepare` 起本地 asyncssh fixture（127.0.0.1:2222）并生成 ed25519 私钥，`Cleanup` 收尾 | `STATE.remote.connected=true`、stdout 含 `mynova-ssh-ok`；`ssh.png` 显示 `目标：mynova@127.0.0.1:2222` |
| `debug-real`（opt-in） | 同 `debug`，但 `MYNOVA_DAP="python -m debugpy.adapter"`，断点在第 3 行；需 `pip install debugpy` | 真实 debugpy 停在 `debug_demo.py:3`、`value = 42  (int)`；`debug-real.png` |

`panel` 的按键串在脚本里写成
`ESC,CTRL+SHIFT+P,toggle,SPACE,r,i,g,h,t,SPACE,p,a,n,e,l,ENTER`，原因见下文
「命令面板输入 toggle right panel 的两个坑」。

## 结果摘要（自动生成）

每次运行的逐用例结果在 [`RESULTS.md`](RESULTS.md)：由 `tools/e2e/summarize.ps1` 从日志生成，
**不要手写**（以前每跑一轮重写字节数/ink，纯 churn）。

当前结果：**WIP —— 2026-12-06 16:30 全量尝试时桌面输入退化**（字符丢失、焦点被抢，连 notebook 打开都未执行），未能得到可信全绿；最后全绿是 12:29（7 次重试）。新增 `notebookadvance` 单例与 `notebookcells` 单例均通过。

截图策略：每轮都会重新生成 `docs/e2e/*.png`；**只有功能行为变化时才提交截图**，
纯像素差异不提交（减少 30+ 张/提交的二进制噪音）。
### opt-in：`debug-real`（真实 debugpy，2026-12-05 08:12–08:16）

`powershell -File tools\e2e\cases.ps1 -Only debug-real` 退出码 **0**，1/1 PASS：

| 用例 | PNG | 大小 | 断言 |
|---|---|---|---|
| `debug-real` | `docs/e2e/debug-real{,-breakpoint,-continued}.png` | 141,017 B | 真实 `debugpy.adapter`（1.8.22）：F9 第 3 行 → 暂停 `debug_demo.py:3`、`value=42`（STATE #23）→ `debug continue` 后 terminated（STATE #38） |

默认不跑（`OptIn`）：需要 `pip install debugpy`，且真实调试器启动比 mock 慢（`debug start` 后等 6s）。

### opt-in：`ssh`（系统 OpenSSH 连本地 fixture，2026-12-05 10:08–10:12）

`powershell -File tools\e2e\cases.ps1 -Only ssh` 退出码 **0**，1/1 PASS：

| 用例 | PNG | 大小 | 断言 |
|---|---|---|---|
| `ssh` | `docs/e2e/ssh.png` | 158,346 B | 系统 `ssh` 连 `mynova@127.0.0.1:2222`（asyncssh fixture），`STATE.remote.connected=true`、输出 `mynova-ssh-ok echo mynova-ssh-ok`（STATE #15） |

默认不跑：`Prepare` 会 `pip install asyncssh`（缺才装）、生成临时私钥并起 fixture 服务端；`Cleanup` 杀服务端、删私钥。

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
# 日常：默认只跑 Fast（10 条）
powershell -File tools\e2e\cases.ps1

# 全量（55 条）：干净桌面/CI 用；本地需显式 -Full
powershell -File tools\e2e\cases.ps1 -Full

# 临时用某个文件跑全部用例（手工复现时用）
powershell -File tools\e2e\cases.ps1 -File tools\e2e\fixtures\fold.py

# 只跑某几条（调试时不必等 16 条跑完）
powershell -File tools\e2e\cases.ps1 -Only folding,git,multicursor,settingskeys,altclick,foldclick
```

用例结构（`$cases` 里的 hashtable）新增字段：

| 字段 | 作用 |
|---|---|
| `Fixture` | 打开 `tools/e2e/fixtures/` 下的哪个文件（默认 README.md） |
| `Steps` | 多步：`@{ Keys=…; PostMs=…; Png=… }`，每步单独截图；第一步用标题精确锁窗，后续只按 pid |
| `Click` / `ClickModifiers` | 点击坐标（`"x,y"`）与点击时按住的修饰键（`ALT/CTRL/SHIFT`） |
| `Drag` / `DragModifiers` | 拖拽 `"x1,y1,x2,y2"`（客户区）与修饰键；`e2e` 分 10 步移动鼠标 |
| `Region` / `RegionMaxInk` / `RegionMinInk` | 截图后检查 `"x,y,w,h"`（客户区）的"墨迹比例"（见下节） |
| `Prepare` / `Cleanup` | 用例前后钩子（`git`/`gitdiff` 用它们在 `%TEMP%` 建临时仓库并在跑完删除） |
| `Check` | 接收 `States`（STATE 对象数组）、`Pngs`、`AppLog` 的断言脚本块，失败即抛异常 |
| `AllowModified` | 允许正文被改（跳过标题守卫） |
| `MinNonWhite` | 该用例的白帧比例下限（新用例 0.2） |
| `OptIn` | 默认套件不跑，需 `-Only` 显式指定（例如依赖 `debugpy` 的 `debug-real`） |
| `Env` | 该用例启动应用时的临时环境变量（如 `scissor` 用 `MYNOVA_DEBUG_RENDER=1`），跑完恢复 |

`Click` / `Drag` / `Region` 都可以写成脚本块：`param($ctx)` 里拿 `$ctx.States`，用应用上报的
`STATE.layout`（`top/pad_top/line_h/fold=[左,右]/text_left/char_w`）**现算**坐标，
而不是把行高、行号槽宽度复制进 PowerShell（`altclick`、`foldclick`、`altdrag` 即如此）。

脚本还会把 `MYNOVA_BACKUP_DIR` 指到 `%TEMP%\mynova-e2e-backup-*` 并在结束时删除：
否则用户真实备份里的旧 `.bak` 会在启动时弹「恢复最近备份」，把后续按键吃掉
（实测出现过一次串到旧文件、标题变成 `* multi.py`）。恢复功能由 `recovery.ps1` 专测。

fixture：`fixtures/fold.py`（两个 `def`，第一个占 1–4 行）、`fixtures/multi.py`（`aaa/bbb/ccc`）。

## 像素区域断言 `--region`（2026-12-05 新增）

`e2e` 支持在截图后检查一个矩形区域的"墨迹比例"：

```
--region "x,y,w,h"        # 客户区坐标（内部用 client_offset_in_window 换算到全窗截图）
--region-max-ink 0.005    # 断言"这块基本空白"
--region-min-ink 0.01     # 断言"这块有内容"
```

`region_ink_ratio()` = 1 − 区域内出现次数最多的颜色占比。`foldclick` 用它做真正的
像素验收：折叠后第 7/8 行区域 `ink=0.0000`，展开后同一区域 `ink=0.0306`。
这是 P0-02「深色主题下白帧比例恒为 1.0、没有像素判据」的补强。

## 查找不再需要点正文（2026-12-05 验证）

`about_to_wait` 里 `find_pending()` 会设置 `WaitUntil(160ms)` 并 `request_redraw()`，
`poll_lsp → poll_find` 到点执行搜索，所以 120ms 防抖到期后应用会自己重绘。
`find` 用例删掉了原来的 `--click 700,600`，改由 `STATE.find` 断言
`total=41, pending=false`。旧 README 的「必须点一下正文」已过时。

## `git::diff` 接到 UI（2026-12-05）

「与磁盘比较」在 Git 仓库里优先跑 `git diff`，把 patch（`diff --git` / `---` / `+++` /
`@@` / `+` / `-`）按颜色放进底部面板；非仓库或文件未跟踪时退回内存文本 diff。
`gitdiff` 用例在 `%TEMP%` 临时仓库里断言面板出现 `diff --git` 与 `+print('changed')`。

## Alt+拖拽列选（2026-12-05）

core 的 `column_block_select(anchor_line, anchor_col, target_line, target_col)` 把
矩形选区铺到锚点行与目标行之间的每一行（主光标在锚点行，其余行额外光标 + 选区），
整块编辑走 `apply_multi_ranges`（一步撤销）。`e2e --drag` + `--drag-modifiers ALT`
用 3 行矩形选区验证：`extra_selections=2`，输入 `Z` 后 `aZa`/`bZb`/`cZc`。

## `--click` 以前不移动鼠标（2026-12-05 修复）

`e2e-core::click_at` 原来只发 `MOUSEEVENTF_LEFTDOWN/UP`，`MOUSEINPUT.dx/dy` 在不带
`MOUSEEVENTF_MOVE|ABSOLUTE` 时被系统忽略——点击总是落在**当前物理光标位置**，
而 MyNova 的 `on_mouse_down` 取的是上一条 `CursorMoved` 的坐标（`cursor_pos`）。
结果：`--click 400,112` 在自动化里可能点不到目标，甚至因为 `cursor_pos` 停在 (0,0)
而落在顶栏上被忽略。

修复：`click_at` 先 `SetCursorPos(ClientToScreen(...))` 并等 80ms（让 Windows 生成
`WM_MOUSEMOVE`、应用更新 `cursor_pos`），再发按下/抬起。`find`/`altclick`/`foldclick`
都依赖这条路径；`Alt+点击` 的修饰键在点击前按下、点击后逆序松开。

## P0-02 已实现：正文段 GPU scissor（2026-12-05 第二轮，取代"顶点裁剪"决策）

第一轮曾决定「保留顶点裁剪、不引入 scissor」，理由是当时没有像素判据兜底。
本轮先做像素判据（`--region`），再把裁剪真正移到 GPU：

- `build_vertices()` 记下正文行的顶点区间 `body_range = (body_start, body_end)`；
- `render()` 把同一顶点缓冲拆成 **3 次 draw**：
  1. `0..body_start`：顶栏/菜单/活动栏/侧栏/行号槽底色（全屏 scissor，不裁）；
  2. `body_start..body_end`：正文层，先 `set_scissor_rect(0, 0, clip, height)`，
     画完立刻恢复全屏 scissor；
  3. `body_end..total`：滚动条/底面板/终端/状态栏/模态/菜单/补全（不裁）。
- 顶点期不再裁剪：`push_rect` 直接生成矩形，`push_text` 只跳过 `clip + 32px`
  以外的字形（纯性能优化；边界上的半个字形交给 scissor 裁，这是与旧实现的可视差异）。
- `scissor_rect(clip, width, height)` 是纯函数，单测
  `scissor_rect_clamps_to_target_and_skips_full_width` 锁住"整宽/无效值不设 scissor"。

自动证据（`scissor` 用例，`MYNOVA_DEBUG_RENDER=1`）：

| 证据 | 值 | 说明 |
|---|---|---|
| `SCISSOR body=186..9168 clip=1584/1882 applied=true` | body 非空、clip 在范围内、scissor 已应用 | 做法 |
| 正文列区域 ink | 0.0693 | 正文文字仍在画 |
| 裁剪线右侧面板（空白处）ink | **0.0000** | 正文没有越界覆盖面板 |
| 面板文字区域 ink | 0.1015 | 覆盖层没有被 scissor 误裁 |
| 状态栏区域 ink | 0.3636 | 覆盖层没有被 scissor 误裁 |

回归保护：`menu`/`panel`/`settings` 等 15 条用例全部通过；`clip_right=None` 时
`scissor_rect` 返回 `None`，正文整段照常画（`panel` 用例隐藏右侧面板即走这条路径）。

## DAP 垂直切片与 mock 适配器（2026-12-05）

`mynova-debug` 已从 14 行占位变成可用客户端：

- `DapClient`：`Content-Length` 分帧、同步 `request()`（带超时）+ 事件队列 `poll_event()`；
- `Breakpoints`：按文件保存断点行（F9 切换，GUI 行号槽画淡红底）；
- `DebugFrame` / `format_variable`：把 `stackTrace` / `variables` 响应转成面板文本。

GUI 接线：`F9` 断点、命令面板 `debug start` / `debug continue` / `debug step` / `debug stop`、
底部「调试（DAP）」面板（状态 / 调用栈 / 变量 / 输出）。启动调试时依次发
`initialize → setBreakpoints → launch → configurationDone`，之后每 160ms 轮询事件；
`stopped` 再拉 `stackTrace → scopes → variables`。`STATE.debug` 暴露
`active/status/stopped_at/frames/variables/breakpoints`。

默认适配器是 `python -m debugpy.adapter`（未安装时状态栏报错）；E2E 用 `MYNOVA_DAP`
指向 **`tools/mock_dap.py`**：它不真正调试 Python，只按协议回复
initialize / setBreakpoints / launch / configurationDone → `stopped`，
并提供 stackTrace / scopes / variables（`value=42`），`continue` 时发 `terminated`。
因此这条用例证明的是**协议与 UI 接线**，不是 Python 运行时本身；真实 debugpy 联调列为下一步。

注意：调试轮询走 `about_to_wait` 的 `WaitUntil(160ms)` + 主动 `poll_debug_events()`，
**不能**在 `about_to_wait` 里无条件 `request_redraw`——否则事件循环以帧率空转
（实测一秒刷 40+ 帧 STATE，改用主动 poll 后一次会话只有 45 条）。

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

# 日常（默认）：只跑 Fast 标记的 10 条语义用例（约 2 分钟）
#   pwsh -File tools\e2e\cases.ps1 -Fast
# 默认全量 82 条（本地里程碑 / CI；opt-in 的 debug-real / debugattachreal / ssh / sshread 仍跳过）
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -Full

# 只跑某几条 / 临时换文件
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -Full -Only debug,scissor,gitdiff,altdrag
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -Full -File tools\e2e\fixtures\fold.py

# 确认桌面空闲、不想等锁时：
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1 -Full -NoLock
```

脚本输出 `docs/e2e/{startup,menu,settings,find,terminal,panel,folding,git,gitdiff,settingskeys-*,altclick*,foldclick*,altdrag*,scissor*,debug*,wasm,notebook,ime,projectsearch,schemes,hunks,merge,longline,treeops,contentpanel,contentclick,tabclose,tabdrag,about,runs,debugcond,debugattach,sidebarmenu,debugthreads,debugcondclear,runsdelete,shortcuts,runsdetail,runsexport,schemeexport,debugattachtcp,debugwatch,notebookopen,notebookpercent,notebooksavepy,notebookexport,notebooksidecar,notebookcells,notebookedit,notebookcelledit,notebookoutputs,notebookimage,notebookadvance,debugattachreal,encoding,sshread,ssh}.png`
和 `multicursor-{typed,}.png`，以及同名 `.log`（e2e 的 `center_nonwhite` 与退出码）
和 `<case>.app.log`（应用 stderr，含 `STATE` 行）。退出码：0 = 全部 PASS，
1 = 有用例失败，2 = 没拿到桌面锁（未启动 GUI）。

## 反例验证（确认白帧不会被放过）

用一个纯白 WinForms 窗口作为目标，
`e2e --title e2e-white-frame --max-attempts 2 --min-nonwhite-ratio 0.005`
连续两次得到 `center_nonwhite=0.0000`，退出码 1，报错「连续 2 次截图为白帧」。

## 工具单测

`tools/e2e-core` 13 passed（含 3 条中心比例 + 3 条区域墨迹 + 拖拽解析断言）、`tools/e2e` 的 CLI 测试 3 passed
（新增「坏修饰键在找窗口前就失败」）；`mynova-gpu` 8 passed（模态几何 + scissor 矩形 + 光标列边界 + 折叠标记范围 + 侧栏左右布局 + 右置侧栏离屏渲染）；`mynova-core` 67 passed（含 2 条列块选择）；`mynova-debug` 10 passed（分帧 / 断点 / 调用栈与变量解析）；`mynova-wasm` 7 passed（沙箱燃料/能力/解析）；`mynova-notebook` 6 passed（nbformat 解析/内核执行）；`mynova-remote` 7 passed（SSH 目标/参数/假 ssh）；`mynova-lsp` 7 passed、`mynova-terminal` 15 passed（从 app 迁入）；`mynova-core` 查找改滑窗（+2 测试）；`mynova-app` 新增侧栏新建/刷新、Content 工具窗、标签 ×；`cargo build` 0 warning。全工作区 `cargo test --workspace` → **328 passed / 22 套件**（2026-12-16）。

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

### recovery.ps1 本次运行结果（2026-12-05 07:41，退出码 0）

| 路径 | 结果 | 证据 |
|---|---|---|
| 1 自动备份 | PASS | `600ce6684c42bbef.bak` 68 B，内容 = `x/X` + 原文，`.meta.json` 1 个；强杀 pid 模拟崩溃 |
| 2 恢复最近 | PASS | 标题 `* crash.py (恢复副本) - MyNova 编辑器`；`recovery-prompt.png` 138,484 B（模态「发现 1 个未保存备份」）、`recovery-restore.png` 141,014 B、`recovery-copy.png` 139,957 B |
| 3 清空备份 | PASS | 清空前 4 个文件（路径 2 的恢复副本又自动写了 1 份）→ 0；状态栏「已删除 4 个备份文件」；`recovery-cleared.png` 126,164 B |

截图均为 1900×1000。
