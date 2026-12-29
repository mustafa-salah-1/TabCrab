#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
sha256sum -c contracts/SHA256SUMS
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
export MCP_BIN="$PWD/target/debug/browser-mcp"
python3 tests/contracts.py
if [[ -n "${BROWSER_BIN:-}" ]]; then
    python3 tests/live.py
    python3 tests/workflow.py
    python3 tests/motion.py
    python3 tests/markers.py
    python3 tests/consent.py
else
    printf '%s\n' 'Live checks skipped. Set BROWSER_BIN to a Chromium-based executable.'
fi
