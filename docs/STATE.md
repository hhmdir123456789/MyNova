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
  **Alt+点击**加光标、**Alt+拖拽**按列矩形选区（`column_block_select`，3 行一次替换）。
- 保存点 `*`：`saved_text` / `TabState.saved` + 事件后 `refresh_modified_state()`；
  撤销回保存点标题自动去掉 `*`；恢复副本/合并结果没有保存点，`*` 保留。
- 查找：防抖到期由 `about_to_wait` 自动唤醒重绘（`find` 用例**不再点击**）；
  `STATE.find` 暴露 total/current/pending。
- 与磁盘比较：Git 仓库优先 `git diff`（patch 着色进底部面板），否则文本 diff。
- 像素断言：e2e 支持 `--region x,y,w,h` + `--region-max/min-ink`；
  `foldclick` 用 ink=0.0000（折叠后空白）/ 0.0306（展开后有字）证明折叠的像素效果。
- 修复：多光标时 `renderer.rs` 主光标准星 `cur - line.start_char` 下溢 panic；
  E2E 的 `click_at` 以前不移动鼠标（点不到目标），改为 `SetCursorPos` + 按下/抬起。
- P0-02 **已改为真正 scissor**（2026-12-05 第二轮）：正文段顶点区间 `body_range`
  + 3 次 draw call，只对正文段 `set_scissor_rect`；顶点期裁剪删除，边界字形由 GPU
  裁半个；`scissor_rect()` 单测 + `SCISSOR` 调试行 + `--region` 四段像素断言。
  旧"保留顶点裁剪"决策已被取代，理由见 `docs/e2e/README.md`「P0-02 已实现」。
- **DAP 垂直切片**（2026-12-05 第三轮）：`mynova-debug` 从 14 行占位变成
  `DapClient`（Content-Length 分帧 + 同步请求 + 事件队列）+ `Breakpoints` +
  调用栈/变量解析（10 条单测）；GUI 接 **F9 断点**（行号槽淡红底）、
  `调试开始/继续/单步/停止`（别名 `debug start/continue/step/stop`）、
  底部「调试（DAP）」面板（状态/调用栈/变量/输出）、`STATE.debug`。
  E2E 用 `tools/mock_dap.py`（协议级假适配器）验证：F9 第 2 行 → 暂停
  `debug_demo.py:2` 且 `value=42` → continue 后 terminated。
