# 拾光室 技术档案

> 面向当前 **Rust 实现**（渲染核 + CLI + egui GUI）。
> 文中所有系数、公式、字段名都与 `rust/` 下的源码一一对应，可直接对照阅读。
> 本项目由 AI 编程助手 **DeepSeek Harness（DSH）** 协作实现。

## 1. 总体结构

```
输入：一张照片（JPEG / PNG / WebP / TIFF）
  │
  ├─ meta.rs      读 EXIF → Meta{ 机型, 镜头, 光圈, 快门, ISO, 作者, 日期, GPS }
  │
  ├─ render.rs    按模板排版 → 新画布（留白 / 底栏 / 悬浮 / 渐变）
  │                 └─ 文字层：机型 / 参数 / 副行 + 品牌标识
  │
  └─ 编码          JPEG（画质可调）或 PNG，可附「可恢复索引」
```

三块互相独立：`render` 只依赖 `Meta` 与 `Tpl`，不碰文件系统；`meta` 只做解析；`embed` 只处理字节尾部。GUI 与 CLI 都调用同一套 `render::render()`。

| 文件 | 行数量级 | 职责 |
|---|---|---|
| `rust/core/src/render.rs` | ~1070 | 四种版式、字号、对齐、品牌标识、圆角/投影/模糊、模板读写 |
| `rust/core/src/meta.rs` | ~230 | EXIF → `Meta`，格式化机型/参数/位置 |
| `rust/core/src/exif_write.rs` | ~230 | 导出时把原图 EXIF 写回成品（方向/尺寸修正） |
| `rust/core/src/embed.rs` | ~180 | 可恢复导出（内嵌原图 / 裁切索引） |
| `rust/core/src/main.rs` | ~330 | CLI |
| `rust/ui/src/main.rs` | ~1000 | App 状态、设置持久化、快捷键、拖放、撤销栈 |
| `rust/ui/src/cache.rs` | ~250 | 预览 / 缩略图 / 胶片条 / float 底图缓存 |
| `rust/ui/src/export.rs` | ~180 | 后台导出线程、去重命名、编码 |
| `rust/ui/src/theme.rs` | ~230 | 调色板 `Pal`、胶囊按钮、折叠卡片、顶栏按钮 |
| `rust/ui/src/util.rs` | ~300 | 字体枚举、目录扫描、图片加载、模板排序 |
| `rust/ui/src/panels/*.rs` | 82–435 | 顶栏 / 左栏 / 右栏 / 画布（`include!` 片段，同模块作用域） |

## 2. 画布几何

所有尺寸都以**短边**（`short = min(w, h)`）或**画布宽度**为基准，保证同一模板套在不同分辨率上比例一致。

### 2.1 mat（四边留白 + 底栏）

```
pad = max( round(short * ratio / 100), round(short * 0.004) )
bar = round(short * bar / 100)
canvas = (w + 2*pad, h + pad + max(bar, pad))
照片贴到 (pad, pad)
```

`ratio` 是留白占短边百分比（默认 4.0），`bar` 是底栏占短边百分比（默认 12.0）。`bar = 0` 时只加边、不画文字。

### 2.2 strip（满幅底条）

```
bar = round(short * bar / 100)
canvas = (w, h + bar)
照片贴到 (0, 0)
```

照片左右贴边，文字只占用底部新增的条。文字左右内缩 `inset = round(short * 0.030)`。

### 2.3 float（悬浮卡片）

```
pad = max( round(w * ratio / 100), round(min(w,h) * 0.004) )
cw  = w + 2*pad
gap = round(cw * 0.028)          // 照片与文字之间的呼吸
bot = round(cw * 0.032)          // 底部留白
text_h = fs_model*1.55 (+ fs_param*1.54) (+ fs_sub*1.46)
ch  = pad + h + gap + text_h + bot
```

注意 float 的 `pad` 按**宽度**算（不是短边），字号也按 `cw` 算 —— 与 mat 系列的基准不同，这是为了竖图不把卡片撑得过高。

### 2.4 overlay（底部渐变压字）

```
bar = max( round(h * max(bar, 8) / 100), 24 )
渐变：第 i 行（0 在顶部）alpha = 200 * (i / (bar-1))^1.7 / 255
      逐像素 canvas = canvas * (1 - alpha)
```

照片尺寸不变，文字直接压在渐变上，用白/浅灰三档保证可读性。

### 2.5 side（侧栏留白 + 参数胶囊）

```
pad = round(short * bar / 100)        // bar = 照片四周留白
col = round(w * ratio / 100)          // ratio = 侧栏宽度占比（右栏滑条上限 45%）
layout == "right" → 栏在右，照片占 [0, w)；否则栏在左（logo_pos 不参与）
栏内自上而下：图标 → 参数胶囊 → 副行（镜头/作者/日期/位置）→ 底部机型
每个元素都吃 off_*（拖动）与 scale_*（字号 / 图标倍率）
胶囊：cap_h = short * 0.046 * scale_param，圆角 cap_h*0.30，左图标右值
```

胶囊内容来自 `cap_items()`：`(f, 焦距)` / `(ISO, 值)` / `(S, 快门)`（side 版式不显示光圈）；手动覆写 `ov_params` 时改画一行文字。副行是独立的一块，不再作为「参数缺失时的回落」。

### 2.6 corner（细白边 + 四角参数）

```
照片满幅（不铺白边）；文字块压在角落，位置由 layout 决定：tl / tr / bl / br（默认 bl）
margin = short * 0.045
行序：图标（可选）→ 机型 → 参数四行（focal / aperture / shutter / "ISO {iso}"）→ 副行
参数有 ov_params 覆写时改画一行；每个元素都吃 off_* 与 scale_*
画法：draw_outlined —— 先四向偏移 0.045*size 画深色描边，再画白字（文字恒为白字，不吃 color）
```

