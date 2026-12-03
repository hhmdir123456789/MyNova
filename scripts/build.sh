#!/usr/bin/env bash
set -euo pipefail

cargo build --release --bin mynova-app
echo "已生成 target/release/mynova-app"
