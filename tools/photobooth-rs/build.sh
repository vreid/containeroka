#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --locked 2>/dev/null || cargo build --release
cargo clippy --all-targets -- -D warnings
echo "built target/release/photobooth"
