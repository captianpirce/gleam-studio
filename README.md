# 拾光室 · Gleam Studio

本地相框 / EXIF 水印工作台，Windows 原生 GUI。Rust 实现，单文件分发，不联网。

给照片套上「相机水印 + 留白边框」：自动读取 EXIF（机型 / 镜头 / 光圈 / 快门 / ISO / 作者 / 日期 / GPS），按模板排版成成品图，导出时可一键剥离元数据。

> **开发方式**：本项目由 **Gemini、GPT、DeepSeek** 三方 AI 协作完成（界面设计 / 视觉规范与交互评审由 Gemini 完成，工程实现与构建由 DeepSeek Harness（DSH）完成，代码审查与问题定位由 GPT 参与）；应用图标为 **AI 生成**（Gemini 绘制） —— 架构拆解、Rust 渲染核、egui 界面、性能优化与文档均由人机协作产出；作者负责需求定义、验收与视觉方向。

## 截图

```
┌ 顶栏 ── 打开文件夹 · 导出全部 · 日夜切换 ────────────────┐
│ 模块 → 模板 │            预览（可拖字 / 平移 / 缩放）      │  参数面板
│ 我的模板   │                                             │  尺寸 / 标识 / 底色
│ 内置 50    │                                             │  显示内容 / 文字覆写
└─────────── 胶片条 ────────────────────────────────────────┘
```

## 功能

**色彩管理**：导出可选 `保持原图色域 / Display P3 / sRGB`，基于纯 Rust `moxcms` 做 16-bit 感知意图转换；JPG `APP2` 与 PNG `iCCP` 双向互通，混色域拼图自动统一到同一色域。

### 模板（内置 60 个）

左栏两级导航：**模块**（我的模板 / 边框 / 色卡 / 海报 / 画幅）→ 模块内子分组 → 模板卡片。搜索时跨模块找。

