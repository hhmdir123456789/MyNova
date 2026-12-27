# MyNova 5 分钟上手

## 1. 安装 / 启动

```powershell
# 源码运行
cd C:\Users\86545\PycharmProjects\pythonProject3\venv\MyNova
cargo run -p mynova-app

# 或安装包（未签名）
.\dist\MyNova-Setup-0.7.1.exe
```

首次启动会检测项目 Python 环境（`.venv` / `venv` / conda / 系统）。状态栏
`Python (...)` 可点击切换；运行、LSP、Notebook 会使用当前解释器。

## 2. 打开与编辑

- `Ctrl+O` 打开文件 / 打开文件夹；
- `Ctrl+S` 保存，`Ctrl+Shift+S` 另存为；
- `Ctrl+F` 查找，`Ctrl+H` 替换，`Ctrl+G` 跳行；
- `Ctrl+Shift+P` 命令面板，几乎所有功能都在这里；
- `Ctrl+Shift+M` Problems，`Ctrl+Shift+K` Quick Fix。

## 3. LSP

需要 pyright 或 pylsp；也可用 mock 验证协议：

```powershell
$env:MYNOVA_LSP = "python tools/mock_lsp.py"
cargo run -p mynova-app
```

- Hover：鼠标停留或 `Ctrl+Shift+H`
- Signature：`Ctrl+Shift+I`
- Quick Fix：`Ctrl+Shift+K`，Enter 应用
- 重命名：命令面板 `重命名符号`
- 自动导入：命令面板 `自动导入`

## 4. 运行 / 调试 / 终端

- `F5` 运行当前 Python 文件；
- `F9` 断点，F5 启动调试（DAP）；
- `F6` 终端；`Ctrl+Shift+T` 新终端；`Ctrl+Shift+D` 分屏；`Ctrl+Shift+J` 切焦点；
- 调试暂停后 `调试：时间轴` 查看变量快照。

## 5. Agent OS

1. 启动 MCP：

```json
{"command":"C:\\...\\mynova-mcp.exe"}
```

2. 让 Agent 调：
   - `agent_propose_patch`（只进 staging）
   - `agent_list_patches`
   - GUI 命令面板 `Agent 看板`，选中提案按 `D` 看 Diff
   - `A` 接受/拒绝当前 hunk，Enter 落盘

3. 文件锁：`agent_lock_file` / `agent_unlock_file`。

4. 沙箱：`sandbox_run`（燃料/内存受限，无 WASI）；插件放
   `.mynova/plugins/*.wasm`，命令 `插件：扫描` / `插件：运行`。

## 6. 环境变量

| 变量 | 用途 |
|---|---|
| `MYNOVA_PYTHON` | 解释器 |
| `MYNOVA_LSP` / `MYNOVA_DAP` | LSP / DAP 命令 |
| `MYNOVA_THEME` | 主题 JSON |
| `MYNOVA_BACKUP_DIR` | 崩溃备份目录 |
| `MYNOVA_LLM_URL/KEY/MODEL` | 可选 AI 解释 |
| `MYNOVA_MCP_HTTP/TOKEN` | HTTP MCP |

## 7. 常见问题

- **LSP 不可用**：安装 pyright，或设置 `MYNOVA_LSP`；
- **Python 环境不对**：状态栏切换环境；仍不对时设置 `MYNOVA_PYTHON` 绝对路径；
- **AI 解释无响应**：未配置 `MYNOVA_LLM_*`，或网络/curl 不可用；不影响编辑；
- **崩溃恢复**：异常退出后启动会提示恢复备份；备份在 `%APPDATA%\MyNova\backup`；
- **安装包 SmartScreen**：当前未签名，点“更多信息 → 仍要运行”。


## 8. 离线生成应用 / 自定义模板

- 命令面板 `AI：离线生成应用`（`ai offline`）不需要 LLM：
  - 总账/工资/考勤/收支/流水/ledger → 总账管理
  - 待办/todo/清单 → 待办清单
  - 笔记/note → 笔记
  - 计算器/calculator → 计算器
  - 其他 → 通用页面
- 自定义模板：把 `xxx.html` 放到项目 `.mynova/templates/`，文件名分词命中需求即可覆盖内置模板；
  例如 `invoice.html` 对应“做 invoice 发票”。
- 生成后按 `AI：预览生成页面`（`preview app`）写入 `.mynova/preview/` 并用默认浏览器打开；
  不会修改原文件。
- 生成结果仍需人工检查并按 `Ctrl+S` 保存。
## 9. 已知限制

签名/公证、左右分屏 Diff、完整异步化、真实 pyright QuickFix 矩阵仍未完成。
详见 `docs/STATE.md` 与 `HACKING.md`。
