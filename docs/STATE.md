# MyNova 交接状态（2026-12-05）

> 新会话开场读这一页，直接从「下一步」执行；不要重新盘点代码。

## 构建 / 验证命令

```powershell
cd C:\Users\86545\PycharmProjects\pythonProject3\venv\MyNova
cargo check -p mynova-app                 # 快回路（~1s）
cargo test --workspace                    # 195 passed 基线
cargo build -p mynova-app                 # 注意 mynova-mcp.exe 可能被 DSH MCP 占用
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\cases.ps1        # 6 用例
powershell -NoProfile -ExecutionPolicy Bypass -File tools\e2e\recovery.ps1     # 恢复 3 路径
```

- E2E 工具：`tools/e2e`（独立 workspace，依赖 `tools/e2e-core`）；截图在 `docs/e2e/`。
- 桌面互斥锁：`%TEMP%\mynova-desktop-e2e.lock`；两条 E2E 不要并发。
- 启动打点：`MYNOVA_DEBUG_START=1`，首帧 2034ms，字体阶段 1088ms。
- 平均启动：字体线程 + CJK 热替换已实现（`renderer.rs`）。

## 已完成（有提交）

- 编辑器核心：多光标（含拖拽按列广播）、查找替换、编码/换行、撤销 diff、折叠核心 `python_fold_ranges`。
- UI：菜单/子菜单/禁用态/Alt 助记符、活动栏、右侧 Content 面板+图标栏、clip_right 顶点裁剪、设置面板（键盘+鼠标）。
- Git：`app/src/git.rs` status/diff/commit + 状态栏 `⎇ 分支 ±N` + 提交消息模态。
- 折叠 UI：可见行映射 + 命令/视图菜单“折叠/展开当前块”，实机截图 `docs/e2e/folding.png`。
- MCP：白名单、审计 `.mynova/audit.log`、`MYNOVA_MCP_READONLY=1`、task_run 显式授权、超时。
- E2E：6 类冒烟 + 恢复 3 路径 + 白帧像素判定 + DPI + 前台校验 + 锁。
- 测试：195 passed，0 warnings。

## 下一步（按顺序，别扩展）

1. `tools/e2e/cases.ps1` 增加 `-File`/fixture 参数：
   - 新增 `tools/e2e/fixtures/fold.py`（两个 def）；
   - 用例 `folding`：ALT+V → 7×DOWN → ENTER，截图应行号 1→5。
2. Git 提交 E2E 用临时仓库（`git init` 的 temp dir），禁止对真实仓库执行；断言新 commit 存在、状态栏刷新。
3. 多光标 E2E：Alt+点击（CLI `--click` 带修饰键需扩展）或键盘“添加光标向下”命令 + 输入，断言两行同改、一步撤销。
4. P0-02 真正 scissor：把正文与覆盖层拆成两个 draw call（`renderer.rs` 顶点分桶），或接受当前顶点裁剪并记录为已验收（需明确决策）。
5. 收口：`cargo test --workspace`、6+3 E2E、提交一次；更新 README/HACKING 测试数（195）与折叠/ Git 功能。

## 已知坑

- `Add-Type` PowerShell 嵌套类型/多行替换不可靠：改文件用 edit 工具，改后 grep 验证。
- E2E 白帧阈值 0.005 过低（曾把半帧判过）；新用例建议 ≥0.2 或增加画面断言。
- `cargo build --workspace` 会因 `mynova-mcp.exe` 被占用失败；用 `-p mynova-app`。
- README 基线已同步为 185/195 之间会变化，收口时统一。