| key | 名称 | 版式 | 说明 |
|---|---|---|---|
| **边框 · 印象边框** | | | |
| `imp-left` | 印象左留白 | side | 左栏字标 + 参数胶囊，右侧照片 |
| `imp-right` | 印象右留白 | side | 右栏字标 + 参数胶囊 |
| `imp-narrow` | 印象窄栏 | side | 窄栏（19%），照片占主体 |
| `imp-dark` | 印象深色 | side | 深色侧栏 + 浅色字标 |
| `imp-wide` | 印象宽栏 | side | 宽栏（34%），适合竖构图 |
| **边框 · 白边边框** | | | |
| `edge-brand` | 白边字标 | inset | 细白边 + 底部字标 |
| `edge-param` | 白边参数 | inset | 细白边 + 底部参数 |
| `edge-both` | 白边双行 | inset | 细白边 + 字标与型号两行 |
| `edge-none` | 纯白边 | inset | 只有细白边、不留字 |
| `sig-brand` | 宽边字标 | inset | 宽白边 + 底部字标 |
| `sig-param` | 宽边参数 | inset | 宽白边 + 底部参数 |
| `sig-plain` | 宽边留白 | inset | 宽白边、不留字 |
| **边框 · 简约边框** | | | |
| `corner-param` | 简约左下 | corner | 四行参数白字压左下 |
| `corner-tl` | 简约左上 | corner | 四行参数压左上 |
| `corner-tr` | 简约右上 | corner | 四行参数压右上 |
| `corner-br` | 简约右下 | corner | 四行参数压右下 |
| **边框 · 卡片边框** | | | |
| `card-logo` | 卡片标识 | strip | 底条居中：机型 + 标识 |
| `card-param` | 卡片参数 | strip | 底条居中：仅参数 |
| `card-both` | 卡片双行 | strip | 底条：机型 + 参数 + 标识 |
| `card-plain` | 卡片留白 | strip | 只有底条、不留字 |
| **边框 · 水印边框** | | | |
| `wm-left` | 水印左对齐 | strip | 左标识 + 右参数两行 |
| `wm-right` | 水印右对齐 | strip | 右标识 + 左参数两行 |
| `wm-dark` | 水印深条 | strip | 黑底白字 |
| `wm-thin` | 水印细条 | strip | 极窄底条，一行信息 |
| `brand-strip` | 满幅白条 | strip | 照片贴边 + 底部白条三行 |
| `brand-strip-dark` | 满幅黑条 | strip | 同上，深色条 |
| **边框 · 背景模糊** | | | |
| `ratio-blur` | 留白模糊 | float | 大留白 + 模糊背景 + 一行参数 |
| `ratio-min` | 留白极简 | float | 大留白白底 + 仅型号 |
| **边框 · 渐变叠字** | | | |
| `brand-clear` | 底部渐变 | overlay | 渐变遮罩 + 白字 |
| **边框 · 经典白框** | | | |
| `classic` | 经典白框 | mat | 四边留白 + 底栏双行（机型 / 参数）+ 品牌标识 |
| `mat-min` | 极简细边 | mat | 单行、窄边 |
| `mat-gallery` | 画廊厚边 | mat | 厚卡纸 + 左标识右机型 |
| `mat-center` | 居中展览 | mat | 三行居中对齐、暖白底 |
| `mat-right` | 德式右对齐 | mat | 右下三行右对齐 |
| `mat-left` | 德式左对齐 | mat | 左下三行左对齐（与德式右对齐镜像） |
| `mat-left` | 德式左对齐 | mat | 左下三行左对齐（与德式右对齐镜像） |
| `film` | 暗房胶片 | mat | 黑底 + 浅字 |
| `polaroid` | 拍立得 | mat | 下厚上薄大白边 |
| **画幅** | | | |
| `square` | 方形 | strip | 1:1 裁切 + 白条 |
| `portrait` | 竖版 | strip | 4:5 裁切 + 白条 |
| `landscape` | 横幅 | strip | 3:2 裁切 + 白条 |
| **色卡** | | | |
| `color-classic` | 经典色采 | strip | 底部白条 + 5 个主色圆点 |
| `color-fine` | 精致色采 | strip | 窄底条 + 5 个主色圆点 |
| `color-frame` | 底框色采 | mat | 四周白边 + 底部主色圆点 |
| `color-panel` | 面板色卡 | panel | 模糊背景 + 居中半透明色卡面板 |
| `color-mini` | 迷你色卡 | strip | 窄底条 + 方块色卡 + 机型 |
| **海报** | | | |
| `poster-movie` | 电影感 | poster | 上下黑边 + 居中字幕与参数 |
| `poster-ticket` | 票根 | poster | 左照片 + 右侧票根、条码与参数 |
| `poster-weekly` | 周记 | poster | 标题 + 照片 + 细线与参数 |
| `poster-honour` | 荣誉 | poster | 深色底 + 标题、照片与圆点装饰 |
| `poster-grad` | 毕业 | poster | 渐变底 + 圆角照片 + 标题 |

自定义模板：在左栏卡片上右键「存为我的模板」/「重命名」/「删除」，或调好参数后点「存为我的模板」。自定义模板存 `user_templates.json`，排在内置前面。

### 多图拼图

顶栏「相框 | 拼图」切换工作台（`Ctrl+1` / `Ctrl+2`）。两个工作台完全独立，切回来照片列表、模板选择、排版参数都还在。

| 项 | 说明 |
|---|---|
| 版式 | 14 种：2 图（左右 / 上下 / 左大右小）、3 图（三列 / 左一右二 / 上一下二）、4 图（2×2 / 左一右三）、6 图（3×2）、9 图（3×3）、竖长图 / 横长图（按原图比例自适应），另有左上大 / 右上大 / 右一竖三 |
| 版式卡片 | 用 `egui::Painter` 直接画几何线框，不依赖任何图片资源 |
| 画幅 | 1:1 / 3:4 / 4:5 / 9:16 / 16:9 / 竖长图 / 横长图 |
| 参数 | 外边距、格间距、圆角、底色（6 色快选） |
| 填图 | 点底部胶片条依次填入空格；每格独立记录 `zoom` / `pan` / `rot`；缩略图右上角显示序号角标 |
| 导出 | 后台线程按原图渲染，固定画幅 4096px、长图 2000px，文件名 `拼图.jpg`（重名自动加序号） |

拼图不写入单图的裁切索引，导出的成品也不会被再次扫描成输入照片。