### 2.7 inset（细白边 + 文字压照片底部）

```
pad = round(short * ratio / 100)      // ratio = 白边宽度（默认 1.6）
整图铺白 → 照片铺进内框（不裁切）
文字块：底部居中、整体贴底（bottom = pad + h - base*0.9），按显示开关自上而下堆叠：
  图标（logo_h = base*1.30）→ 机型（base）→ 参数（base*0.90）→ 副行（base*0.72）
各行都可拖动（off_*）与调字号（scale_*）；不再有「图标与参数互斥」
```

### 2.8 panel（色卡面板）

```
背景：整图模糊（半径 short*0.105/2）+ 压暗 ×0.58
面板：居中圆角矩形，与背景按 0.34 混合（fill_round_alpha）
色块：palette_colors() 取 n 色；rows = n<=3 ? 1 : 2，per = ceil(n/rows)
      cell = short*0.11，圆点（cell/2）或方块（cell*0.16）；下方 HEX 标注
文字块：面板下方居中（draw_text_block），吃 off_* / scale_*
```

### 2.9 poster（海报）

```
版式：stack（标题 + 照片 + 底部带）/ letterbox（上下黑边 + 字幕）/ split（左照片 + 右侧票根）
背景：solid（color）/ gradient（color → poster_color2 竖向渐变）/ blur（模糊压暗）
照片：圆角按 radius 与画布实际底色混合（不泛白）
文案：poster_title / poster_subtitle / poster_footer（可在右栏改）
装饰：barcode（确定性伪随机条码）/ lines（两条细线）/ dots（一排圆点）
底部带 / 黑边高度 = max(bar%, 装饰 + 文字块实测高度)，避免 EXIF 行被画到画布外
```

`palette_colors(im, n)`：按步长采样（约 64×64 样本，不做整图缩放）→ k-means（按亮度等距取初始质心，10 轮）→ 按亮度从亮到暗排序。确定性，结果可复现。

## 3. 字体与字号

### 3.1 系数表

所有字号先按基准算出，再乘用户倍率 `scale_*`（clamp 0.3–3.0），再乘品牌倍率 `brand_size`（默认 1.0），最后与下限取 max。

下限：`fl = max(short * 0.005, 6.0)`。

| 版式 | 机型 | 参数 | 副行 | 标识高度 |
|---|---|---|---|---|
| mat / strip | `short * 0.0250 * boost` | `short * 0.0192 * boost` | `short * 0.0152 * boost` | `short * 0.0245` |
| mat `one` 单行 | `short * 0.0185 * boost` | — | — | 同上 |
| overlay | `short * 0.0235` | `short * 0.0178` | `short * 0.0150` | `short * 0.0225` |
| float | `cw * 0.0232` | `cw * 0.0176` | `cw * 0.0142` | `cw * 0.0215` |
| side | `short * 0.0180` | 胶囊 `cap_h * 0.52`（`cap_h = short*0.046`） | `short * 0.0155` | `short * 0.050` |
| corner | `short * 0.030` | `short * 0.038 * brand_size` | `short * 0.022` | `short * 0.040` |
| inset | `base` | `base * 0.90` | `base * 0.72` | `base * 1.30`（`base = short*0.0230`） |
| panel / poster 文字块 | `base` | `base * 0.86` | `base * 0.70` | `base * 1.25`（`base = short*0.0230`） |

`boost = 1.18`，仅当 `layout = "center"`（居中展览的机型放大一档）。

### 3.2 行高

| 版式 | 机型 | 参数 | 副行 |
|---|---|---|---|
| mat / strip | `fs * 1.52` | `fs * 1.48` | `fs * 1.34` |
| overlay | `fs * 1.52` | `fs * 1.46` | `fs * 1.42` |
| float | `fs * 1.55` | `fs * 1.54` | `fs * 1.46` |

### 3.3 自适应

- `fit_size(font, size, text, max_w, floor)`：先按 `max_w / text_w` 等比缩小一次，再按实际度量校正一次，不低于 `floor`（各版式传 0.55）。
- `truncate_to(font, size, text, max_w)`：仍然超宽时按字符二分截断，末尾补 `…`。
- 机型行有 logo 时可用宽度减掉 `logo_w`；`one` 单行模式同理。

### 3.4 分隔符

副行拼接用 `  |  `（空格 + 竖线 + 空格）。早期用 `·`，在部分字体下渲染成空白，导致「大段空格」的观感，已弃用。

### 3.5 文字配色

按底色明暗（`is_dark(color)`，RGB 均值 < 110 视为深色）取三档：

| | 机型 | 参数 | 副行 |
|---|---|---|---|
| 深底 | `[244,244,244]` | `[198,198,198]` | `[158,158,158]` |
| 浅底 | `[20,20,20]` | `[74,74,74]` | `[122,122,122]` |
| float 深底 | `[252,252,252]` | `[222,222,222]` | `[196,196,196]` |
| float 浅底 | `[26,26,28]` | `[74,74,78]` | `[112,112,116]` |

overlay 固定白 `[255,255,255]` / `[233,233,233]` / `[203,203,203]`（压在渐变上）。

## 4. 版式与对齐

`layout` 四选一，只影响底栏文字排布：

| 值 | 行结构 | 对齐 |
|---|---|---|
| `two` | 机型 / 参数 / 副行（三行，副行可空） | 左 |
| `one` | 机型 + 参数 + 副行拼成一行 | 左 |
| `right` | 同 `two` | 右（右边界 `rx`） |
| `center` | 同 `two`，字号 ×1.18 | 居中（`(lx+rx)/2`） |

`lx` / `rx`：mat 用 `pad` 与 `cw - pad`；strip 用 `inset` 与 `cw - inset`。