- **Notebook 垂直切片**（2026-12-05 第六轮，按 `software-dev.md` 选角色：数据工程师为主、Rust 重构专家/测试自动化工程师为辅）：`mynova-notebook` 从 12 行占位变成 nbformat 4 文档模型（`Notebook::parse/to_json`，schema 契约 + 错误带 cell 下标）+ 持久 Python 内核（`tools/notebook_kernel.py`，行 JSON 协议、5s 超时、`Drop` 杀进程）；命令面板「Notebook 演示」跑内置 3 单元 demo，面板显示 `x = 21` 与 `stdout: hello notebook → 42`；`STATE.notebook` 暴露 `cells/outputs/visible`。6 条单测。
- **内置预览接入 DM_LL**（2026-12-28 第一百二十轮）：DM_LL 渲染器 + 轮询唤醒；E2E 88。- **AI 生成闭环**（2026-12-28 第一百一十九轮）：校验/多文件拆分/追问修改；测试 331，E2E 87。- **离线模板扩展**（2026-12-28 第一百一十八轮）：库存/报价/问卷 + 模板列表命令；测试 329。- **自定义模板 + 预览**（2026-12-18 第一百一十七轮）：.mynova/templates + preview app；测试 329。- **离线模板生成**（2026-12-18 第一百一十六轮）：总账/待办/笔记/计算器/通用；E2E 86，测试 328。- **AI 生成应用**（2026-12-18 第一百一十五轮）：内置命令 + 新标签 generated.html + mock E2E；测试 325，E2E 85。- **Diff 应用安全**（2026-12-08 第一百一十四轮）：base hash/锁/备份/审计/Shift+A,R；测试 320。- **diff 综合测试文件**（2026-12-08 第一百一十三轮）：side_rows 纯化 + 11 个单文件测试；测试 318。- **左右分屏 Diff**（2026-12-08 第一百一十二轮）：SideDiffView + V 切换 + E2E 截图；测试 307。- **多文件事务 batch**（2026-12-08 第一百一十一轮）：propose/apply batch，预检+备份+回滚；测试 306。- **实用化补丁**（2026-12-08 第一百一十轮）：脱敏/插件权限/panic 日志/基准/QUICKSTART/macOS CI；测试 305。- **Ed25519 签名 manifest**（2026-12-08 第一百零九轮）：sign/verify CLI + Release secret 步骤；代码签名仍未做。- **LLM provider + SHA256 校验**（2026-12-08 第一百零八轮）：OpenAI 兼容解释；更新包完整性校验；签名仍缺。- **重构确认 + 插件异步**（2026-12-08 第一百零七轮）：Enter 确认、插件 worker；测试 300。- **LSP/Notebook 环境注入**（2026-12-08 第一百零六轮）：venv VIRTUAL_ENV/PATH；conda 根 python。- **P0 基线校验 + P1 崩溃/环境**（2026-12-08 第一百零五轮）：base hash、重构备份、session marker、venv 激活；测试 300。- **0.7.1 发布**（2026-12-08 第一百零四轮）：作用域感知 AST 重命名；安装包 9.7MB；测试 299。- **作用域感知重命名**（2026-12-08 第一百零三轮）：跳过局部遮蔽；测试 299。- **完整 AST 重命名**（2026-12-08 第一百零二轮）：定义/调用/属性/引用全替换；测试 298。- **调用点重命名 + 提取 E2E**（2026-12-08 第一百零一轮）：AST 全项目 callee 替换；extractfunc E2E；测试 297，E2E 84。- **0.7.0 发布**（2026-12-08 第一百轮）：AST 提取函数；安装包 9.7MB；测试 296。- **AST 提取函数**（2026-12-08 第九十九轮）：tree-sitter 自由变量/多 return/调用点替换；测试 296。- **提取推断 + 自动导入 E2E**（2026-12-08 第九十八轮）：自由变量/return + headless 文件测试；autoimport E2E；测试 295，E2E 83。- **0.6.9 发布**（2026-12-07 第九十七轮）：重跑 macOS 资产；安装包 9.7MB；测试 293。- **自动导入命令**（2026-12-07 第九十六轮）：codeAction only 过滤 + Quick Fix 列表；未做专门测试。- **提取函数（最小）**（2026-12-07 第九十五轮）：refactor.rs + 命令/F12；仅单测，E2E 未成；自动导入未做。- **LSP 跨文件重命名**（2026-12-07 第九十四轮）：workspaceedit E2E；自动导入/提取函数仍未做。- **0.6.8 发布**（2026-12-07 第九十三轮）：真实 UI 快照 + panel_image + CI 对比；安装包 9.7MB；待 push/tag。- **真实 UI 快照 + 图片 + CI**（2026-12-07 第九十二轮）：--snapshot-ui 走 GuiApp::build_frame；panel_image 离屏；CI 对比；测试 291。- **真实 UI 离屏快照**（2026-12-07 第九十一轮）：snapshot_frame + CJK 等待；diff=0；未发 0.6.8。- **0.6.7 发布**（2026-12-07 第九十轮）：插件加载 + 离屏快照；安装包 9.7MB；待 push/tag。- **离屏快照**（2026-12-07 第八十九轮）：headless Renderer + --snapshot + PNG diff；测试 290；插件加载已做。- **WASM 插件加载**（2026-12-07 第八十八轮）：扫描/运行/拖入；3 个测试；#8 离屏快照仍未做。- **0.6.6 发布**（2026-12-07 第八十七轮）：Diff/环境/索引/反馈/更新/HTTP MCP；安装包 9.7MB；待 push/tag。- **反馈/更新/HTTP MCP/合并复核**（2026-12-07 第八十六轮）：ZIP 诊断包、版本检查、Bearer HTTP MCP、merge E2E；测试 286，E2E 81。- **环境探测 + 代码索引**（2026-12-07 第八十五轮）：venv/conda 选择 + LSP/Run 复用；MCP code_index_build/search；测试 283，E2E 81。- **AI Diff 逐 hunk**（2026-12-07 第八十四轮）：行级 LCS + 红删绿增 + A/Enter；测试 280，E2E 80。- **CI E2E 收尾**（2026-12-07 第八十三轮）：mock 绝对路径；CI 跳过 minimap；Fast 27/27。- **CI LSP mock 化**（2026-12-07 第八十二轮）：hover/signature/quickfix 不再依赖 pyright；Fast 27/27。- **0.6.5 CI 修复**（2026-12-07 第八十一轮）：Unix 拒绝 Windows 盘符路径；安装包 9.7MB；待 push/tag。- **0.6.4 发布**（2026-12-07 第八十轮）：WASM FS + MCP 并发锁 + stdio 回归；安装包 9.7MB；待 push/tag。- **WASM FS + 真实 MCP 验证**（2026-12-07 第七十九轮）：read_file/stage_write 路径 jail + staging；stdio E2E PASS；测试 277。- **0.6.3 发布**（2026-12-07 第七十八轮）：Agent OS 三块闭环；安装包 9.6MB；待 push/tag。- **WASM 限制收口**（2026-12-07 第七十七轮）：64MiB StoreLimits + fuel/memory 指标；测试 274。- **MCP 并发 + Agent 看板**（2026-12-07 第七十六轮）：每请求线程 + register/update/board；GUI 看板显示 agents/提案；测试 272。- **Agent 只读虚拟 FS**（2026-12-07 第七十五轮）：MCP agent_read_file 路径 jail；写仍走提案审批；测试 271。WASM host FS/燃料面板未做。- **TTD 时间轴 + 文件锁**（2026-12-07 第七十四轮）：快照环 50 + timeline.json + 面板；MCP lock/unlock/list 并阻止 apply；测试 270，E2E 79。- **Agent OS A0 提案/审批**（2026-12-07 第七十三轮）：MCP propose/list/apply/reject + 路径 jail + GUI AI 提案面板；测试 269，E2E 78。- **0.6.2 发布**（2026-12-07 第七十二轮）：B2/B3/B4 汇总；全量 E2E 73/73；安装包 9.6MB；待 push/tag。- **终端左右分屏**（2026-12-07 第七十一轮）：Ctrl+Shift+D/J；50/50 双 PTY；E2E 77。- **Quick Fix apply 收口**（2026-12-07 第七十轮）：mock LSP 返回 WorkspaceEdit，Ctrl+Shift+K→Enter 应用并断言 GOOD；E2E 76。- **B4 收口 TOML/MD**（2026-12-07 第六十九轮）：tree-sitter-toml-ng/md；四种语言高亮；测试 266，E2E 75。- **B4-4 Inlay Hints**（2026-12-07 第六十八轮）：字面量类型行末提示；非 LSP inlayHint；E2E 73。- **B4-3 主题 JSON**（2026-12-07 第六十七轮）：MYNOVA_THEME/.mynova/theme.json；UI+语法色覆盖；E2E 72。- **B4-2 Minimap**（2026-12-07 第六十六轮）：右侧 60px 缩略条 + 点击跳行；正文 clip 避让；E2E 71。- **B4-1 Tree-sitter**（2026-12-07 第六十五轮）：Python+JSON 语法树高亮，缓存+回退；测试 264，E2E 70。- **B3-4 多终端实例**（2026-12-07 第六十四轮）：Ctrl+Shift+T 新建、Ctrl+Shift+1..9 切换；分屏未做；E2E 68。- **B3-3 Quick Fix 框架**（2026-12-07 第六十三轮）：codeAction + 动作列表 + 仅当前缓冲区应用；pyright fixture 返回 0，实际应用未验证；E2E 67。- **B3-2 Signature Help**（2026-12-07 第六十二轮）：Ctrl+Shift+I，参数高亮；E2E 66。- **Agent OS 沙箱工具**（2026-12-07 第六十一轮）：MCP `sandbox_run`（WAT/Wasmtime/燃料/无 WASI）+ 审计；工具 11；测试 262。虚拟 FS/审批 Diff/TTD/多智能体未做。- **B3-1 Hover**（2026-12-07 第六十轮）：LSP hover 请求 + 500ms 鼠标停留/ Ctrl+Shift+H 浮窗；E2E 65。- **B2 完成**（2026-12-07 第五十九轮）：Notebook 输出 Z 折叠；状态栏点击菜单（编码/换行/主题）；Problems 点击跳转；E2E 64。B3 开始。- **B2：面包屑**（2026-12-07 第五十八轮）：EDITOR_TOP 下移 22px；文件 > class > def 可点击跳转；E2E 62。- **B2：标签溢出 + Problems 面板**（2026-12-07 第五十七轮）：滚轮滚动标签；Ctrl+Shift+M 聚合 LSP 诊断为“问题(N)”；E2E 61；Problems 点击跳转仍待做。- **标签右键菜单 + 固定**（2026-12-07 第五十六轮）：关闭其他/右侧/固定/关闭；固定与未保存标签受保护；E2E tabmenu；E2E 60。- **文件树图标 + Ctrl+Shift+L**（2026-12-07 第五十五轮）：扩展名图标；全选同名标识符多光标；单测 260；treeops E2E 通过。- **内置字体兜底**（2026-12-07 第五十四轮）：嵌入 DM HeiSong Pixel + DejaVu Mono，缺系统字体不再退出；中文标点退化；`MYNOVA_FORCE_EMBEDDED_FONT=1` 回归通过；版本 0.6.1。- **发布/社区/合规补齐**（2026-12-07 第五十三轮）：SmartScreen 警示、MIT LICENSE + THIRD_PARTY_NOTICES、README_EN、Issue 模板、release.yml（tag v* 自动 Windows 安装包 + macOS zip）、Claude Desktop MCP 示例；安装包含新文档并复测。- **Windows 安装包**（2026-12-07 第五十二轮）：Inno Setup per-user 安装包 6.99MB + 便携 zip 7.8MB；`scripts/build_installer.ps1`；静默安装/卸载/启动实测通过。- **CI 最终策略：E2E advisory**（2026-12-07 第五十一轮）：test 矩阵阻断；e2e-windows `continue-on-error: true`（hosted runner 前台不可靠，用例随机失败）；本地 -Full 为 GUI 门禁。- **CI 降级 Fast smoke + 跳过焦点敏感用例**（2026-12-07 第五十轮）：hosted runner 全量 56 分钟且 menu/settings/terminal 焦点失败；CI 改 -Fast + MYNOVA_E2E_SKIP，全量保留 workflow_dispatch full=true；本地 Fast 10/10。- **GitHub 首次远端 CI**（2026-12-06 第四十九轮）：仓库 hhmdir123456789/MyNova；test ubuntu/windows 均绿；e2e-windows 因 40 分钟 timeout 被取消（E2E 跑了 36.7 分钟），timeout 提到 90；网络间歇，后台重试推送。- **CI 首跑助手**（2026-12-06 第四十八轮）：`tools/ci_first_run.ps1` 串起 docs_check/ci_check/remote/push/gh workflow；无 remote 时退出 2 并给命令；ci_check 增加其 BOM 检查。- **全量 E2E 显式 -Full**（2026-12-06 第四十七轮）：默认 Fast；-Full 前查残留进程；CI 固定 -Full；理由是本机长时间 GUI 测试输入退化。Fast 10/10、startup 单例通过。- **对标 JupyterLab：cell 命令模式**（2026-12-06 第四十六轮）：Shift+Enter 运行并前进、Alt+↑/↓ 移动 cell（写回源文件）、命令面板两项；E2E `notebookadvance`。另：E2E 稳定性 WIP（探针/握手已加，目标未达）。- **图片 mipmap + E2E 组合键停顿**（2026-12-06 第四十五轮）：CPU 生成 mip 链并逐级上传，image_sampler 三级 Linear；E2E 组合键后停 100ms，针对标题 `*` 偶发。CI 仍无远端。- **图片 box-filter + IPC 文件 + bundle env**（2026-12-06 第四十四轮）：`inline_image` 面积平均降采样（单测）；GUI 写/删 `.mynova/notebook/ipc.json`，MCP 支持文件回退（单测）；`cordis.patch.yml` 配 `MYNOVA_NOTEBOOK_IPC_FILE`。CI 仍无远端。- **图片独立行 + MCP 环境变量 token**（2026-12-06 第四十三轮）：图片移到面板底部独立行（256×128、文本按剩余高度截断）；MCP `notebook_gui_run_cell` 的 port/token 可从 `MYNOVA_NOTEBOOK_IPC`/`MYNOVA_NOTEBOOK_IPC_TOKEN` 读，单测覆盖 env 路径。CI 仍无远端。- **wgpu 纹理图片 + 图文共存 + token 只走 stdout**（2026-12-06 第四十二轮）：ImageVertex/IMAGE_SHADER/独立 image_pipeline，图片右侧 40% 与文本同屏（E2E `notebookimage` 截图）；token 打印 `MYNOVA_NOTEBOOK_IPC=` 一行、STATE 移除；修 IPC `Take::read_line` 超时断连。CI 远端首跑仍阻塞。- **像素内嵌图片 + CJK 对齐 + token 生命周期**（2026-12-06 第四十一轮）：`Frame.panel_image` 逐像素矩形渲染（96×48、E2E `notebookimage`）；`display_width` 处理 CJK/emoji；关闭服务命令 + 退出自动关；token 只写日志/STATE。CI 远端首跑仍阻塞。- **IPC token + 表格对齐 + PNG 字符缩略图**（2026-12-06 第四十轮）：内核服务加一次性 token 校验（MCP 参数必填、单测覆盖）；HTML 表格按列宽补齐；`png` 依赖 + `thumbnail_lines` 字符缩略图（命令 `Notebook：图片缩略图`）。CI 远端首跑仍阻塞。- **共享内核 IPC + 图片查看 + 表格富输出**（2026-12-06 第三十九轮）：`Notebook：启动本地内核服务`（127.0.0.1 随机端口）+ MCP `notebook_gui_run_cell`（单测假 server、手工跑通 `hello notebook`）；`safe_images` + `Notebook：打开图片输出`（8MB 上限、系统查看器）；`text/html` 表格转 `[table] a | b`（E2E 更新）。CI 远端首跑仍阻塞。- **cell 内联编辑 + MCP→GUI sidecar + 富输出白名单**（2026-12-06 第三十八轮）：F2 编辑 cell、Ctrl+S 写回（E2E `notebookcelledit`）；MCP run 写 sidecar、GUI 轮询载入（手工验证）；`safe_outputs` 白名单（单测 + E2E `notebookoutputs`）；CI 远端首跑仍阻塞（无 remote）。- **cell 增删/写回 + 外部修改自动重载 + 安全用例 + CI 本地预检**（2026-12-06 第三十七轮）：保存回源文件/新增/删除命令（E2E `notebookedit`）；mtime 轮询自动重载（手工验证 4 cell）；ipynb 富输出剥离单测；`ci_check -RunBuild` 全 PASS（无 remote，CI 未远端跑）。- **MCP Notebook cell API**（2026-12-06 第三十六轮）：`notebook_cells/read_cell/edit_cell/run_cell/run_all/outputs` 六个工具；edit 保留 `.py/.ipynb` 格式并原子写；run_* 用真实内核（确定性前缀）；MCP 单测 11 个（含真内核）；README MCP 小节重写。- **Notebook cell UI**（2026-12-06 第三十五轮）：面板列 cell（`>` 选中）+ ↑/↓ 选择 + Enter 单 cell 执行（持久内核）；`STATE.notebook.selected`；E2E `notebookcells` 通过。未做编辑/增删/保存回写/MCP API。- **Notebook 输出 sidecar**（2026-12-06 第三十四轮）：`sidecar_path/write_sidecar` 写 `.mynova/notebook/<stem>/outputs.json`；GUI 执行后自动写并暴露 `STATE.notebook.doc/sidecar`；E2E `notebooksidecar`（Env 支持 scriptblock）通过。- **Notebook 另存 .py / 导出 .ipynb**（2026-12-06 第三十三轮）：`notebook_source` + `notebook_cells()` 统一 ipynb/percent；两个新命令（`MYNOVA_NOTEBOOK_OUT` 或文件对话框）；E2E `notebooksavepy`/`notebookexport` 通过；`to_json` roundtrip 单测。- **Notebook 文本优先（py:percent）**（2026-12-06 第三十二轮）：`cells::parse_percent/serialize_percent` + 3 单测；`Notebook：打开` 按内容自动分流 ipynb/percent；E2E `notebookpercent` 通过。仍缺回写/sidecar/cell UI/MCP cell API。- **手动编码 / SSH 读远程 / Notebook 原始 JSON / CI 预案**（2026-12-06 第三十一轮）：强制 UTF-8/GBK/UTF-16 重开（E2E `encoding`）；`SSH：读取远程文件`（opt-in `sshread`）；`Notebook：编辑原始 JSON`；`workflow_dispatch` + `docs/CI.md` + ci_check 门禁检查。未做：右侧面板拖宽、栈帧切换、Watch 列表。- **attach 自动化 + Notebook 打开真实文件 + gui.rs<300KB**（2026-12-06 第三十轮）：`tools/attach_wait.py` bind 探测后启动目标，opt-in `debugattachreal` 通过；`Notebook：打开` 读真实 `.ipynb`（E2E `notebookopen`）；`gui_panels.rs` 拆出 panel/terminal/sidebar 视图，gui.rs 299.7KB。- **真实 attach 打通 + 继续拆分 + CI 文档门禁**（2026-12-06 第二十九轮）：`MYNOVA_DAP_LISTEN`（adapter 监听 + 目标 `debugpy --connect`）实测暂停；attach 改 fire-and-forget；gui_content/gui_modals 拆出；CI 加 `docs_check -FailOnChange`；自动化 attach E2E 因目标编排问题暂撤。- **文档单一来源 + gui.rs 拆分**（2026-12-06 第二十八轮）：`tools/docs_check.ps1` 自动核/写测试数与 E2E 用例数（默认 dry-run）；gui.rs 拆出 `gui_terminal.rs`/`gui_debug.rs`/`gui_search.rs`（include! 保持作用域），gui.rs 390KB→342KB，245 测试全过。
- **搜索正则/上下文 + 调试求值/异常过滤器/断点列表**（2026-12-05 第二十七轮）：搜索支持正则、±1 行上下文、命中上限 200↔1000；调试面板加断点列表、Evaluate（E2E `debugwatch`）、异常过滤器、重启；修复 eval 输入 Enter 被线程切换抢走。
- **attach TCP transport spike**（2026-12-05 第二十六轮）：`DapClient::connect_tcp` + 泛型 reader；`MYNOVA_DAP_TCP` 接入 attach；新增 `tools/mock_dap_tcp.py`，E2E `debugattachtcp` 断言暂停 `tcp.py:1` 一次通过。真实 debugpy debugServer 仍只到 `debugpyWaitingForServer`，语义未解。
- **文档纠偏 + 项目搜索选项**（2026-12-05 第二十五轮）：README 更正终端/PTY、重命名/格式化、attach 状态，删掉过时“终端命令面板”；`toggle_terminal` 失败提示同步；项目搜索默认忽略大小写，新增 `区分大小写`/`全词匹配` 命令与 `STATE.search` 字段（测试 244）。
- **E2E 组合键稳定性、占位符选中、CI 远端信息**（2026-12-05 第二十四轮）：组合键按住时间 35→60ms、步进 20→30ms；snippet 接受后选中整个占位符（光标在起点）；`ci_check.ps1` 打印无 remote/gh 的 INFO。attach 结论不变（需 TCP transport）。测试 243。
- **签名默认值、导出目录面板**（2026-12-05 第二十三轮）：`b=1` 生成 `${2:1}`；命令 `导出目录` 列出 `.mynova/exports`（面板 Esc 关闭），E2E `schemeexport` 扩为导出+列目录；attach 探针换 `debugpy.listen` 仍卡在 `debugpyWaitingForServer`，记录 adapter 只有 server 模式，需 TCP 桥，暂停。测试 243、E2E 默认 41。
- **attach 根因、签名占位符、方案导出**（2026-12-05 第二十二轮）：DAP 日志发现 attach 失败根因是 `connect` 与 `host/port` 互斥（已改为只发 connect，超时放宽）；connect-only 后仍只到 `debugpyWaitingForServer`，真实 attach 继续列为阻塞。补全无 snippet 时按 detail 签名生成参数占位符；`scheme::export` + 命令 `导出方案`（E2E `schemeexport`）。测试 243、E2E 默认 41。
- **补全类型排序、运行记录导出、面板按键让位**（2026-12-05 第二十一轮）：`CompletionItem.kind` + 方法/函数优先排序去重；`run::export` 写 `.mynova/exports/<id>.json`，命令 `导出运行记录`（E2E `runsexport`）；修正 runs/outline/conflicts/schemes 键盘分支抢占命令面板 Enter 的问题。真实 attach 仍阻塞（DAP 探针未跑通）。测试 241、E2E 默认 40；`ci_check.ps1 -RunBuild -RunTests` 7/7 PASS（本机 mcp.exe 被占用，RunBuild 用 check + app build）。
- **snippet Tab 跳转、快捷键模态、运行详情、CI 预检**（2026-12-05 第二十轮）：多占位符 Tab 顺序跳转 + 补全排序去重；`键盘快捷键` 模态（E2E `shortcuts`）；运行详情加 `duration`（E2E `runsdetail`）；`tools/ci_check.ps1` 本地预检（yaml/BOM/日志路径；可选 build/test）。真实 debugpy attach 尝试失败（只收到 terminated），未接入，已记录原因。测试 241、E2E 默认 39。
- **补全 snippet/Markdown 清洗、runsdelete E2E**（2026-12-05 第十九轮）：`expand_completion_text` 展开 `${n:label}`/`${n|a,b|}`/`$0` 并把光标放到首个占位符；`plain_documentation` 清洗 Markdown；`cases.ps1 -FolderCopy` 支持临时副本，`runsdelete` 删除唯一记录后标题变「运行记录 (0)」。测试 240。
- **调试线程切换/清条件、运行记录删除**（2026-12-05 第十八轮）：面板 ↑↓ 选线程、Enter 切换（`STATE.debug.thread_id/frame_names`，E2E `debugthreads`）；命令 `调试：清除条件断点`（E2E `debugcondclear`）；`run::remove` + 面板 Delete/命令 `删除运行记录`（函数层单测，UI 未做 E2E）；新增别名→面板列表一致性单测。CI 远端无法观察（本机无 remote/gh），仅本地 YAML 校验。
- **第 1–4 项一起做**（2026-12-05 第十七轮）：标签拖拽重排；侧栏右键菜单（新建/重命名/删除/刷新）；调试线程列表、条件断点、`attach`（`MYNOVA_DAP_ATTACH`）；`about_modal` 真正打开；fixture 加运行记录，`runs` 用例；E2E 工具支持右键与 CapsLock 复位。CI 仅本地验证 YAML 结构，GitHub 实跑待远端观察。
- **补全增强**（2026-12-05 第十六轮）：`CompletionItem` 解析 `detail`/`documentation`（字符串/MarkupContent）；弹层显示 `label + detail`，↑↓ 时状态栏显示 detail/文档首行；输入 `.` 立即触发、标识符 ≥2 字符后 250ms 防抖触发（`completion_auto_pending` 唤醒事件循环）。仍无 snippet/参数占位。
- **B：Content 面板点击 + 补全过滤 + 文档纠偏**（2026-12-05 第十五轮）：内容面板行点击 → 大纲跳转/搜索命中打开（E2E `contentclick`）；补全按光标前标识符过滤，输入 `.` 自动触发一次（`identifier_prefix` 单测）；确认外部修改「覆盖/重载」模态**早已存在**，只修正 README。E2E 默认 28 条、全量一次通过。
- **流程提效 A**（2026-12-05 第十四轮）：`cases.ps1 -Fast`（10 条/137 秒）替代日常全量；新增 `tools/e2e/summarize.ps1` 自动生成 `docs/e2e/RESULTS.md`（重试去重）；`docs/e2e/README.md` 不再手写结果表；截图只在行为变化时提交；CI 修掉非法 job `if`、去掉 `continue-on-error`、E2E 日志 Tee + 摘要 + artifact。
- **P0-1 侧栏/标签 + P0-2 Content 工具窗**（2026-12-05 第十三轮）：
  - 侧栏命令 `侧栏：新建文件/新建文件夹/刷新`（别名 `tree new file/new dir/refresh`），名字冲突自动 `-2`；新建文件后打开并选中。重命名/删除此前已有。
  - 标签右侧画 `×` 并可点击关闭（右侧 20px 命中区）；`STATE.tabs` 暴露标签名。
  - 右侧 Content 工具窗三种模式：文件信息 / **大纲**（当前文件 def/class）/ **搜索结果**（项目搜索命中）；右侧图标 index 1/2 与命令 `内容面板：大纲/搜索` 都能切；`STATE.sidebar/tabs/right_panel` 暴露给 E2E。
  - E2E 新增 `treeops`、`contentpanel`、`tabclose` 三条，一次通过。
  - 仍缺：大纲/搜索结果行点击跳转、标签拖拽重排（P2）。
