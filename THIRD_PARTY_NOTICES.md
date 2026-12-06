# 第三方组件与许可（Third-Party Notices）

MyNova 自身以 **MIT** 许可发布（见 `LICENSE`）。安装包/二进制包含或依赖以下第三方组件，
它们各自保留原许可：

| 组件 | 用途 | 许可 |
|---|---|---|
| winit | 窗口/事件循环 | Apache-2.0 / MIT |
| wgpu / naga | GPU 渲染 | MIT / Apache-2.0 |
| wasmtime | WASM 沙箱 | Apache-2.0 |
| portable-pty | 终端 PTY | MIT |
| encoding_rs | GBK/UTF 解码 | Apache-2.0 / MIT |
| serde / serde_json | 序列化 | MIT / Apache-2.0 |
| regex | 项目搜索 | MIT / Apache-2.0 |
| png | Notebook 图片 | MIT / Apache-2.0 |
| rfd | 文件对话框 | MIT |
| anyhow / thiserror | 错误处理 | MIT / Apache-2.0 |
| pyright（可选） | Python LSP | Apache-2.0（用户自行安装，不随包分发） |
| pylsp（可选） | Python LSP | MIT（用户自行安装，不随包分发） |

说明：
- 安装包**不包含** Python 解释器、pyright/pylsp 或 Alpine 镜像；Notebook 执行使用用户系统 Python。
- `tools/notebook_kernel.py` 是 MyNova 自研脚本，随 MIT 发布。
- 若你重新分发本项目的二进制，请保留 `LICENSE` 与本文件。

检查依赖许可（需要网络安装一次工具）：

```powershell
cargo install cargo-deny
cargo deny check licenses
```
### 内置兜底字体

| 字体 | 用途 | 许可 |
|---|---|---|
| DM HeiSong Pixel v1.000（大明归来） | 系统字体缺失时的中文兜底（嵌入二进制） | SIL OFL 1.1，见 `fonts/OFL.txt` |
| DejaVu Sans Mono | 系统字体缺失时的 ASCII/标点兜底（嵌入二进制） | Bitstream Vera / DejaVu，见 `fonts/DejaVu-LICENSE.txt` |

DM HeiSong Pixel 基于 Noto Sans SC（OFL），上游版权归 Adobe；本项目的嵌入未修改字形。
中文标点（，。：；等）该字体未覆盖，渲染时会退化为 ASCII 标点。