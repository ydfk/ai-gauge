$ErrorActionPreference = "Stop"
$winRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $winRoot)
$manifest = Join-Path $repoRoot "Cargo.toml"
$dist = Join-Path $winRoot "dist"

cargo build --manifest-path $manifest --package ai-gauge-windows --release --bin ai-gauge
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item (Join-Path $repoRoot "target\release\ai-gauge.exe") (Join-Path $dist "AI.Gauge_x64.portable.exe") -Force
Write-Host "Built $dist\AI.Gauge_x64.portable.exe"