底栏垂直起点：`y0 = bar_top + max(bar * 0.10, (bar - total_h) / 2)` —— 内容少时垂直居中，内容多时保证顶部至少 10% 间距。

### 4.1 标识位置与文字让位

`logo_pos` ∈ `left` / `right` / `center`（默认 right）：

- `left`：机型行整体右移 `logo_w`
- `right`：右对齐/居中时文字右移让位 `logo_w`；左对齐时 logo 贴右边界
- `center`：logo 跟在机型文字右侧，间距 `logo_w * 0.35`

### 4.2 自由排版

`Tpl` 的 `off_*` 与 `scale_*` 由 GUI 写入：

- `off_model/param/sub/logo: [f32; 2]` —— 偏移按**画布百分比**（`x * cw / 100`、`y * ch / 100`），浮点渲染时按 `w/h` 百分比
- `scale_model/param/sub/logo: f32` —— 字号倍率，渲染时 clamp 到 0.3–3.0

拖动时 GUI 把像素位移换算回百分比（`delta / 画布尺寸 * 100`），±1.2% 内吸附到 0 并画一条橙色中线。

## 5. 品牌标识

### 5.1 识别

`detect_brand(m)` 依次匹配 `Make` / `Model` 小写关键字（nikon / sony / canon / fujifilm / panasonic / leica / hasselblad / olympus / pentax / ricoh / sigma / xiaomi / vivo / oppo / huawei / honor / samsung / dji / apple …），匹配不到返回 `unknown`。模板可用 `brand` 字段强制指定，`auto` 表示跟随 EXIF。

### 5.2 样式

| style | 表现 |
|---|---|
| `badge` | 品牌色块 + 白色字（Nikon 黄块） |
| `dot` | 红点 + 字标（Leica 可乐标；红点取官方 PNG，字标高度 1.12×） |
| `字标`（svg/word） | 品牌 PNG 字标，按高度等比 |
| `auto` | 有 badge 图用 badge，有字标图用字标，都没有则画纯文字 |

### 5.3 宽度实测

`logo_width(ctx, brand, h, style, white)` 不是估算：

- 有字标图：`h * 图片宽高比`
- 只有文字：`text_w(font, h * 0.9, 品牌名) + h * 0.34`（右侧留呼吸位）

早期按固定比例估算，导致 HASSELBLAD / SAMSUNG / ZEISS 这类长字标压住机型文字。

### 5.4 绘制

`draw_logo(canvas, ctx, brand, x, y, h, align, white, style) -> f32`，`align` 为 `left` / `right`，`white` 决定取彩色版还是白色版 PNG。透明度按 alpha 通道 `paste_alpha` 合成，不做整块覆盖。

## 6. 圆角、投影与模糊

### 6.1 圆角遮罩

`round_mask(w, h, r)` 生成单通道遮罩，只算四个角的圆弧，中间区域直接跳过（`if !top && !bottom { continue }` 外层 + `if !left && !right { continue }` 内层），省掉约 90% 像素。

照片合成时**不混白**，而是取画布同位置背景色混合：

```rust
let bg = *canvas.get_pixel((pad + x).min(cw - 1), (pad + y).min(ch - 1));
px[c] = (px[c] * a + bg[c] * (1 - a)).round();
```

否则浅色背景上四角会泛出一圈白边。

### 6.2 投影

`shadow` 是相对强度（float 默认 6.0）：

```
off   = round(h * shadow / 260)
blur  = max(h * shadow / 130, 2)
```

半径 > 12 时按 `k = 4` 降采样画阴影再放大回原尺寸（`FilterType::Triangle`），全画布模糊会拖到几百毫秒。

### 6.3 模糊背景（float 的 `bg: "blur"`）

```
r = max(min(w,h) * 0.105 / 2, 8)
r > 16 时：缩到 1/4 → blur(r/4) → 放大回 (cw, ch)
否则：直接 blur(r)
最后整体乘 0.58 压暗，保证白字可读
```

实测把 1654 ms 压到 442 ms。

## 7. 元数据

### 7.1 字段映射

| `Meta` 字段 | EXIF tag |
|---|---|
| `make` / `model` | `Make` / `Model` |
| `lens` | `LensModel`（缺省回退 `LensInfo` / 机身镜头描述） |
| `focal` / `aperture` / `shutter` / `iso` | `FocalLength` / `FNumber` / `ExposureTime` / `PhotographicSensitivity` |
| `artist` | `Artist` |
| `date` | `DateTimeOriginal` → `2026.11.22` |
| `gps` | `GPSLatitude/Longitude` + Ref → `29.8426°N 118.2771°E` |

### 7.2 取值规则

- `by_num(num)` 遍历全部字段，**排除 GPS IFD**（`f.tag.context() != Context::Gps`）后按 tag 号匹配。GPS 的 `0x0001/0x0003` 与普通 IFD 撞号，不排除会读到错误值；但**不能只收 Tiff 上下文** —— FNumber / ExposureTime / ISO / FocalLength / LensModel 都在 Exif 子 IFD 里，过滤过严会全部读空。
- ASCII 字段取首条并去 NUL：`display_value()` 会把 NUL 填充切成多条用 `, ` 连接，直接拼接会出现 `A063Z" ,, ,, ,,` 这类乱码。
- 快门：`v >= 1` 时整数显示 `2s`、非整数保留一位小数 `1.3s`；`v < 1` 显示 `1/1600s`。
- 机型：`model_short()` 去掉厂商前缀与下划线（`NIKON Z5_2` → `Z5 II`）；`pretty_model()` 处理厂商特有的别名。

### 7.3 覆写

