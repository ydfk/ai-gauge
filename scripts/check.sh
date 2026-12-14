#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT_DIR"

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

if [[ "${1:-}" == "--macos" && "$(uname -s)" == "Darwin" ]]; then
  "$ROOT_DIR/apps/macos/scripts/build.sh"
fi
