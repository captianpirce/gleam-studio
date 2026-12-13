# 拾光室 / GLEAM STUDIO · 安卓端交接说明

> 版本 **V2.1.0**（versionCode 210）· 包名 `com.gleamstudio.app` · 更新于 2026-12-09
> 桌面端同名产品：`gleam-studio`（Rust + egui，三工作台），本包只含**安卓端**源码与其 JNI 桥。

---

## 1. 这份包是什么

| 目录 / 文件 | 内容 |
|---|---|
| `README-HANDOFF.md` | 本文件：现状、问题、待办、构建方法 |
| `spec/gemini-code-1796786267778.md` | 你方给出的安卓端开发规格书（原始文档，未改） |
| `docs/ANDROID_BUILD.md` | 安卓构建说明（已按实际环境修正路径） |
| `docs/本轮实施记录.md` | 桌面端 + 安卓端的实施流水（含每次验证数据） |
| `src/android/` | 完整 Kotlin Compose 工程（14 个源文件 + gradle 配置 + 固定签名 keystore） |
| `src/rust-android-ffi/` | JNI 桥 `lib.rs`（918 行）与 `Cargo.toml` |
| `build-android.ps1` | 一键构建脚本（复制素材 → cargo ndk → gradle） |
| `screenshots/` | 真机（MI 8 UD / Android 10 / 1080×2248）实拍界面 |
| `apk/GleamStudio-V2.1.0-arm64.apk` | 当前可安装产物（9.2 MB，arm64-v8a） |

---

## 2. 技术栈与代码结构

- **UI**：Kotlin + JetBrains Compose（Material 3），单 Activity（`MainActivity`）+ 单根 Composable（`GleamApp`）
- **算法**：全部复用桌面端 `gleam-core`（Rust），通过 `rust/android-ffi` 的 JNI 暴露
- **渲染**：`image` / `imageproc` / `ab_glyph` / `rayon`（移动端限 1–2 线程）/ `rawler`（RAW 显影）/ `moxcms`（色彩管理）

| 文件 | 行数 | 职责 |
|---|---|---|
| `ui/GleamApp.kt` | 1654 | 三工作台外壳 + 全部面板 + 画布手势 |
| `ui/GleamSlider.kt` | 124 | 自绘细轨滑条 + `SliderBus`（拖动中/提交信号） |
| `ui/HistogramView.kt` | 128 | 256 桶直方图（Canvas 自绘） |
| `ui/Theme.kt` | 41 | 色板（夜 `#111113/#18181B/#222226`，日 `#EAECEF/#F7F8FA`，强调 `#EC5E00`）+ `GleamRadius 12.dp` / `GleamTouch 44.dp` |
| `engine/GleamEngine.kt` | 509 | 原生桥封装（相框 / 修图 / 拼图 / 文字 / 贴纸 / 工程 JSON） |
| `storage/MediaBridge.kt` | 70 | 相册 URI → 缓存文件 |
| `MainActivity.kt` | 49 | 选图 / 多选注册 |
| `rust-android-ffi/src/lib.rs` | 918 | 全部 JNI 入口（含拼图、文字、贴纸、导出） |

JNI 命名规则：Kotlin 声明在哪个 `object` 里，Rust 侧就必须用那个对象名做前缀（`CollageEngine_nativeXxx`）。**这里踩过一次坑**：6 个拼图方法写成了 `GleamEngine_` 前缀，导致 `UnsatisfiedLinkError`、版式网格整片空白。

---

## 3. 构建

```powershell
# 环境（本机已就绪）
$env:JAVA_HOME      = "$PWD\toolchain\android\jdk17"
$env:ANDROID_HOME   = "$PWD\toolchain\android\sdk"
$env:ANDROID_NDK_HOME = "$ANDROID_HOME\ndk\27.2.12479018"

# 一键：素材 → so → apk
.\build-android.ps1

# 或只重编 Kotlin（so 没变时，9–20 秒）
cd android
& "..\toolchain\android\gradle-8.9\bin\gradle.bat" --offline assembleDebug
```