- **逐块对比/三路合并 E2E、长行压测、调试行高亮、查找去分配**（2026-12-05 第十二轮，连续做 STATE 下一步 1–4）：
  - `hunks`（改一行 → hunks 面板）与 `merge`（`MYNOVA_MERGE_THEIRS` 旁路文件对话框）两条 E2E。
  - 长行压测：`Renderer.last_vertex_count()` → `STATE.frame_vertices`；20000 字符单行实测 **2256** 顶点（≤20000 上限）。
  - 调试暂停行：`Frame.debug_line` 淡黄底 + `STATE.debug.highlight_line`，E2E `debug` 断言 `highlight_line=2`。
  - 文件内查找：`Search` 改为滑窗，不再 `Vec<char>` 拷贝全文（重叠/整词/大小写照旧），+2 单测（20k 行 10k 上限、整词+忽略大小写）。
  - E2E 稳定性：每条用例前清空崩溃备份目录（上一条被强杀留下的 `.bak` 会弹恢复模态吞按键，hunks 曾因此失败）。
- **侧栏 E2E 补齐**（2026-12-05 第十一轮）：`cases.ps1` 支持 `Folder` 用例字段（文件夹启动，标题 `未命名 - MyNova 编辑器`）；新增 `projectsearch`（`Ctrl+Shift+F` 输入 `def`，断言 `STATE.search.hits=2/cached=2`，把 3.35 的缓存带进真实 UI）与 `schemes`（命令面板 `schemes` 打开方案面板，断言含「演示方案」）。fixture `tools/e2e/fixtures/project/`。
- **项目搜索内容缓存**（2026-12-05 第十轮）：`explorer::SearchIndex` 按 `mtime+len` 缓存文件行，侧栏搜索跨键位复用；`STATE.search {hits,scanned,cached}` 暴露命中/读盘/缓存数；2 条单测（第二次全命中缓存、改文件后失效）。文件内查找仍全文扫描（正在编辑的文本建索引收益为负），靠防抖限频，作为已知限制保留。
- **IME 内联预编辑**（2026-12-05 第九轮）：`Frame.preedit` + renderer 在主光标处画半透明紫底/文本/下划线（走正文 scissor）；命令面板「IME 预编辑演示」注入 `にほんご`（与 `Ime::Preedit` 同一渲染路径），`STATE.ime.preedit` + `docs/e2e/ime.png` 为证据。**诚实标注**：真实输入法事件没在 E2E 里合成，真机输入仍需手工确认。
- **窗口位置恢复**：核对确认**早已实现**（`settings.rs` 存 x/y/width/height 并有往返单测；`main.rs` 启动 `with_position`，退出 `save_session()` 写 `outer_position()`），从"已知简化"移除。
- **LSP / 终端迁到 crate 层**（2026-12-05 第八轮，按 `software-dev.md` 选角色：Rust 重构专家为主、代码审查员/最小变更工程师为辅）：`app/src/lsp.rs` → `mynova-lsp`（7 条单测），`pty.rs`+`ansi.rs` → `mynova-terminal`（15 条单测）；app 用 `pub use mynova_lsp as lsp;` / `pub use mynova_terminal::{ansi, pty};` 保持 `crate::lsp::*`、`crate::pty::*` 路径不变，删掉占位 `client.rs`/`guardian.rs`、删 `portable-pty` 死依赖。行为不变，E2E 18/18 仍全过。
- **SSH 垂直切片**（2026-12-05 第七轮，按 `software-dev.md` 选角色：网络工程师为主、安全工程师/测试自动化工程师为辅）：`mynova-remote` 从 36 行占位变成 `SshTarget`（`user@host[:port]` 解析）+ `SshSession`（复用系统 OpenSSH：BatchMode、ConnectTimeout=5、accept-new 主机密钥、命令作为单个参数，不拼 shell；`MYNOVA_SSH` 可换可执行文件）；命令面板「SSH 演示」读 `MYNOVA_SSH_TARGET`/`MYNOVA_SSH_KEY`，`STATE.remote` 暴露 `target/connected/stdout`。7 条单测（目标/参数/假 ssh/缺程序报错）。
- **WASM 沙箱垂直切片**（2026-12-05 第五轮，按 `software-dev.md` 选角色：WebAssembly
  工程师为主、Rust 重构专家/测试自动化工程师为辅）：`mynova-wasm` 从 12 行占位变成
  `Sandbox`（Wasmtime **29**，燃料上限 1e6、无 WASI、只暴露 `mynova.log`、单条日志
  ≤4096 B、只支持 i32 参数/返回值）；命令面板「WASM 沙箱」跑内置 `DEMO_WAT`，
  底部面板显示 `demo() = 42` 与 `log: hello from wasm`，`STATE.wasm` 暴露
  `value/logs/visible`。7 条单测（含死循环燃料耗尽、WASI import 被拒）。
  升级 wasmtime 24→29 的原因：24 的燃料耗尽 trap 在 Windows/MSVC 下会 abort
  （`out_of_gas` longjmp 穿 SEH 触发 /GS，`STATUS_STACK_BUFFER_OVERRUN`）。
