#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export DEVELOPER_DIR

CONFIGURATION="Debug" "$SCRIPT_DIR/build-rust-ffi.sh"

SKIP_RUST_FFI_BUILD=1 xcodebuild \
  -project "$PROJECT_DIR/AIGauge.xcodeproj" \
  -scheme AIGauge \
  -configuration Debug \
  -derivedDataPath "$PROJECT_DIR/DerivedData" \
  ARCHS=arm64 \
  CODE_SIGNING_ALLOWED=NO \
  build

echo "Built: $PROJECT_DIR/DerivedData/Build/Products/Debug/AI Gauge.app"
