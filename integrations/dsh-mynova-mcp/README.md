# DSH MCP bundle（MyNova）

配置型 bundle：插入 `@deepseek-ai/dsh-mcp-client`，以 stdio 连接 `mynova-mcp`。

## 安装

把本目录 link 到 DSH profile：

```
plugin_manager install_bundle target=link:<绝对路径>/integrations/dsh-mynova-mcp
```

安装后应出现工具：`mcp__mynova__scheme_list` / `scheme_get` / `task_run`。

## 配置

`cordis.patch.yml` 里的 `command` 指向已构建的 `target/debug/mynova-mcp.exe`；
移动仓库或换 release 构建后需要同步修改。