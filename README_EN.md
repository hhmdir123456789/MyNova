# MyNova (English summary)

MyNova is a **prototype** native Python editor written in Rust + wgpu 22.
It is an exploration of a native GUI editor, **not a production IDE**.

> ⚠️ Unsigned builds: the author has no code-signing certificate. Windows
> SmartScreen may warn "Unknown publisher". Click **More info → Run anyway**,
> or build from source (`cargo build --release`). The source is auditable.

## What it does

- Open folders, multi-tab editing, Python syntax highlighting, find/replace,
  project search, undo/redo with memory budget, atomic save, crash recovery.
- LSP (pyright/pylsp) diagnostics, completion, go-to-definition, rename.
- Debug Adapter Protocol: breakpoints, threads, stack, variables, evaluate,
  real debugpy launch/attach.
- Notebook: `.ipynb` + py:percent `.py`, cell list, single-cell run,
  Shift+Enter, F2 edit + Ctrl+S write-back, sidecar outputs, safe rich outputs.
- MCP server (`mynova-mcp`) exposing schemes, task run, notebook cells and a
  shared GUI kernel (token via stdout / `.mynova/notebook/ipc.json`).

## Install (Windows)

- Installer: `dist\MyNova-Setup-0.6.2.exe` (per-user, includes uninstaller)
- Portable: `dist\MyNova-0.6.2-portable.zip`
- Build from source: Rust 1.75+, MSVC; `cargo build --release --bin mynova-app`

## Build / test

```bash
cargo build --release --bin mynova-app
cargo test --workspace
# GUI E2E (Windows): local Fast subset
pwsh -File tools/e2e/cases.ps1 -Fast
```

## License

MIT. See `LICENSE` and `THIRD_PARTY_NOTICES.md`.

Chinese docs: [README.md](README.md), [HACKING.md](HACKING.md).