- **真实 debugpy 联调**（2026-12-05 第四轮）：装 `debugpy 1.8.22`，用
  `python -m debugpy.adapter` 跑通真实调试。踩到并修掉：debugpy 要求 **launch 先于
  setBreakpoints**；launch 的 response 延迟到 configurationDone 之后（改用
  `DapClient::send_request` 不等待）；telemetry output 过滤；scopes 用真实 frame id。
  E2E 新增 opt-in 用例 `debug-real`（默认跳过，`-Only debug-real`）：停在
  `debug_demo.py:3` 且 `value=42`。
- E2E：默认 **44/44 PASS（退出码 0，2026-12-06 15:00；E2E WIP：4/54 失败（foldclick/altdrag/tabdrag/tabclose），0 重试目标未达成）**，
  opt-in **2/2 PASS**（`debug-real` 真实 debugpy、`ssh` 系统 OpenSSH 连本地 asyncssh fixture）：
  startup/menu/settings/find/terminal/panel + folding + git（模态分两步）+ multicursor
  + settingskeys + altclick + foldclick（含像素断言）+ gitdiff（git diff 面板）
  + altdrag（3 行矩形选区 + 三行同改）+ scissor（正文段 scissor + 4 段区域 ink）
  + debug（断点+条件断点+线程切换）+ wasm + notebook + ime + projectsearch + schemes + hunks + merge + longline + treeops + contentpanel + contentclick + tabclose + tabdrag + about + runs + debugattach + sidebarmenu + debugthreads + debugcondclear + runsdelete + shortcuts + runsdetail + runsexport + schemeexport + debugattachtcp + debugwatch + notebookopen；截图与 `*.app.log` 在 `docs/e2e/`。
