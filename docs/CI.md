# CI 说明（MyNova）

## 工作流

`.github/workflows/ci.yml` 有两个 job：

| job | 内容 | 失败是否阻断 |
|---|---|---|
| `test`（ubuntu + windows） | `cargo build --workspace`、`cargo test --workspace` | 是 |
| `e2e-windows` | 构建 app + `tools/e2e`、文档计数门禁、全量 GUI E2E、生成 `RESULTS.md`、上传 artifact | 是 |

`e2e-windows` 里还有一步 **文档计数一致性**：

```powershell
pwsh -File tools/docs_check.ps1 -SkipTests -FailOnChange
```

它会校验 E2E 用例数、脚本 BOM/语法；计数漂移（比如新增用例但没更新 docs/e2e 标题）会让 CI 失败。

## 本地等价检查（提交前）

```powershell
# 1) 秒级静态预检：YAML/BOM/E2E 日志路径/文档计数
pwsh -File tools/docs_check.ps1 -SkipTests -FailOnChange
pwsh -File tools/ci_check.ps1

# 2) 完整预检（含构建与测试；本机 mynova-mcp.exe 被占用时用 check + app build）
pwsh -File tools/ci_check.ps1 -RunBuild -RunTests

# 3) GUI E2E：日常用 -Fast（10 条/约 2 分钟）；全量需 -Full（干净桌面/CI）
pwsh -File tools/e2e/cases.ps1 -Fast
pwsh -File tools/e2e/cases.ps1 -Full
```

opt-in 用例（需要额外环境）：

```powershell
pwsh -File tools/e2e/cases.ps1 -Only debug-real        # 真实 debugpy launch
pwsh -File tools/e2e/cases.ps1 -Only debugattachreal   # 真实 debugpy attach（debugpy 已装）
pwsh -File tools/e2e/cases.ps1 -Only ssh,sshread       # 需要 python asyncssh
```

## artifact

`e2e-windows` 上传 `docs/e2e/*.png`、`*.log`、`RESULTS.md`；失败时先看 `RESULTS.md` 和对应
`<case>.app.log`。

## 远端首次运行

当前开发机没有 git remote / `gh`，GitHub Actions **尚未实际跑过**。配好 remote 后：

1. `git push` 触发，或网页 Actions → Run workflow（已加 `workflow_dispatch`）。
2. 观察 `e2e-windows` 的桌面稳定性（hosted runner 与本地桌面行为可能不同）。
3. 失败时按 artifact 里的 `RESULTS.md` / app log 定位；若只是 runner 桌面问题，优先把
   `e2e-windows` 降级为 `continue-on-error` 并在文档标注，而不是删用例。

## 一键首跑助手

```powershell
# 只做预检并告诉我还缺什么（没有 remote 时退出码 2）
pwsh -File tools/ci_first_run.ps1

# 有 remote 后：推送当前分支并触发 workflow
pwsh -File tools/ci_first_run.ps1 -Push

# 推送 + 触发 + 等待结果
pwsh -File tools/ci_first_run.ps1 -Push -Watch
```

退出码：0 = 就绪/已触发；1 = 本地预检失败；2 = 没有 git remote。

脚本做的事：`docs_check -SkipTests -FailOnChange` → `ci_check` → 检查 remote →（可选）push →
（有 `gh` 时）`gh workflow run ci.yml`。没有 `gh` 会直接给出网页操作提示。
## 首次远端运行（2026-12-06）

- 仓库：<https://github.com/hhmdir123456789/MyNova>（首次推送 `937739d`）。
- **test (ubuntu-latest)**：✅ success（构建 + 全部测试，2.5 分钟）。
- **test (windows-latest)**：✅ success（3.8 分钟）。
- **e2e-windows**：build/docs gate 通过；`运行全量 E2E` 在 **40 分钟 job timeout** 被取消
  （实际跑了 36.7 分钟，artifact 已上传）。判断是 hosted runner 上 54 条 GUI 用例太慢，
  已把 `timeout-minutes` 从 40 提到 **90**（提交 `6278ff6`），待推送后重跑。
- 首次 push 同时触发 push run 与 workflow_dispatch run，`concurrency` 取消了后者；
  后续只保留 push/单次 dispatch 即可。
## 2026-12-07 更新：CI 只跑 Fast smoke

- hosted Windows runner 上全量 GUI E2E 太慢（55 条约 56 分钟）且对前台焦点敏感，
  多次失败。CI 现在默认 **`-Fast`**（10 条），并跳过三条焦点敏感用例：
  `MYNOVA_E2E_SKIP=menu,settings,terminal`（`ci.yml` 已配）。
- 全量仍可用手动触发：Actions → Run workflow → `full: true`（55 条）。
- 本地默认 Fast；全量 `-Full` 只在干净桌面跑。
- 测试矩阵（ubuntu/windows）一直全绿；失败集中在 e2e-windows 的桌面输入。
## 2026-12-07 最终 CI 策略

- `test (ubuntu/windows)` 是**阻断门禁**（构建 + 259 测试）。
- `e2e-windows` 改为 **advisory**：`continue-on-error: true`。hosted runner 没有可靠前台，
  `SetForegroundWindow` 常被系统拒绝，导致每条 run 随机若干用例失败（实测 startup/find/
  menu/settings 都会轮换失败，本地同样用例全过）。
- E2E job 仍跑 Fast（10 条，跳过 menu/settings/terminal）并上传 artifact，只作参考；
  **全量 GUI E2E 以本地 `cases.ps1 -Full`（干净桌面）为准**。
- 全量手动触发：Actions → Run workflow → `full: true`。
**首次绿色 run**：<https://github.com/hhmdir123456789/MyNova/actions/runs/47679774760>
（`test ubuntu/windows` 通过；`e2e-windows` 仍 advisory 失败/通过都不阻断）。