- **签名已固定**：`android/gleam-release.jks` + `android/gradle.properties` 里的 4 个 `GLEAM_*` 属性，debug 与 release 共用同一签名 → 互相覆盖安装**不再需要先卸载**。证书 SHA-256 `36982352ae1dfd494ea692bc3dbcb64978e925325c129a8ff2673cec44e9b982`。
- `gradlew` 不可用（dists 目录缺包，每次要联网）；直接用 `toolchain\android\gradle-8.9\bin\gradle.bat --offline`。
- `cargo ndk` 必须在 `rust/android-ffi` 目录内执行，且不接受 `--manifest-path`。

---

## 4. 已实现功能

### 相框工作台
- 60 套模板，九分组（经典 / 印象 / 白边 / 简约 / 卡片 / 水印 / 签名 / 留白 / 海报）
- 品牌字标 40 个（内嵌在 so 里，不是 assets）
- 参数：条宽 / 比例 / 圆角 / 底色 / 7 个显示开关 / 字号缩放
- 文字覆写：机型 / 参数 / 作者 / 位置

### 拼图工作台（本轮重点）
| 子标签 | 已实现 |
|---|---|
| **版式** | 16 个内置版式（2/3/4/5/6/9 图 + 竖长图 + 横长图），线框卡片网格；多选照片（最多 9 张）；清空图片 / 随机填充；存工程 / 开工程（`.gsc.json`） |
| **排版** | 画幅 7 种（1:1 / 3:4 / 4:5 / 9:16 / 16:9 / 竖长 / 横长）、外边距、格间距、圆角、底色 4 色、选中格参数（转 90° / 互换） |
| **文字** | + 地点标注 / + 配文；图层列表（选中高亮 / 删除）；文本输入；8 个样式预设；字号 / 字距 / 行距 / 旋转滑条；6 色 |
| **贴纸** | 内置 60 个 emoji 贴纸（7 列网格） |

- 画布手势：格内拖动改画面位置（pan）、双指缩放（1×–4×）、整图缩放（>1.01 时切为画布缩放）、点格选中
- 画布顶部浮条：选中格时出现「旋 / 换」两个快捷按钮
- 文字 / 贴纸图层可在画布上直接拖动（最近图层命中）
- 导出：4096 长边 JPEG，`DCIM/拾光室/`，防重名

### 修图工作台
- RAW 14-bit 线性轨显影（`rawler`），10 个预设，256 桶直方图，A/B 对比
- 配方 `.gs.json` 存读，批量导出

---

## 5. 已知问题（真机复现过，尚未修）

| # | 问题 | 现象 / 位置 | 初步判断 |
|---|---|---|---|
| 1 | **文字/贴纸拖动仍未达「丝滑」** | 拖动中已降到 720px + 30ms 节流，松手补 1280px；但在中低端机上仍有可感延迟 | 每次拖动都重跑整个 `render_collage`（含两张图的 decode + resize）。可考虑画布层单独变换（拖动画布上的预览图层，松手才重渲），而不是每帧重渲 |
| 2 | **文字/贴纸不能缩放与旋转** | 只能拖动位置；缩放在面板滑条里改 | 需要双向手势（`detectTransformGestures` 命中图层时改 size/rot） |
| 3 | **文字位置是画布级而非格级** | 2×2 版式下，`y=0.42` 的文字会压在中缝上 | 规格未明确；建议文字绑定到「画布」或「指定格」，需要设计决策 |
| 4 | **`开工程` 未做真机回放验证** | 保存已验证（746 B JSON 内容正确）；打开后只还原参数，照片需重选 | 需要「按文件名自动匹配当前相册文件」的兜底 |
| 5 | **参数区滚动条不显示** | 已能滚动（`verticalScroll` 修好），但没有可见滚动条，用户不知道下面还有内容 | Compose 默认无滚动条，需自绘或加渐隐提示 |
| 6 | **无真机以外的验证** | `adb` 只有一个 MI 8 UD（Android 10）；`maxWidth >= 600.dp` 的平板布局**从未实机验证** | 需平板或模拟器 |
| 7 | **大图 / RAW 未压测** | 24MP RAW 走线性轨时内存峰值约 290 MB，移动端可能被系统回收 | 需 `onTrimMemory` 释放 + 并发限 1 |