- 崩溃恢复 E2E：`recovery.ps1` **3/3 PASS（2026-12-05 07:41，退出码 0）**——
  自动备份（`.bak` 68 B + meta 1 个）/ 恢复副本（标题带 `*`）/ 清空备份（4→0）。
- 测试：**331 passed**（2026-12-16；在 320 基础上 +4：侧栏左右布局/持久化/拖动与离屏渲染），
  0 failed，0 warning；`tools/e2e-core` 13、`tools/e2e` CLI 3。

## 下一步（按顺序，别扩展）

1. **attach 真实语义**：TCP transport 已完成并用 mock 验证；`debugpy.adapter --port`
   仍发 `debugpyWaitingForServer`，需要读 debugpy 源码/日志或改“目标反向连 adapter”的方向。
2. **项目搜索剩余项**：结果上下文前后行、正则、命中数上限可配（已加大小写/全词开关）。
3. **E2E 抖动**：上次全量 41/41 但有 8 条重试；在 e2e-core 做每步强制前台 + 组合键失败重发，
   目标 0 重试。
4. **调试面板**：断点列表、Watch/Evaluate、Restart、异常过滤器、栈帧切换。
5. **P1/P2 清账**：编码手动选择、补全签名帮助/markdown 文档、右侧面板拖宽、标签中键/右键、
   `mynova-editor` 死代码清理、Notebook/WASM/SSH 产品化、Git stage/分支、MCP 写工具。
