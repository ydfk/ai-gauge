#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$PROJECT_DIR/../.." && pwd)"
GENERATED_DIR="$PROJECT_DIR/Generated"

if [[ "${SKIP_RUST_FFI_BUILD:-0}" == "1" && -f "$GENERATED_DIR/libai_gauge_ffi.a" && -f "$GENERATED_DIR/ai_gauge_ffi.swift" && -f "$GENERATED_DIR/ai_gauge_ffiFFI.h" ]]; then
  echo "已跳过重复 Rust FFI 构建，复用：$GENERATED_DIR"
  exit 0
fi

# Xcode 构建阶段 PATH 极简，主动探测常见 Rust / mise 工具链目录
export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:/opt/homebrew/bin:/usr/local/bin:$PATH"

CARGO_BIN="${CARGO:-$(command -v cargo || true)}"
if [[ -z "$CARGO_BIN" ]]; then
  echo "错误：未找到 cargo，请确认已安装 Rust 工具链及 aarch64-apple-darwin 目标。" >&2
  exit 1
fi

CONFIGURATION_NAME="${CONFIGURATION:-Debug}"
TARGET_TRIPLE="${RUST_TARGET_TRIPLE:-aarch64-apple-darwin}"

if [[ "$CONFIGURATION_NAME" == "Release" ]]; then
  PROFILE_DIR="release"
  CARGO_ARGS=(--release)
else
  PROFILE_DIR="debug"
  CARGO_ARGS=()
fi

mkdir -p "$GENERATED_DIR"

"$CARGO_BIN" build \
  --manifest-path "$REPO_ROOT/Cargo.toml" \
  --package ai-gauge-ffi \
  --target "$TARGET_TRIPLE" \
  --locked \
  ${CARGO_ARGS[@]+"${CARGO_ARGS[@]}"}

STATIC_LIB="$REPO_ROOT/target/$TARGET_TRIPLE/$PROFILE_DIR/libai_gauge_ffi.a"
if [[ ! -f "$STATIC_LIB" ]]; then
  echo "错误：未找到构建产物 $STATIC_LIB" >&2
  exit 1
fi

cp -f "$STATIC_LIB" "$GENERATED_DIR/libai_gauge_ffi.a"

DYLIB_LIB="$REPO_ROOT/target/$TARGET_TRIPLE/$PROFILE_DIR/libai_gauge_ffi.dylib"
BINDGEN_LIBRARY="$STATIC_LIB"
if [[ -f "$DYLIB_LIB" ]]; then
  BINDGEN_LIBRARY="$DYLIB_LIB"
fi

"$CARGO_BIN" run \
  --manifest-path "$REPO_ROOT/Cargo.toml" \
  --package ai-gauge-ffi \
  --features cli \
  --locked \
  --bin uniffi-bindgen -- \
  generate \
  --library "$BINDGEN_LIBRARY" \
  --language swift \
  --out-dir "$GENERATED_DIR"

echo "已同步 Rust FFI 静态库与 Swift 绑定至：$GENERATED_DIR"
