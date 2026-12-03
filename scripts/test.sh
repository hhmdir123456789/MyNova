#!/usr/bin/env bash
set -euo pipefail

# 真实测试清单：core 43 + editor 9 + app 59 + gpu 1 = 112。
# 其他 crate 目前是占位，没有测试。
cargo test --workspace
