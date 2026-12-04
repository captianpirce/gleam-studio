# 映框TT 技术档案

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
| `rust/src/render.rs` | ~1070 | 四种版式、字号、对齐、品牌标识、圆角/投影/模糊、模板读写 |
| `rust/src/meta.rs` | ~230 | EXIF → `Meta`，格式化机型/参数/位置 |
| `rust/src/embed.rs` | ~180 | 可恢复导出（内嵌原图 / 裁切索引） |
| `rust/src/main.rs` | ~330 | CLI |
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
col = round(w * ratio / 100)          // ratio 默认 26，即侧栏占宽度百分比
logo_pos == "right" → 栏在右侧，照片占 [0, w-col)；否则栏在左
照片：cover 到剩余区域（resize_fast 后居中裁切）
栏内：字标在栏高 0.30 处；胶囊从 0.42 起，每个 cap_h = short * 0.042，圆角 cap_h/2，左字右值
底部：机型居中，位于栏高 0.86 处
```

胶囊内容来自 `cap_items()`：`f/{aperture}`、`ISO {iso}`、`S/{shutter}`；三者都为空时回落到 `sub_line()` 一行。

### 2.6 corner（细白边 + 四角参数）

```
margin = round(short * ratio / 100)   // ratio 默认 3.2
照片：cover 到 (w-2*margin, h-2*margin)，居中，四周铺白
参数四行：focal / aperture / shutter / "ISO {iso}"
位置：logo_pos = left-top / left-bottom / right-top / right-bottom（默认 left-bottom）
画法：draw_outlined —— 先四向偏移 0.045*size 画深色描边，再画白字
```

### 2.7 inset（细白边 + 文字压照片底部）

```
pad = round(short * ratio / 100)      // ratio 默认 1.6，接近手机端的 1.5% 白边
整图铺白 → 照片 cover 到内框
文字：底部居中，压在照片上
  show.logo  → 画品牌字标（白字描边）
  show.model → 画机型
  否则       → 画 m.params()
```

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
| side | `short * 0.0230` | 胶囊 `cap_h * 0.42` | `short * 0.0155` | `short * 0.0230` |
| corner | — | `short * 0.0210` | — | — |
| inset | `short * 0.0215` | `short * 0.0175` | — | `short * 0.0240` |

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
| `mode` | String | `mat` / `strip` / `float` / `overlay` / `side` / `corner` / `inset` |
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
| `font` | Option\<String\> | 字体名（对应 `FONTS` 表或 `fonts/` 目录） |
| `fits` | Option\<String\> | 建议画幅 |
| `show` | Option\<String\> | 模板自带的显示集合，如 `"logo"` / `"params"` / `"model,logo"`；为空则用全部开关 |

### 9.2 文件

| 文件 | 位置 | 内容 |
|---|---|---|
| `templates.json` | 项目根（`include_str!` 内嵌进二进制） | 43 个内置模板（经典 17 + 表情/白边/四角/卡片/水印/签名/留白 26） |
| `user_templates.json` | `data_dir()` | 用户模板，key 前缀 `my:` |
| `settings.json` | `data_dir()` | GUI 状态（见 §10.1） |
| `fonts/` | exe 同级 | 自定义字体 `.ttf` / `.otf` |

`data_dir()`：先看 exe 目录是否有 `templates.json`，没有则向上最多 4 层找；都找不到回落 exe 目录 —— 开发态（`rust/ui/target/release`）与发布态写的是同一份配置。

模板排序 `tpl_rank()`：`my:` 前缀排 0（置顶），内置按 `ORDER` 数组下标 `100 + i`。

## 10. GUI 架构

### 10.1 状态

`App` 持有渲染与 UI 的全部可变状态，核心分四类：

| 类别 | 字段 |
|---|---|
| 模板与参数 | `templates`、`tpl_idx`、`bar`、`ratio`、`logo_pos`、`color`、`show[7]`、`off_*`、`scale_*`、`edit_target`、`font_name` |
| 文件与预览 | `files`、`file_idx`、`preview`、`preview_src`、`preview_fast`、`raw_tex`、`zoom`、`pan` |
| 缓存 | `thumbs`、`film`、`film_rx`/`film_gen`、`float_cache`、`float_cache_fast` |
| 交互与持久化 | `hist`/`hist_at`、`dirty`、`settings_dirty`、`last_save`、`lock_layout`、`interacting`、`need_hi_res` |

`settings.json` 字段：`dark`、`restore_mode`、`edit_target`、`font_name`、`show[7]`、`off_*[2]`、`scale_*`、`last_dir`、`tpl`、`out_format`、`quality`、`max_side`、`ov_model/params/artist/gps`、`lock_layout`。写入按 500ms 节流；`last_save` 初始为「10 秒前」，保证首帧就落盘（reactive 模式下窗口静止不再触发 update）。

### 10.2 缓存层

| 缓存 | 策略 |
|---|---|
| 预览源 | 切图时一次解码，生成 1500px（`preview_src`）与 720px（`preview_fast`）两档，都用 `Arc<RgbImage>`，每帧只 clone 指针 |
| 预览纹理 | 单张 `TextureHandle`，尺寸变化用 `set()` 复用，不重建 |
| float 底图 | 按 `file_idx \| tpl_idx \| 几何指纹` 缓存，高清与 720 各一个槽位 |
| 缩略图 | key = `模板数 \| 字体 \| 主题`，变化即整批重建；每帧最多做 3 张，避免卡顿 |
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

`Snap` 记录模板相关参数（`tpl_idx`、`bar`、`ratio`、`logo_pos`、`color`、`show`、`off_*`、`scale_*`、`edit_target`、`font_name`）。`track()` 在 `dirty` 帧调用：相等去重、500ms 内合并替换末尾、上限 100 步。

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
yingkuang-core --list                       列出模板
yingkuang-core --dump photo.jpg             打印 EXIF
yingkuang-core in.jpg out.jpg -t classic    单张
yingkuang-core -i 目录 -o 目录 -t classic    批量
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
cd rust;      cargo build --release
cd rust\ui;   cargo build --release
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