`Meta` 末尾有 `ov_model / ov_params / ov_artist / ov_gps: Option<String>`，由 GUI「文字覆写」写入。访问器 `model_raw()` / `author_text()` / `gps_text()` 优先返回覆写值；`model_short()` / `params()` 在覆写时原样返回（不剥品牌前缀）。留空即回落到 EXIF。

### 7.4 画幅

`orient_of(w, h)`：`w > h * 1.06` → landscape，`h > w * 1.06` → portrait，否则 square。模板的 `fits` 字段（`portrait` / `landscape` / `square`）用于 GUI 自动挑模板。

### 7.5 方向

`exif_orientation(path)` 读 `Orientation`（1–8），UI 与 CLI 的 `load_rgb` 都按 fliph / rotate180 / flipv / rotate90 / rotate270 组合旋转，再进入渲染。

### 7.6 EXIF 回写

导出时 `exif_write` 把原图的整个 EXIF TIFF 块原样搬进成品（相机 / 镜头 / 曝光 / ISO / 日期 / GPS / MakerNote / 缩略图都保留），只做一处修正：

- `Orientation` 置 1：像素在解码阶段已经转正，保留原值会导致看图软件二次旋转。

像素尺寸（IFD0 `ImageWidth/ImageLength`、Exif `PixelXDimension/YDimension`）保持原图数值，不随成品画布修改。

JPEG 在 SOI 后插入 `APP1 "Exif\0\0"` 段；PNG 在 IHDR 后插入 `eXIf` 块（含 CRC32）。文件先读前 512KB 找元数据，找不到再回退整文件，避免批量导出多一次完整 IO。可恢复导出还原裁切图时，EXIF 也会一并带回。

## 8. 可恢复导出

成品文件尾部追加一段索引，格式：

```
[成品 JPEG/PNG 字节][可选：原图字节][JSON 索引][JSON 长度 u32 LE][魔数 "YKFR1"]
```

两种模式：

| kind | 内容 | 体积代价 | 还原效果 |
|---|---|---|---|
| `full` | 原图原始字节（未压缩前） | +100% | 逐字节一致（sha256 相同） |
| `crop` | 裁切参数 `{pad, bar, ox, oy, ow, oh, cw, ch}` | ~100 字节 | 裁掉边框即可，PSNR ≈ 61 dB |

`restore()` 校验魔数与长度后切出原图；`read_crop()` 取索引，`crop_original()` 按 `ox/oy/ow/oh` 裁回。只有 `mat` / `strip` 且无 `shape` 裁切的模板可标 `restorable`（`layout_info()` 判定）。

索引用 `serde` 序列化（`FullTail` / `CropTail` + `#[serde(flatten)]`），模板名含引号也不会写坏。

## 9. 模板与持久化

### 9.1 `Tpl` 字段

| 字段 | 类型 | 说明 |
|---|---|---|
| `mode` | String | `mat` / `strip` / `float` / `overlay` / `side` / `corner` / `inset` / `panel` / `poster` |
| `bar` | f32 | 底栏占短边百分比（默认 12.0） |
| `ratio` | f32 | 留白占短边百分比（默认 4.0） |
| `layout` | String | `two` / `one` / `right` / `center` |
| `logo_pos` | String | `left` / `right` / `center` |
| `color` | String | `"r,g,b"` 底色 |
| `brand` | String | `auto` 或强制品牌 |
| `brand_size` | Option\<f32\> | 标识与字号倍率 |
| `logo_style` | Option\<String\> | `auto` / `badge` / `dot` / 字标 |
| `shape` | Option\<String\> | 裁切比例 `1:1` / `4:5` / `3:2` |
| `bg` | Option\<String\> | `blur` = 模糊背景（float） |
| `radius` | Option\<f32\> | 圆角占画布宽度百分比（float 默认 2.1） |
| `shadow` | Option\<f32\> | 投影强度（float 默认 6.0） |
| `third` | bool | 是否显示第三行（strip 默认不显示） |
| `desc` | Option\<String\> | 模板说明（左栏卡片副标题） |
| `off_model/param/sub/logo` | Option\<[f32;2]\> | 自由排版偏移（画布百分比） |
| `scale_model/param/sub/logo` | Option\<f32\> | 字号倍率（0.3–3.0） |
| `font` | Option\<String\> | **保留字段**：渲染层从不读取，`apply_overrides` 也不再写入（避免存出死字段） |
| `fits` | Option\<String\> | 建议画幅 |
| `show` | Option\<String\> | 模板自带的显示集合，如 `"logo"` / `"params"` / `"model,logo"`；为空则用全部开关；全关写 `"none"` |
| `palette_n` | Option\<usize\> | 色卡取色数量（None / 0 = 不画色卡） |
| `palette_shape` | Option\<String\> | `dot`（圆点）/ `square`（方块） |
| `palette_label` | Option\<String\> | `hex` / `none` |
| `poster_bg` | Option\<String\> | `solid` / `gradient` / `blur` |
| `poster_color2` | Option\<String\> | 渐变第二色 `"r,g,b"` |
| `poster_layout` | Option\<String\> | `stack` / `letterbox` / `split` |
| `poster_title` / `poster_subtitle` / `poster_footer` | Option\<String\> | 海报固定文案（可在右栏改） |
| `poster_deco` | Option\<String\> | `none` / `barcode` / `lines` / `dots` |

### 9.2 文件

| 文件 | 位置 | 内容 |
|---|---|---|
| `templates.json` | 项目根（`include_str!` 内嵌进二进制） | 50 个内置模板：边框 37（印象 5 / 白边 7 / 简约 4 / 卡片 4 / 水印 6 / 背景模糊 2 / 渐变叠字 1 / 经典白框 8）+ 画幅 3 + 色卡 5 + 海报 5 |
| `user_templates.json` | `data_dir()` | 用户模板，key 前缀 `my:` |
| `settings.json` | `data_dir()` | GUI 状态（见 §10.1） |
| `fonts/` | exe 同级 | 自定义字体 `.ttf` / `.otf` |