### 品牌标识
自动从 EXIF 的 `Make` / `Model` 识别 20 家：Nikon、Sony、Canon、Fujifilm、Panasonic、Leica、Hasselblad、Olympus、Pentax、Ricoh、Sigma、Xiaomi、vivo、OPPO、Huawei、Honor、Samsung、DJI、Apple 等。
样式：**徽章**（彩色方块）/ **字标**（品牌字图）/ **红点**（Leica 可乐标）/ 自动。位置：左 / 右 / 居中。
品牌字标图内置在 `assets/logo_png/`（`品牌-b.png` 深色版 / `品牌-w.png` 浅色版 / `品牌-badge.png` 徽章图，SVG 源文件见 `assets/logo_svg/`）；某品牌缺图时自动回落为纯文字标签。

### 排版
- **自动识别画幅**：横 / 竖 / 方（1±6%），模板可带 `fits` 自动适配；竖构图文字放不下时自动缩字号
- **逐块排版**：机型 / 参数 / 副行 / 图标四块独立调字号（0.3–3×）与 X/Y 偏移（按画布百分比），**全部版式都生效**（含 side / corner / inset / 色卡 / 海报）
- **拖动定位**：解锁「锁定排版」后，直接在预览上拖动文字块；靠近中线 ±1.2% 自动吸附并显示参考线
- **经纬度**：勾选「位置」即可在副行显示 EXIF GPS；无 EXIF 的照片可在「文字覆写」里手填
- **文字覆写**：无 EXIF 的照片可手填机型 / 参数 / 作者 / 位置
- **不生效的控件自动置灰**：右栏按当前模板标出哪些参数真的影响渲染，并给出说明
- **字体**：内置 5 款系统字体，支持 `fonts/` 目录自动加载与软件内导入 `.ttf` / `.otf`

### 模块专属参数
- **色卡**：取色数量（3 / 5 / 6 / 8）、形状（圆点 / 方块）、色值（HEX / 无）
- **海报**：标题 / 副标题 / 落款可改，装饰（条码 / 细线 / 圆点），背景（纯色 / 渐变 / 模糊）

### 导出
- 格式 **JPEG / PNG**，画质 60–100，最长边 原始 / 4096 / 2560 / 1920
- 成品自动追加 `_framed` 后缀，同名自动编号，**永不覆盖原图**；源目录二次确认
- 导出可选「可恢复」：内嵌原图字节（逐字节还原）或裁切索引（约 100 字节，PSNR 60 dB）
- 导出图默认剥离 EXIF / GPS / ICC / XMP
- 后台线程 + 进度条 + 随时取消

### 交互
| 操作 | 效果 |
|---|---|
| 左键拖动预览 | 平移画布（锁定排版时）/ 移动当前文字块（解锁时） |
| 中键 / 右键拖动 | 平移画布 |
| 滚轮 | 缩放预览（20%–400%），双击复位 |
| `←` / `→` | 切换照片 |
| `↑` / `↓` | 在当前模块的可见列表内切换模板 |
| `空格` | 按住看未加框原图 |
| `Ctrl+O` / `Ctrl+E` | 打开文件夹 / 导出 |
| `Ctrl+Z` / `Ctrl+Y` | 撤销 / 重做 |
| `Ctrl+F` | 搜索模板 |
| 双击顶栏 | 最大化 / 还原 |

拖放：文件夹 / 图片 / 字体文件直接拖进窗口。

### 性能
- 预览固定 1500px 渲染；拖动 / 缩放期间降级到 720px 档 + 16ms 节流，松手 120ms 后自动补一帧高清
- `ratio-blur` / `ratio-min` 的底图（背景模糊 + 投影 + 圆角）按 key 缓存，拖动文字只重绘文字层

## 命令行

```bash
# 列出全部模板
gleam-core --list

# 读一张照片的 EXIF
gleam-core --dump DSC_0001.JPG

# 单张：输入 输出 模板
gleam-core in.jpg out.jpg --tpl classic

# 批量（输出目录）
gleam-core -i 输入目录 -o 输出目录 -t classic

# 隐藏部分信息 / 导出并内嵌原图 / 从成品取回原图
gleam-core in.jpg out.jpg --tpl ratio-blur --hide "gps,date"
gleam-core in.jpg out.jpg -t classic --embed
gleam-core out.jpg --restore restored.jpg
```

