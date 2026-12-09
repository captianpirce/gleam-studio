# 拾光室 · Gleam Studio 安卓端构建指南（手机 + 平板自适应）

安卓端采用 **方案 B（纯原生 Kotlin Jetpack Compose + Rust `gleam-core` 动态库）**，桌面端（Windows `cargo build --release`）零受影响。

## 1. 一次性的本机环境准备（Windows）

```powershell
# 1) 添加安卓 ARM64 编译目标
rustup target add aarch64-linux-android

# 2) 安装 cargo-ndk
cargo install cargo-ndk
```

并在 **Android Studio → SDK Manager → SDK Tools** 中勾选安装 **NDK (Side by side)**，将 `ANDROID_NDK_HOME` 指向 NDK 目录（例如 `C:\Users\<你>\AppData\Local\Android\Sdk\ndk\27.2.12479018`）。

## 2. 编译 Rust 核心库并准备资源

在项目根目录执行：

```powershell
.\build-android.ps1
```

它会自动把 `assets/logo_png`（40 个品牌字标）与 `stickers/`（85 个贴纸）复制进安卓 `assets/`，并编译出体积优化后的 `android/app/src/main/jniLibs/arm64-v8a/libgleam_android.so`。

## 3. 打开 Android Studio 出 APK

1. 用 Android Studio 直接打开 `android/` 目录，等待 Gradle 同步完成。
2. 插上安卓手机或平板（开启 USB 调试），点运行即可直装真机；或点 **Build → Build APK(s)** 生成安装包。

## 4. 已实现的手机 & 平板自适应特性

- **手机竖屏（宽度 < 600dp）**：顶部精简操作栏 + 上方双指缩放画布 + 下方滚动参数抽屉 + 底部工作台切换栏。
- **平板 / 折叠屏展开（宽度 ≥ 600dp）**：左侧 `NavigationRail` 导航轨 + 中央大画布 + 右侧固定 320dp 参数栏与底部常驻「导出到相册」按钮。
- **内存与存储保护**：自动接入 Android 原生 Photo Picker（免敏感存储权限）与 MediaStore（导出直存 `DCIM/拾光室`）；Rust 移动端线程上限锁定为 2 线程，并挂接 `onTrimMemory` 自动释放 14-bit RAW 缓存防 OOM。