`data_dir()`：先看 exe 目录是否有 `templates.json`，没有则向上最多 4 层找；都找不到回落 exe 目录 —— 开发态（`rust/target/release`）与发布态写的是同一份配置。

模板排序 `tpl_rank()`：`模块下标 * 1000 + 模块内下标`。模块顺序见 `MODULES`（我的模板 / 边框 / 色卡 / 海报 / 画幅），模块内按 `ORDER` 数组下标，`my:` 保持字典序。`tpl_module()` 由 key 前缀派生（`square`/`portrait`/`landscape` 归「画幅」），`tpl_group()` 给出模块内的子分组名。

## 10. GUI 架构

### 10.1 状态

`App` 持有渲染与 UI 的全部可变状态，核心分四类：

| 类别 | 字段 |
|---|---|
| 模板与参数 | `templates`、`tpl_idx`、`module`、`bar`、`ratio`、`logo_pos`、`color`、`show[7]`、`off_*`、`scale_*`、`edit_target`、`font_name`、`palette_*`、`poster_*` |
| 文件与预览 | `files`、`file_idx`、`preview`、`preview_src`、`preview_fast`、`raw_tex`、`zoom`、`pan` |
| 缓存 | `thumbs`、`film`、`film_rx`/`film_gen`、`float_cache`、`float_cache_fast` |
| 交互与持久化 | `hist`/`hist_at`、`dirty`、`settings_dirty`、`last_save`、`lock_layout`、`interacting`、`need_hi_res` |

`settings.json` 字段：`dark`、`restore_mode`、`edit_target`、`font_name`、`show[7]`、`off_*[2]`、`scale_*`、`last_dir`、`tpl`、`out_format`、`quality`、`max_side`、`ov_model/params/artist/gps`、`lock_layout`，以及 `bar`/`ratio`/`radius`/`color`/`logo_pos`/`brand`/`logo_style`（均为 `Option`：旧设置文件缺字段时为 `None`，启动时跳过、不覆盖模板默认值）。写入按 500ms 节流；`last_save` 初始为「10 秒前」，保证首帧就落盘（reactive 模式下窗口静止不再触发 update）。

### 10.2 缓存层

| 缓存 | 策略 |
|---|---|
| 预览源 | 切图时一次解码，生成 1500px（`preview_src`）与 720px（`preview_fast`）两档，都用 `Arc<RgbImage>`，每帧只 clone 指针 |
| 预览纹理 | 单张 `TextureHandle`，尺寸变化用 `set()` 复用，不重建 |
| float 底图 | 按 `file_idx \| tpl_idx \| 几何指纹` 缓存，高清与 720 各一个槽位 |
| 缩略图 | key = `模板数 \| 字体 \| 主题`，变化即整批重建；换图也整批重建；每帧最多做 3 张，避免卡顿 |
| 胶片条 | 后台线程 rayon 并行解码，结果带 `(generation, 真实索引)` 回传，切目录后丢弃过期结果 |
| 字标图 | `trim_cache`：按路径缓存裁掉透明边的 `RgbaImage` |

### 10.3 交互状态机（预览）

```
每帧：
  dragging_now = ctx.dragged_id().is_some()
  zooming_now  = 距上次滚轮 < 200ms
  interacting  = dragging_now || zooming_now

  interacting  → dirty && 距上次 >= 16ms  → 渲一帧 720 档，标记 need_hi_res
  退出交互     → 计时 120ms 后渲一帧 1500 档，清标记
  静默         → dirty && 距上次 > 80ms   → 渲 1500 档
```

实测：拖动期 2 ms/帧，松手补高清 16–20 ms。

### 10.4 主题

`Pal` 是一组按 `dark` 分支取值的颜色常量（`bg` / `surface` / `card` / `line` / `dim` / `mute` / `track` / `border` / `btn` / `bar_track` / `hint` / `badge` …），业务代码不直接写 `Color32::from_rgb`。

窗口无系统装饰，靠 `clear_color()` 返回 `p.bg` 消除面板缝隙；滚动条用 `ScrollStyle::solid()`，主题切换靠 `theme_applied: Option<bool>` 判断（不能用 `visuals.dark_mode` 对比 —— 系统本身是浅色时整段会被跳过）。

### 10.5 撤销栈

`Snap` 记录模板相关参数（`tpl_idx`、`bar`、`ratio`、`radius`、`logo_pos`、`color`、`brand`、`logo_style`、`show`、`off_*`、`scale_*`、`edit_target`、`font_name`、`palette_*`、`poster_*`）。`track()` 在 `dirty` 帧调用：相等去重、500ms 内合并替换末尾、上限 100 步。

### 10.6 导出

`do_export(only_current)` 把任务丢进线程，`files.par_iter()` 逐张渲染编码，进度通过 `ExportMsg::Tick` 回主线程；`cancel: Arc<AtomicBool>` 支持随时中断。输出名 `stem_framed.jpg`，重名依次 `-2`、`-3`…，`scan_dir` 会跳过 `_framed` 结尾的成品，避免二次套框。

## 11. 性能

| 场景 | 数值 |
|---|---|
| 拖动文字块（float，720 档） | **2 ms/帧** |
| 松手补高清（1500 档，底图命中） | 16–17 ms |
| 首帧（底图冷启动，1500 档） | 165–260 ms |
| 1500px 单张 float 全量 | 334 ms |
| 720px 单张 float 全量 | 88 ms |
| 批量 40 张 2400×1600（rayon 8 线程） | 1.73 s |
| 24MP 单张导入（含预览） | 2.4 s |