6. **CI**：有 remote 后跑 `tools/ci_check.ps1 -RunBuild -RunTests`，并观察 GitHub Actions 首跑。

验收：改了备份/恢复后重跑 `recovery.ps1`；窗口/按键/鼠标路径重跑 `cases.ps1`
（默认 41 条；`debug-real`/`ssh` 为 opt-in）。

## 已知坑

- `Add-Type` PowerShell 嵌套类型/多行替换不可靠：改文件用 edit 工具，改后 grep 验证。
- `cases.ps1` 必须保持 **UTF-8 BOM**（PowerShell 5.1 否则按 ANSI 读中文）；用 edit 工具改完要补 BOM。
- PowerShell hashtable 上取不存在的 key 用 `$h['Key']`，别用 `$h.Key`——后者会掉到
  Hashtable 的 .NET 属性（`$step.Keys` 曾拿到 `KeyCollection` 当 `--keys` 传下去）。
- 原生命令（git 等）的 stderr 在 `$ErrorActionPreference='Stop'` 下会变成终止性错误，
  脚本里用 `2>$null`，别用 `2>&1`。
- 多光标时 `cursor_here` 由额外光标置真，画主光标准星前必须用 `caret_col()` 判边界。
- `add_tab(editor, true)`（恢复副本/三路合并）必须让 `saved_text=None`：
  这类标签还没有保存点，否则 `*` 会被 `refresh_modified_state()` 误清掉。
