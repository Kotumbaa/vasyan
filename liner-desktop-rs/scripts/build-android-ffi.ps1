param(
    [switch]$AllAbis
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$rsDir = Join-Path $repoRoot "liner-desktop-rs"
$androidAppDir = Join-Path $repoRoot "liner-android\app"
$jniLibsDir = Join-Path $androidAppDir "src\main\jniLibs"
$kotlinOutDir = Join-Path $androidAppDir "src\main\java"

if (-not $env:ANDROID_NDK_HOME) {
    $ndkRoot = Join-Path $env:LOCALAPPDATA "Android\Sdk\ndk"
    $latest = Get-ChildItem $ndkRoot -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
    if (-not $latest) { throw "Android NDK not found in $ndkRoot. Set ANDROID_NDK_HOME." }
    $env:ANDROID_NDK_HOME = $latest.FullName
}

$abiArgs = if ($AllAbis) {
    @("-t", "arm64-v8a", "-t", "armeabi-v7a", "-t", "x86_64")
} else {
    @("-t", "arm64-v8a")
}

Write-Host "Using ANDROID_NDK_HOME=$($env:ANDROID_NDK_HOME) (ABIs: $($abiArgs -join ' '))"
Push-Location $rsDir
try {
    # 1. Cross-compile libvasyan_ffi.so for Android (API 26+)
    cargo ndk @abiArgs -P 26 -o $jniLibsDir build --release -p vasyan-ffi
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    # 2. Build unstripped host library for UniFFI metadata & generate Kotlin + Swift bindings
    cargo build -p vasyan-ffi
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $hostLib = Join-Path $rsDir "target\debug\vasyan_ffi.dll"
    $configPath = Join-Path $rsDir "crates\vasyan-ffi\uniffi.toml"
    $swiftOutDir = Join-Path $rsDir "bindings\swift"
    New-Item -ItemType Directory -Force -Path $swiftOutDir | Out-Null
    cargo run --manifest-path (Join-Path $rsDir "Cargo.toml") -p vasyan-ffi --features bindgen --bin uniffi-bindgen -- generate --library $hostLib --language kotlin --config $configPath --out-dir $kotlinOutDir
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    cargo run --manifest-path (Join-Path $rsDir "Cargo.toml") -p vasyan-ffi --features bindgen --bin uniffi-bindgen -- generate --library $hostLib --language swift --config $configPath --out-dir $swiftOutDir
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "Successfully built arm64-v8a libvasyan_ffi.so and generated Kotlin ($kotlinOutDir) + Swift ($swiftOutDir) bindings"
} finally {
    Pop-Location
}
