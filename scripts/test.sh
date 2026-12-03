#!/usr/bin/env bash
set -euo pipefail

# 真实测试清单：core 41 + editor 9 + app 33（词法 11 + 文件树 8 + 运行 6 + LSP 6 + 鼠标 2）= 83。
# 其他 crate 目前是占位，没有测试。
cargo test --workspace
