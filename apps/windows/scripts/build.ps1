param(
    [string]$Version,
    [switch]$SkipInstaller,
    [switch]$RequireInstaller,
    [switch]$SkipCargoBuild
)

$ErrorActionPreference = "Stop"
$winRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $winRoot)
$manifest = Join-Path $repoRoot "Cargo.toml"
$dist = Join-Path $winRoot "dist"
$issPath = Join-Path $winRoot "installer\ai-gauge.iss"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoContent = Get-Content $manifest -Raw
    $match = [regex]::Match($cargoContent, '(?ms)\[workspace\.package\]\s+version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "无法从 Cargo.toml 解析 [workspace.package] version"
    }
    $Version = $match.Groups[1].Value
}

if (-not $SkipCargoBuild) {
    cargo build --manifest-path $manifest --package ai-gauge-windows --release --locked --bin ai-gauge
    if ($LASTEXITCODE -ne 0) {
        throw "Windows release 构建失败"
    }
}

$binaryPath = Join-Path $repoRoot "target\release\ai-gauge.exe"
if (-not (Test-Path $binaryPath)) {
    throw "未找到 Windows 二进制文件：$binaryPath"
}

New-Item -ItemType Directory -Force $dist | Out-Null

$portableName = "AI.Gauge_${Version}_x64.portable.zip"
$portablePath = Join-Path $dist $portableName
Compress-Archive -LiteralPath $binaryPath -DestinationPath $portablePath -CompressionLevel Optimal -Force
Write-Host "已生成便携版 ZIP：$portablePath"

if ($SkipInstaller) {
    return
}

$iscc = $null
$cmd = Get-Command "iscc" -ErrorAction SilentlyContinue
if ($cmd) {
    $iscc = $cmd.Source
} else {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
    )
    $iscc = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}

if (-not $iscc) {
    $hint = "未检测到 Inno Setup 6 (ISCC.exe)，已跳过生成标准安装包；可安装 Inno Setup 6 或通过 GitHub Actions 生成。"
    if ($RequireInstaller) {
        throw $hint
    }
    Write-Warning $hint
    return
}

& $iscc "/DAppVersion=$Version" "/DBinaryPath=$binaryPath" "/DOutputDir=$dist" $issPath
if ($LASTEXITCODE -ne 0) {
    throw "Inno Setup 安装包编译失败"
}

$setupPath = Join-Path $dist "AI.Gauge_${Version}_x64-setup.exe"
if (-not (Test-Path $setupPath)) {
    throw "未生成标准安装包：$setupPath"
}
Write-Host "已生成安装包：$setupPath"
