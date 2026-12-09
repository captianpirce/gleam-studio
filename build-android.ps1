# 拾光室 · Gleam Studio 安卓端一键构建脚本（Windows PowerShell）
# 前置依赖：rustup target add aarch64-linux-android / cargo install cargo-ndk / Android SDK + NDK
$ErrorActionPreference = "Stop"

Write-Host "[1/4] 同步相机字标与贴纸到 android/app/src/main/assets ..." -ForegroundColor Cyan
$srcLogo = "assets\logo_png"
if (-not (Test-Path $srcLogo)) { throw "找不到相机字标目录：$srcLogo" }
$dstLogo = "android\app\src\main\assets\logo_png"
New-Item -ItemType Directory -Force -Path $dstLogo | Out-Null
Copy-Item "$srcLogo\*" $dstLogo -Force
$dstSticker = "android\app\src\main\assets\stickers"
New-Item -ItemType Directory -Force -Path $dstSticker | Out-Null
if (Test-Path "stickers") { Copy-Item "stickers\*" $dstSticker -Force }
Write-Host ("      字标 " + (Get-ChildItem $dstLogo -File).Count + " 个，贴纸 " + (Get-ChildItem $dstSticker -File).Count + " 个")

Write-Host "[2/4] 使用 cargo-ndk 编译 Rust 核心引擎 (arm64-v8a) ..." -ForegroundColor Cyan
$outJni = "..\..\android\app\src\main\jniLibs"
Push-Location "rust\android-ffi"
try {
    if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "3" }
    cargo ndk -t arm64-v8a -o $outJni build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo ndk 编译失败（exit $LASTEXITCODE）" }
} finally { Pop-Location }

$so = "android\app\src\main\jniLibs\arm64-v8a\libgleam_android.so"
if (-not (Test-Path $so)) { throw "未生成 $so" }
Write-Host ("[3/4] 原生库已生成：" + [math]::Round((Get-Item $so).Length / 1MB, 1) + " MB") -ForegroundColor Green
Write-Host "[4/4] 打包 APK：在 android 目录执行 .\gradlew assembleDebug" -ForegroundColor Green
Write-Host "      正式包：.\gradlew assembleRelease（需签名配置）"