---

## 6. 待办（按建议优先级）

1. 文字/贴纸的**缩放 + 旋转**手势
2. 拖动性能：改「画布层变换 + 松手重渲」，去掉每帧全量重渲
3. `.gsc` 开工程的照片自动匹配
4. 参数区滚动提示（顶部/底部渐隐）
5. 平板布局（600dp 断点）实机或模拟器验证
6. RAW / 24MP 压测 + 内存回收
7. 相框工作台的「发往拼图 / 发往修图」入口（桌面端已有，移动端未接）

---

## 7. 交互与尺寸约定（给 UI 评审参考）

- **唯一断点**：`maxWidth >= 600.dp` 判平板。手机 = 4 层（顶栏 56dp / 画布 54% / 参数抽屉 46% / 底部 NavigationBar 80dp）；平板 = 3 区（NavigationRail + 画布 + 320dp 参数栏）
- **热区**：所有可点元素 ≥ `44.dp`（`GleamTouch`），图标本体可以小，命中盒必须够
- **滑条**：轨道 2dp、thumb 10dp（拖动 14dp），`GleamSlider` 自绘，不用 Material Slider
- **卡片**：圆角 12dp（`GleamRadius`），选中态用强调色描边 + 12% 填充
- **节流**：滑条拖动 → `SliderBus.interacting` → `delay(30)` + 720px；松手 → 补 1280px
- **文案**：全应用禁用「小红书」等第三方平台字样

---

## 8. 截图索引（`screenshots/`）

| 文件 | 说明 |
|---|---|
| `01_launch.png` | 冷启动空状态（相框工作台） |
| `02_frame_loaded.png` | 相框：载入照片 + 品牌黄标 + 三行副行 |
| `03_collage_layouts.png` | 拼图「版式」：16 个线框卡片，2×2 选中 |
| `04_collage_layout_actions.png` | 版式页底部四个操作按钮（选照片 / 清空 / 随机 / 存开工程） |
| `05_collage_subtabs.png` | 四个子标签（版式 / 排版 / 文字 / 贴纸） |
| `06_collage_typography.png` | 「排版」页：画幅 7 胶囊 + 三条细轨滑条 |
| `07_collage_text.png` | 「文字」页：加了「📍屯溪老街」图层与参数滑条 |
| `08_collage_pill.png` | 画布顶部浮条「旋 / 换」 |
| `09_collage_rotated.png` | 点「旋」后格内照片转 90° |
| `10_develop.png` | 修图工作台（RAW + 直方图） |

---

## 9. 需要你方（Gemini）重点给意见的地方

1. **手机 4 层布局在 2248px 长屏上是否浪费**：画布 54% / 参数 46% 的固定比例，在拖滑条时几乎看不到画布变化，是否改成「参数抽屉可上滑放大」
2. **子标签（版式/排版/文字/贴纸）是否需要更明显的层级**：现在是一行 4 个 `FilterChip`，与下方的模板卡片视觉权重接近
3. **画布浮条的位置**：目前固定在画布顶部居中（跟随格子会算错），是否改成「跟随选中格 + 引线」
4. **文字图层的选中反馈**：目前只有面板里的列表高亮，画布上没有任何框选提示
5. **拖动的心理模型**：版式页拖动 = 移动格内画面；文字/贴纸页拖动 = 移动图层。两套语义共存于同一画布，是否需要模式胶囊常驻提示
