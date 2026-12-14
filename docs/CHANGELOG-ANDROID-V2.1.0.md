# 拾光室 · Gleam Studio V2.1.0 安卓端交互与性能重构说明

## 本次改动清单（零新增 Maven 依赖，100% 兼容离线 Gradle 构建）

### 1. 彻底根治文字/贴纸拖动卡顿（P0）
- **`ui/ZoomableCanvas.kt`**：修复原 `pointerInput(layerDrag, layers)` 把可变列表作为重启 key 导致拖动中途协程反复取消的致命 Bug；改用 `rememberUpdatedState` 统一手势层。
- **60/120fps 纯前端叠加拖动**：拖动/双指缩放/旋转文字与贴纸期间完全不触发 Rust JNI，由 Compose 实时更新虚线选框与文字预览，松手后仅提交一次合帧。
- **`rust-android-ffi/src/lib.rs`**：在 `MobileSession` 中新增系统字体缓存（`cached_ctx`）、相框预览底图缓存（`frame_rgb` ≤2048px）、拼图预览单图缓存（`collage_cache` 最多 16 张 ≤1600px），并在 `nativeReleaseDevelopCache` 内存警告时统一释放。

### 2. 新增全局「设置」面板（P0）
- **`storage/GleamPrefs.kt`** + **`ui/SettingsSheet.kt`**：基于原生 `SharedPreferences` 实现持久化，手机顶栏齿轮图标 / 平板 `NavigationRail` 底部打开，包含：
  - 外观主题（跟随系统 / 深色暗房 / 浅色工作台）
  - 导出格式（JPG / PNG）与 JPG 画质（60%–100%）
  - 导出最长边（原尺寸 / 4096 / 2560 / 1920）
  - EXIF 隐私策略（保留完整 / 仅去 GPS / 完全隐私）
  - 预览清晰度（流畅优先 / 高清优先）与触感震动反馈开关
  - 导入与贴纸缓存占用统计 + 一键清理缓存
  - 版本标识 `V2.1.0`

### 3. 画布与滑条专业交互升级（P1）
- **画布手势（`ZoomableCanvas.kt`）**：图层包围盒命中阈值 + 点空白取消选中 + 选框右上角 44dp 删除按钮 + 居中磁吸参考线与轻震动反馈 + 双击画布 1×/2.5× 缩放 + 长按画布看原图 + 单击进入沉浸全屏预览 + 拖动滑条时底部实时数值 HUD。
- **拼图交互**：修正选中格橙色边框未扣除 `outerPad`/`gutter` 的错位 Bug；点击空格直接选图填入（不再整组清空覆盖）；升级 44dp 选中格图标栏（换图/旋转/互换/复位/清空）与互换提示条。
- **暗房滑条（`GleamSlider.kt`）**：双向滑条改为中点 `0` 双向延伸 + 零点刻度 + 过零磁吸轻震动 + 双击滑条或点右侧数值一键复位 + 取消全局联动变色。
- **视觉层级（`Theme.kt` / `Panels.kt` / `GleamApp.kt`）**：同步系统状态栏与导航栏反色；清除 M3 默认紫灰色；二级子标签吸顶固定；手机顶栏瘦身并接入 30 步撤销/重做；底栏压缩至 54dp；抽屉顶部新增拖动手柄支持展开/收起；版式网格 4 列 `weight(1f)` 满宽。

### 4. 功能闭环与底盘修复（P2）
- **`MainActivity.kt`**：新增 `OpenDocument` 入口支持真机选择相机 RAW 原片；支持拼图单格填图与非破坏性多选补空。
- **`Panels.kt`**：拆分 1665 行单文件为独立模块；补齐相框 7 项显示开关、4 项文字覆写及「发往修图/发往拼图」；补齐修图 A/B 对比、复位与 `.gs.json` 保存；补齐贴纸管理与双击文字快编 Sheet。
- **`MediaBridge.kt` & `AndroidManifest.xml`**：修复导入缓存同名覆盖问题；导出相册支持 PNG/JPG 并返回 `Uri`，Snackbar 挂接「查看 / 分享」；补充 `windowSoftInputMode="adjustResize"`。

