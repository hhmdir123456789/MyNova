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