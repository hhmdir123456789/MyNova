#!/usr/bin/env bash
set -euo pipefail

# 真实测试清单：core 55 + editor 9 + app 65 + gpu 1 = 130。
# 其他 crate 目前是占位，没有测试。
cargo test --workspace