### 5. 相册保存修复：权限声明 + 自动申请 + 多路径兜底（P0，第二轮）
- **`AndroidManifest.xml`**：新增 `READ_MEDIA_IMAGES`（Android 13+）、`READ_MEDIA_VISUAL_USER_SELECTED`（Android 14+）、`READ_EXTERNAL_STORAGE`（`maxSdkVersion=32`）、`WRITE_EXTERNAL_STORAGE`（`maxSdkVersion=29`）与 `android:requestLegacyExternalStorage="true"`，解决国产定制系统因未声明相册权限而拦截保存。
- **权限链路（`MainActivity.kt` / `GleamApp.kt` / `SettingsSheet.kt`）**：首次启动自动弹系统相册权限；点「导出」前经 `doExport()` 二次检查并复用 `RequestMultiplePermissions`；被永久拒绝时提示栏直接给「去授权」跳系统权限设置页；设置面板新增「相册保存权限」状态行与授权入口。
- **多路径兜底写入（`MediaBridge.kt`）**：新增 `requiredMediaPermissions()` / `hasMediaPermission()` / `openAppSettings()` / `SaveGalleryResult` / `saveToGalleryDetailed()`。Android 10+ 优先 `MediaStore.Downloads`（`Download/拾光室` → `Download` → `Pictures/拾光室` 依次兜底），原样保留尾部 `YKFR1` 可恢复索引字节、不被相册重编码；失败返回系统真实错误原因而非笼统「写入异常」。

### 6. 全文件读写权限：MANAGE_EXTERNAL_STORAGE + 启动引导 + 下载目录直写兜底（P0，第三轮）

Android 11 起 `READ_MEDIA_IMAGES` 只能读到 MediaStore 索引里的图片，相机 RAW 原片（`DCIM/*.dng` 等非索引路径）与公共 `Download` 目录都读不到、也写不进，导致选 RAW 空白与导出失败。本轮补齐文件级权限：

- **`AndroidManifest.xml`**：新增 `MANAGE_EXTERNAL_STORAGE`（配 `tools:ignore="ScopedStorage"`），并把 `WRITE_EXTERNAL_STORAGE` 的 `maxSdkVersion` 由 29 放宽到 **32**；`xmlns:tools` 随之引入。
- **`storage/MediaBridge.kt`**：新增 `hasAllFilesPermission()`（`Environment.isExternalStorageManager()`，Android 11 以下恒 true）与 `openAllFilesPermissionSettings(context)`：优先 `Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION`（带 `package:` 直达本应用），失败回落 `ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION`，再失败回落应用详情页。`saveToGalleryDetailed()` 末尾追加终极兜底：已获全文件权限时用直接文件流写 `Download/拾光室`（不可写则回落 `Download`），写完 `MediaScannerConnection.scanFile()` 通知系统刷新，并删除私有缓存副本。
- **权限链路（`MainActivity.kt` / `GleamApp.kt` / `SettingsSheet.kt`）**：`MainActivity` 新增 `hasAllFilesPermission` 状态与 `onRequestAllFilesPermission` 回调，`onResume` 刷新（从系统开关页返回即生效）；`GleamApp` 在未获授权时弹一次 `AlertDialog`（「去开启」/「稍后再说」，仅当次会话提示一次），导出失败提示栏的「去授权」也改为按缺少的权限类型分流；`SettingsSheet` 把权限区拆成「相册媒体权限」与「所有文件访问权限」两行，各自显示状态与入口。
- **版本**：仍为 `versionName "2.0.1"`，`versionCode 214`（覆盖安装判为升级）。

## 本机构建方法

1. 将本包 `src/android/` 和 `src/rust-android-ffi/` 覆盖到你本机对应目录。
2. 全量编译（同时更新 Rust `.so` 缓存优化 + Kotlin UI）：
   ```powershell
   .\build-android.ps1
   ```
3. 如果先只看 Kotlin 前端效果（跳过 Rust 编译，9–20 秒出包）：
   ```powershell
   cd android
   & "..\toolchain\android\gradle-8.9\bin\gradle.bat" --offline assembleDebug
   ```
