#!/usr/bin/env bash
set -euo pipefail

# 真实测试清单：core 41 + editor 9 + app 50 = 100。
# 其他 crate 目前是占位，没有测试。
cargo test --workspace
