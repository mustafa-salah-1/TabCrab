#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
python3 tests/contracts.py
cargo build
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 tests/contracts.py --rust
cargo fmt --check
