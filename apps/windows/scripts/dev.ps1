$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
cargo run --manifest-path (Join-Path $repoRoot "Cargo.toml") --package ai-gauge-windows --bin ai-gauge