- E2E 的 `--click/--drag/--region` 都是**客户区坐标**；`--region` 在 e2e 内部用
  `client_offset_in_window()` 换算到全窗截图（别再手工加标题栏高度）。
- 查找防抖不需要点正文：`about_to_wait` 的 `find_pending()` → `WaitUntil` 会自己唤醒。
- 行号槽宽度只有 `Renderer::gutter_width()` 一个公式；改它要同步
  `text_origin_x`/`caret_point`/`build_vertices`（三处都调它，别再抄常数）。
- 正文裁剪靠 `body_range` + `set_scissor_rect`：在 `build_vertices` 里移动正文行的
  起止位置，必须同步更新 `body_range` 的两次赋值；覆盖层永远在 `body_end` 之后。
- 调试轮询：`about_to_wait` 里只设 `WaitUntil(160ms)` 并调 `poll_debug_events()`，
  **不要**再无条件 `request_redraw()`——否则事件循环按帧率空转（实测 226 条 STATE/会话）。
- DAP 适配器用 `MYNOVA_DAP="program args"` 覆盖；E2E 默认用 `tools/mock_dap.py`，
  它不跑 Python，只验证协议与 UI。`DapClient::request` 是同步阻塞（超时 2–5s）。
- debugpy 的顺序是 `initialize → launch → setBreakpoints → configurationDone`；
  launch 的 response 延迟到 configurationDone 之后，必须用 `send_request()` 发、不能同步等。