优化手段：降采样模糊、四角圆角遮罩、`resize_fast`、`Arc` 共享预览源、float 底图缓存、rayon 并行批量、缩略图分批。

## 12. CLI

```
gleam-core --list                       列出模板
gleam-core --dump photo.jpg             打印 EXIF
gleam-core in.jpg out.jpg -t classic    单张
gleam-core -i 目录 -o 目录 -t classic    批量
```

| 参数 | 说明 |
|---|---|
| `-t` / `--tpl` / `--template` | 模板 key |
| `-i` | 输入文件或目录 |
| `-o` | 输出文件或目录（批量时按目录处理） |
| `--bar` / `--ratio` | 覆盖底栏 / 留白百分比 |
| `--hide` | 关闭显示项，如 `"gps,date,logo"`（认中文） |
| `--embed` | 导出并内嵌原图 |
| `--crop` | 导出并写裁切索引 |
| `--restore` | 从成品取回原图 |

## 13. 构建

```powershell
. .\toolchain\env.ps1            # 隔离的 rustup + cargo + w64devkit
cd rust;      cargo build --release --workspace
cd rust;      cargo build --release -p gleam-ui
```

- 目标三元组 `x86_64-pc-windows-gnu`（GNU ld 不认非 ASCII 路径，工程目录必须全英文）
- GCC 16 缺 `libgcc_eh.a` 时，复制 `libgcc.a` 为该名字即可
- 编译限流 `jobs = 3`、`lto = "thin"`、`codegen-units = 4`：编译时间减半，运行性能损失 1–3%

## 14. 已知限制

- 品牌字标依赖 `assets/logo_png/` 里的 PNG，缺图时回落纯文字
- `overlay` 不参与「可恢复」导出（渐变不可逆）
- `shape` 裁切的模板只能靠内嵌原图还原，不能用裁切索引
- 批量导出为单线程任务队列 + rayon 内部并行，超大目录（>2000 张）建议分批
- GUI 仅在 Windows 上验证（依赖 `DwmSetWindowAttribute` 与系统字体路径）

## 15. 变更要点

| 版本 | 变化 |
|---|---|
| v1 | 渲染核 + CLI：四种版式、17 模板、可恢复导出 |
| v2 | egui GUI：日夜主题、自由排版、自定义模板、字体导入、撤销重做 |
| v3 | 模块拆分（theme / util / cache / export / panels）、颜色收口、预览 720/1500 双档、float 底图缓存 |

### v1.1.0
- 新增三种版式：`side`（侧栏 + 参数胶囊）、`corner`（四线参数）、`inset`（细白边 + 压字），参考手机端水印 App 的 8 组 31 套模板。
- 新增 8 套内置模板（总数 17 → 25）：`imp-left` / `imp-right` / `imp-narrow` / `edge-brand` / `edge-param` / `corner-param` / `card-logo` / `card-param`。
- `Tpl.show` 字段：模板可自带显示集合，CLI 与 GUI 共用同一解析（`Show::only`）。
- 左栏按 `tpl_group()` 分组显示（我的模板 / 印象边框 / 白边边框 / 简约边框 / 卡片边框 / 经典边框）。

### v1.3.0
- **功能模块**：左栏两级导航（模块胶囊 → 子分组 → 模板卡片），模块 = 我的模板 / 边框 / 色卡 / 海报 / 画幅；`module` 由选中模板派生。
- **两种新模式**：`panel`（模糊背景 + 居中色卡面板）、`poster`（stack / letterbox / split + 文案 + 装饰）。
- **10 套新模板**：色卡 5（`color-*`）、海报 5（`poster-*`）；画幅 3 套从边框拆出独立成模块；新增 `mat-left`（德式左对齐，与 `mat-right` 镜像）。
- **边框整理**：删 4 套真重复（`clean` / `strip-one` / `frost` / `paper`），`sig-*` 并入白边边框，`brand-strip*` 归入水印边框，「留白边框」改名「背景模糊」，「经典边框」拆成「经典白框 / 渐变叠字」。内置模板 43 → 53。
- **自定义能力全覆盖**：`off_*` / `scale_*` / `show` 七项 / `ov_*` 在全部 10 种模式生效（含 side / corner / inset）；`caps_of()` 按模板置灰不生效的控件；`ratio` 滑条上限按版式给（side、poster split 为 45%）。
- **修复**：启动按选中模板同步参数；缩略图套用模板 `show`；导出「裁切 + 最长边缩放」不再写坏还原索引；`Show::to_csv()` 全关写 `"none"`；`Tpl.font` 不再写入（渲染层从不读取）。
- **持久化**：尺寸 / 配色 / 标识位置（`bar`/`ratio`/`radius`/`color`/`logo_pos`/`brand`/`logo_style`）跨次启动恢复，旧设置文件缺字段时跳过。

### v1.3.1
- **修复导出丢元数据**：成品图写回原图完整 EXIF（相机 / 镜头 / 曝光 / ISO / 日期 / GPS / MakerNote / 缩略图），Windows 属性面板与 exiftool 可完整读取。
- 方向 `Orientation` 自动置 1（像素已转正）；其余 EXIF 字段（含像素尺寸）保持原图数值。
- JPEG 写 APP1、PNG 写 eXIf；裁切还原图同样带 EXIF；CLI 与 GUI 共用同一实现。

## 16. 功能模块与参数生效

### 16.1 模块导航

左栏两级：模块胶囊（`MODULES`，带模板计数）→ 模块内子分组（`tpl_group()`）→ 模板卡片。`module` 由选中模板单向派生（`sync_module()`），所有会改 `tpl_idx` 的路径（点击、删除、重命名、撤销、自动适配画幅、键盘上下键）都会同步它，保证列表与选中项一致。搜索时跨模块找；切换模块会清空搜索；↑↓ 只在当前可见列表内移动。