## 安卓版（Android · arm64-v8a）

原生 Kotlin + Jetpack Compose，与桌面端共用 `rust/core` 的全部算法（相框 / 拼图 / 修图 / 色彩管理 / RAW 线性管线），通过 `rust/android-ffi` 的 JNI 桥接，不重复实现任何渲染逻辑。

- 包名 `com.gleamstudio.app`，minSdk 29（Android 10+），targetSdk 35
- 三工作台与桌面端一致；拼图 16 版式、画框 60 模板、修图 RAW 14-bit
- 拖动 / 缩放期间纯 Compose 叠加预览，松手合帧调 JNI；Rust 侧维护字体上下文、相框底图、拼图单图三级缓存
- 安装包见 [Releases](https://github.com/captianpirce/gleam-studio/releases)

构建（需 JDK 17、Android SDK 35、NDK 27、`cargo-ndk`）：

```powershell
.\build-android.ps1                      # cargo ndk 交叉编译 -> jniLibs
cd android; .\gradlew assembleRelease    # R8 压缩 + 签名
```

签名参数不入库，放在 `android/local.properties`（该文件已被 .gitignore 忽略）：

```properties
GLEAM_STORE_FILE=gleam-release.jks
GLEAM_STORE_PASSWORD=你的密码
GLEAM_KEY_ALIAS=gleam
GLEAM_KEY_PASSWORD=你的密码
```

## 构建

依赖：Rust（本项目使用 `x86_64-pc-windows-gnu` 工具链）+ MinGW-w64 GCC。

```powershell
# 工具链隔离在 toolchain\（rustup + cargo + w64devkit），镜像可用 rsproxy
. .\toolchain\env.ps1

# 渲染核 CLI
cd rust; cargo clippy --release --workspace --all-targets; cargo build --release --workspace

# GUI（eframe / egui）
cd rust; cargo build --release --workspace   # 或 -p gleam-ui 只编界面
```

产物：`rust\target\release\gleam-core.exe`、`rust\ui\target\release\gleam-ui.exe`。

## 绿色版（免安装）

`dist\拾光室-v1.3.1-win64.zip`（约 7.5 MB）解压到任意目录，双击 `拾光室.exe` 即可使用，不写注册表、不建系统服务、不需要管理员权限。

- 40 个品牌字标与示例图已**编译进 exe**，删掉 `assets/` 目录也能正常显示
- 配置写在 exe 同级的 `settings.json` / `user_templates.json`（便携，跟随文件夹走）
- 自备字体丢进 exe 同级的 `fonts/`，或在软件里点「＋导入」

## 代码结构

```
rust/
  src/
    render.rs      渲染核：mat / strip / float / overlay / side / corner / inset / panel / poster 九种版式、品牌标识、圆角与投影、模糊、色卡取色
    collage.rs     多图拼图：14 种版式、画幅与间距、cover 裁切 + zoom/pan/rot、圆角贴图（fast_image_resize）
    meta.rs        EXIF 解析：机型 / 镜头 / 光圈 / 快门 / ISO / 作者 / 日期 / GPS，格式化输出
    embed.rs       可恢复导出：尾部索引 + 内嵌原图 / 裁切索引
    embedded.rs    构建脚本生成的素材表（品牌字标 + 示例图，include_bytes! 内嵌）
    main.rs        CLI
  ui/
    build.rs       把 assets/app.ico 编进 exe 资源（windres），设置文件图标
    src/main.rs    App 状态、设置持久化、快捷键、拖放、撤销栈
    src/collage_ui.rs  拼图工作台：版式线框卡片、参数面板、画布缓存、后台导出
    src/cache.rs   预览 / 缩略图 / 胶片条 / float 底图缓存
    src/export.rs  后台导出线程
    src/theme.rs   调色板与基础控件（胶囊按钮 / 折叠卡片 / 顶栏）
    src/util.rs    字体枚举、目录扫描、图片加载
    src/panels/    顶栏、左栏、右栏、画布
assets/            品牌字标（PNG + SVG 源）、示例图、应用图标
templates.json     内置模板定义（50 个）
fonts/             自定义字体目录
```

## 隐私

纯本地运行，不发起任何网络请求。EXIF、照片、导出结果都留在本机。