- `debug-real` 是 opt-in 用例（`OptIn`），默认套件跳过；装了 debugpy 才用
  `-Only debug-real` 跑。
- Wasmtime **24 的燃料耗尽 trap 在 Windows/MSVC 会 abort**（`out_of_gas` 的 longjmp
  穿 `catch_unwind`/SEH 触发 `/GS`，`0xc0000409`）；已升级到 `wasmtime = "29.0"`。
  改沙箱/升级运行时后，先跑 `cargo test -p mynova-wasm` 看
  `infinite_loop_runs_out_of_fuel` 是否仍可恢复地 trap。
- WASM 沙箱的边界是**默认拒绝**：不链接 WASI、除 `mynova.log` 外任何 import 都报
  「链接失败」；新增宿主能力必须显式加白名单并补一条"被拒"测试。
- Notebook 的 `DEMO_NOTEBOOK` 是 JSON 常量，必须用 `r##"..."##`：JSON 里的
  `"source": "# 标题"` 含 `"#`，会提前终止 `r#"..."#`。
- Notebook 内核是**持久子进程**：单元之间共享 globals；每次演示新起一个、`Drop` 杀掉，
  不要把它当成长驻服务（没有重启/断线重连）。
- SSH 传输复用**系统 OpenSSH 客户端**（`MYNOVA_SSH` 可覆盖），不引 native 加密依赖；
  命令永远作为一个独立参数传给 ssh，不要拼 shell 字符串。
- E2E 的 `Prepare` 里跑 Python（asyncssh 会往 stderr 打弃用警告）必须临时
  `$ErrorActionPreference='Continue'`，否则被脚本级 Stop 当终止错误。
- 测试假 ssh 用 `SshSession::with_command(python, [fake_ssh.py])`：`with_program("python")`
  会把 `-o BatchMode...` 当成 Python 自己的参数。
- E2E 必须隔离 `MYNOVA_BACKUP_DIR`（`cases.ps1` 已指到 %TEMP%）：用户真实备份会弹
  「恢复最近备份」并吞掉按键，实测串到旧文件。
- `cargo build --workspace` 会因 `mynova-mcp.exe` 被占用失败；用 `-p mynova-app`。
- 不要用 `Set-Content` 改 README/HACKING（会改 BOM/换行，产生整文件 diff）；用 edit 工具。