### 16.2 参数语义名

同一个字段在不同版式含义不同，右栏按模板给语义名（`bar_label()` / `ratio_label()`）：

| 字段 | side | inset | poster | 其它 |
|---|---|---|---|---|
| `bar` | 照片留白 | — | 底部带 / 黑边高 | 底栏 / 渐变高 |
| `ratio` | 侧栏宽 | 白边 | 四周留白 / 票根宽 | 留白 |

### 16.3 控件生效置灰（`caps_of`）

右栏每个控件是否可用由 `caps_of(&Tpl)` 决定，与 `render.rs` 各 `render_*` 实际读取的字段一一对应；不生效的控件置灰并给一行说明，避免「能拖但没反应」。要点：corner 不吃 `bar`/`ratio`/`color`/`logo_pos`；panel 不吃 `bar`/`ratio`/`color`/`logo_pos`；poster 的 `split` 不吃 `bar`、`letterbox` 不吃 `ratio`；strip 的副行只有 `third=true` 才画；float 的 `bg="blur"` 时底色不参与。

`ratio` 滑条上限按版式给：side 与 poster `split` 为 45%（侧栏 / 票根宽度占比），其余 12%。egui 的 `Slider` 默认 `SliderClamping::Always` 会把越界值每帧写回，所以上限必须覆盖模板取值，否则模板一选中就被静默钳成上限。

### 16.4 自定义能力覆盖范围

`off_model/param/sub/logo`（拖动）、`scale_*`（字号 / 图标倍率）、`show` 七项开关、`ov_*` 文字覆写在**全部**版式生效（mat / strip / float / overlay / side / corner / inset / panel / poster）。文字块统一走 `draw_text_block()`（panel / poster 共用），自带横向 `fit_size` + `truncate_to` 与纵向底边界，放不下整行跳过而不是被裁一半。拖动限幅 ±50%，滑条范围 ±40%。

---

## 17. 多图拼图（collage.rs / collage_ui.rs）

与单图相框**完全解耦**：`render.rs` 一行未改，拼图有独立的数据结构、渲染函数与 UI 工作台，靠顶栏「相框 | 拼图 | 修图」切换（`Ctrl+1` / `Ctrl+2`）。

### 17.1 数据结构

```rust
pub enum CollageAspect { Square1x1, Portrait3x4, Portrait4x5, Story9x16,
                         Landscape16x9, LongVertical, LongHorizontal }
pub struct SlotRect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }   // 归一化 0..1
pub struct CollageLayout { pub id: String, pub name: String, pub group: String,
                           pub slots: Vec<SlotRect> }
pub struct CollageSlotState { pub photo_idx: Option<usize>, pub pan: (f32, f32),
                              pub zoom: f32, pub rot: u8 }               // zoom 1.0..4.0, rot 0..=3
pub struct CollageConfig { pub aspect: CollageAspect, pub outer_pad: f32,
                           pub gutter: f32, pub radius: f32, pub bg_color: [u8; 3] }
```

### 17.2 内置版式（14 个）

| 分组 | id | 说明 |
|---|---|---|
| 2 图 | `c2-lr` / `c2-tb` / `c2-l1` | 左右等分 / 上下等分 / 左大右小 2:1 |
| 3 图 | `c3-cols` / `c3-l1-r2` / `c3-t1-b2` / `c3-r1` | 三列 / 左一右二 / 上一下二 / 右一竖三 |
| 4 图 | `c4-grid` / `c4-l1-r3` / `c2-l2` | 2×2 / 左一右三 / 左上大 |
| 6 图 | `c6-3x2` | 3 列 2 行 |
| 9 图 | `c9-grid` | 3×3 |
| 长图 | `long-v` / `long-h` | 竖拼 / 横拼，按原图比例自适应 |

### 17.3 画布几何

固定画幅：

```
min_side = min(target_w, target_h)
pad      = round(min_side * outer_pad / 100)
gut      = round(min_side * gutter  / 100)
inner_w  = target_w - 2*pad,  inner_h = target_h - 2*pad
第 i 格  sx = pad + s.x*inner_w + gut/2      （内部缝隙由 gutter 平分）
         sy = pad + s.y*inner_h + gut/2
         sw = s.w*inner_w - gut,  sh = s.h*inner_h - gut
radius_px = round(min(target_w, target_h) * radius / 100)
```

`target_long_edge` 只决定最长边像素（预览 1200、导出 4096），内部比例全用相对量，所以预览与导出完全同构。

长图（`long-v` / `long-h`）不用 `slots` 的归一化矩形，改用累计布局：

```
n 张图 → 统一宽 inner_w（竖拼）或统一高 inner_h（横拼）
每段高 hi = inner_w * img_h / img_w         （竖拼，横拼同理）
total = Σhi + gut*(n-1)
canvas = (inner_w + 2*pad) × (total + 2*pad)
```

圆角只作用于首段与末段的两侧外角（`round_corners_rect` 按位置挑角），中间接缝保持直角 —— 视觉上是一整条带，而不是一节一节。

### 17.4 单格绘制

```
1) rot：rotate90 / 180 / 270（u8 → 逆时针 90° 的倍数）
2) cover：先按 zoom 放大源图，再以 pan 的百分比为偏移居中裁到目标宽高比（永不露白）
3) resize：fast_image_resize 5 的 Convolution(Lanczos3) 从源矩形直接缩到 sw×sh
4) paste：按 radius_px 生成抗锯齿圆角 mask（只在四角算 alpha），贴入目标矩形
空位 → 填 [236,236,239] 浅灰占位
```

### 17.5 UI 工作台

- `CollageState { layout_id, slots, cfg, dirty, selected, tex, tex_key, cache, out_size }`，`cache: HashMap<usize, Arc<DynamicImage>>` 按文件索引缓存解码结果（长边 >1400 先缩），换目录时 `purge_cache()`。
- 画布只渲 `target_long_edge = 1200` 的预览，用 `signature()`（版式 | 画幅 | 间距 | 圆角 | 底色 | 每格 photo/pan/zoom/rot）做键，`dirty || tex.is_none()` 才重渲染并 `load_texture("collage")`。
- 版式卡片用 `LayoutGlyph`：`bars: &[(f32,f32,f32,f32)]` 归一化矩形，`draw_glyph()` 先铺 `p.track` 圆角底，再按 bars 填白/深色块，选中态换 `ACCENT` —— 零图片资源，60×60 卡片。
- 导出 `do_export_collage()`：后台线程 `image::open` 原图 → `render_collage`（固定画幅 4096、长图 2000）→ `RgbImage::save`，复用 `uniq_out(dir, "拼图", "jpg")` 防重名，结果写 `Arc<Mutex<String>>` 由主线程读进状态栏。**不写 `embed.rs` 的裁切索引**（那是单图相框的能力）。
- `util.rs::scan_dir` 过滤 `stem.starts_with("拼图")`，避免成品被当输入二次拼接（与 `_framed` 同理）。

## 18. 色彩管理（icc.rs）

### 18.1 目标色域
导出颜色空间是一个三选一枚举，UI / settings.json / CLI 共用同一套 key：

| 枚举 | key | 语义 |
|---|---|---|
| `OutputColorSpace::KeepOriginal` | `keep`（默认） | 保留源图 ICC，像素零改动 |
| `OutputColorSpace::DisplayP3` | `p3` | 转到 Display P3 广色域并嵌入 P3 ICC |
| `OutputColorSpace::Srgb` | `srgb` | 转到 sRGB 并嵌入标准 sRGB ICC |

`from_key` 兼容 `"display-p3"` / `"s-rgb"` 等写法，未知值一律回落 `keep`，因此旧版 `settings.json` 可以直接读。

### 18.2 ICC 字节从哪来
不内置二进制 profile，全部在运行时由 `moxcms`（纯 Rust，零 C 依赖）构造后序列化：

```rust
let prof = match space { DisplayP3 => ColorProfile::new_display_p3(), Srgb => ColorProfile::new_srgb(), _ => return None };
prof.encode().ok()   // 实测 sRGB 612 B、Display P3 598 B
```

`builtin_icc_bytes(space)` 就是这层缓存入口。

### 18.3 像素转换
`convert_rgb8(img, src_icc, target) -> (RgbImage, Option<Vec<u8>>)`：

1. `target == KeepOriginal` 时直接返回原像素 + 源 ICC（零损耗直通，不再经过任何矩阵）。
2. 源 ICC 缺失或解析失败，按 sRGB 处理（绝大多数 JPEG 缺 ICC 时的正确假设）。
3. 8-bit 源先扩到 16-bit（`v * 257`），交给 `create_transform_16bit(..., RenderingIntent::Perceptual)` 的 `Transform16BitExecutor`，结束后 `(v + 128) / 257` 收窄回 8-bit —— 避免 8-bit 端点的量化断层。
4. 任何一步返回 `Err` 都回落原图，保证导出永不因为色彩管理失败。

### 18.4 PNG `iCCP` 与 JPEG `APP2`
PNG 的 ICC 存在 `iCCP` 块里，结构是 `profile_name \0 method(0) zlib(icc_bytes)`：

- `icc_to_png_chunk(raw)`：固定块名 `ICC Profile`、method 写 0、`flate2::write::ZlibEncoder` 压缩。
- `png_chunk_to_icc(chunk)`：找第一个 NUL 定出 profile 名，校验 method 必须为 0，`ZlibDecoder` 解压。

`attach_icc` 统一入口会先把已有 payload 归一到裸字节（`IccPayload::to_raw()`），再按目标格式重新编块，因此 **JPG → PNG、PNG → JPG 都不会丢 ICC**（早年版本只在同格式时透传，跨格式会掉）。

### 18.5 三个工作台的接线
| 工作台 | 接入点 | 行为 |
|---|---|---|
| 相框 | `export.rs::encode_out(..., cs)` | 非 `keep` 时先 `convert_rgb8`，再按结果写 ICC；`keep` 时沿用源文件 ICC 原样透传 |
| 拼图 | `collage_ui.rs::do_export_collage` | 导出前收集所有入画照片的 ICC，`unify_collage_images` 决定是否需要一个共同目标 |
| 修图 | `develop_ui.rs::do_export_develop` | f32 线性管线出图后按 `cs` 转换，再写 ICC |

拼图的统一策略（`unify_collage_images`）：

- 所有照片 ICC 完全一致，且目标为 `keep` → 返回 `(false, 共同 ICC)`，**不做任何像素转换**，只把共同 ICC 写进成品。
- 存在缺失或互不相同，且目标为 `keep` → 以 Display P3 为统一目标（避免降级到 sRGB 丢掉广色域信息）。
- 明确指定 `p3` / `srgb` → 以指定值为统一目标。

### 18.6 验证
- 单元测试 4 条：`png_chunk_roundtrip_is_lossless`、`keep_original_is_passthrough`、`p3_to_srgb_maps_pixels`、`same_space_collage_needs_no_transform`。
- 相框 headless 导出实测：`keep+jpg` 沿用源 588 B sRGB、`p3+jpg` 598 B Display P3、`srgb+jpg` 612 B sRGB IEC61966-2.1、`p3+png` 598 B Display P3（跨格式写入 iCCP）。
- 拼图实测：混色域（一图有 sRGB ICC、一图无）+ `keep` → 统一 Display P3；两张都无 ICC + `keep` → 产物 ICC 为 0 B（零转换直通）。
