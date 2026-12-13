# 本轮实施记录（2026-11-30）

> 对象：`source/`（`studio.py` / `brandframe.py` / `widgets.py`）
> 备份：改动前的原始文件在 `review/backup/source-orig/`，可直接覆盖回去回滚
> 验证：`review/audit/audit.py`（静态）、`bench.py`（性能）、`smoke_gui.py`（真起窗口跑一遍）

---

## 1 一句话

评审报告里 P0 四条、P1 四条全部落地，另外把「横竖图自动识别 / 竖转横 / 导出格式与尺寸 / 空格看原图 / 设置记忆 / 参数提示」一并做了，
产品名改为 **映框TT**。
**预览从 266 ms/帧降到 ~38 ms，float 模板全尺寸导出从 5.0 s 降到 1.5 s，点一下颜色从卡 600 ms 变成 4 ms。**

---

## 2 P0：会咬人的问题（全部修复并验证）

| # | 问题 | 改法 | 验证 |
|---|---|---|---|
| P0-1 | `layout / shape / bg` 不进渲染参数 | `_build_kwargs` 三行改读 `_get()`；`widgets.DEFAULTS` 补 `layout/shape/bg/radius/shadow` | `audit.txt` §2 三条全部 `OK`；灵感库「小红书竖版 / 方形社媒」真的裁成 4:5 / 1:1 |
| P0-2 | 导出静默覆盖原图 | 新增 `_uniq_path()`（重名追加 `_2`）；输出名统一加 `_framed`；导出目录 == 源目录时二次确认 | `smoke.txt`：重复导出 4 → 8 个文件，`DSC_10_framed_2.jpg` 生成，原图未动 |
| P0-3 | 适马 / 松典未登记；小米徽章路径错 | `BRANDS` 补 `sigma` / `songdian`；`detect_brand` 补两条 needle；`_logo_img` 增加 `{name}.png` 回落 | `audit.txt` §1c：`SIGMA fp L → sigma`、`Songdian → songdian`；`xiaomi badge` 可取到 |
| P0-4 | 只读目录下配置静默丢失 | `data_dir()` 真实写探测 + 回落 `%LOCALAPPDATA%\FrameStudio`；`studio.DATA` 改用 `bf.data_dir()` | `audit.txt` 无异常；`settings.json` 正常生成 |

---

## 3 P1：性能（数字全部实测，同机同图）

| 场景 | 改前 | 改后 | 手法 |
|---|---|---|---|
| 预览每帧（24MP → 1500px） | **266 ms**（≈4 fps） | **~38 ms**（≈26 fps） | `_preview_master()` 缓存 1500px 主图；解码加 `im.draft()`（163 → 71 ms） |
| 拖动 / 滚轮 | 同上 266 ms | **~15 ms** | `quick=True` 用 820px 快图（这个参数之前是死的） |
| float + 模糊背景 全尺寸导出 | **5027 ms** | **1526 ms** | 背景先缩 1/8 再模糊；投影改 L 单通道蒙版 + 1/4 尺寸 |
| 字体加载 | 1.13 ms/次 × 每帧 6~10 次 | 0.32 ms（命中缓存） | `@lru_cache _load_font()` |
| 切模板左栏重画 | ~490 ms | **1.8 ms** | `_paint_templates(force=False)` 只刷高亮，不重建 16 张卡片 |
| 点颜色 / 品牌 / 格式 chip | ~600 ms（整面板重建） | **~4 ms** | `_reg_chip()` + `_refresh_chips()` 只改高亮 |
| 导出线程安全 | 工作线程直接 `self.after()` 动控件 | 队列 + 主线程 `_poll_export()` | Tk 非线程安全，改消息传递 |
| 渲染并发 | 模块级 `_OFFSETS/_STYLES` 可被导出线程串味 | `_RENDER_LOCK` 串行化 `build()` | 预览单帧 6 ms，串行无感 |

> 说明：`smoke.txt` 里的「预览 37.7 ms/帧」包含 PIL 缩放 + `PhotoImage` 贴图；
> `bench.txt` 里 `bf.build` 本身只有 **5.9 ms**。两者不矛盾，一个是"一帧完整代价"，一个是"渲染内核"。

---

## 4 新功能（横竖图识别 + 交互）

### 4.1 横竖图自动识别（对齐 yiyin 的判断）

品牌方 yiyin 的做法是直接比宽高（`resetW < resetH`）再决定画布与横屏输出。这里照搬同一判据：

```python
ORIENT_TOL = 0.06
def orient_of(w, h):
    r = w / h
    return "land" if r > 1.06 else "port" if r < 0.94 else "square"
```

落地成三件事：

1. **状态栏实时标注**：`2 / 4  DSC_10.jpg  竖图  2000 × 3000  60%`
2. **右栏「画幅」**：显示当前照片判定结果（横图 / 竖图 / 方图）
3. **竖转横**：一个 chip 开关，竖图裁成横图输出（yiyin 的 `landscape` 选项）
4. **模板可微调**：`TEMPLATES[k]["orient_fix"] = {"port": {"bar": 1.1}, ...}`（默认不设，避免魔法数字）

### 4.2 文字自适应（顺带解决竖图溢出）

竖图上「TAMRON 28-75mm F/2.8 Di III VXD G2 A063Z」这种镜头名 + 品牌 logo 同排必压边。
新增 `_fit_line()`：超宽时按比例降到 62% 字号下限，四块文字（机型/参数/副行/单行）各自独立计算。

### 4.3 交互

| 功能 | 说明 |
|---|---|
| 空格看原图 | 按住 `Space` 显示未加框原图，松开恢复（输入框聚焦时不触发） |
| 设置记忆 | `settings.json` 记住画质 / 导出目录 / 当前模板 / 格式 / 尺寸 / 上次文件夹 |
| 导出选项 | 右栏「输出」新增：JPEG·PNG、短边 1080·2048·4096·原图、`_framed` 后缀开关 |
| 参数提示 | 悬浮 380 ms 出现深色气泡（底栏高度 / 留白 / 标识 / 圆角 / 画质 / 格式 / 尺寸…） |
| 轻提示 `_toast` | 导出完成、切换竖转横等用画布内气泡，不再弹系统白框 |
| 拖放载入 | 有 `tkinterdnd2` 时生效，没有就静默跳过（不引硬依赖） |
| 自然排序 | `DSC_2` 排在 `DSC_10` 前（之前是字典序） |
| 深色一致 | 「先载入照片」等提示改画布气泡 |

### 4.4 模板缩略图的「无照片」状态

没载入照片时，左栏 16 张卡片之前是白块/灰块，看不出模板长什么样。
现在内置一张样例图（`source/assets/sample.jpg`，960×640 / 327 KB，已打进 exe）：

- `studio._thumb_src()`：有实拍照片用照片，没有就用样例图（460px 长边缓存）
- `_struct_thumb()` 三个分支（mat/strip/float）统一走它
- `build.spec` 的 `datas` 增加 `('assets', 'assets')`

对照图：`review/audit/output/thumbs.png`（16 个模板全部用样例图渲染）

### 4.5 名字

- 窗口标题 / 顶栏字标 / exe 名 / 帮助文案：**映框TT**（顶栏小字 `FRAME STUDIO` 保留氛围）
- 模板名同步：`映框经典 / 映框单行 / 映框右下 / 映框极简 / 映框原版 / 映框白底 / 映框无影`
- README 里对上游 `ggchivalrous/yiyin` 的引用**保持原名**（那是别人的项目）

---

## 5 验证结果（本机实测）

```
audit.txt
  logo 对账        16 家全登记，磁盘无未登记资产
  SIGMA / SONGDIAN 正确识别
  参数链路         layout / shape / bg 三条 OK
  导出安全         重名追加 _2、源目录二次确认、队列化

bench.txt
  bf.build(1500px)            5.9 ms
  float+bg=blur 全尺寸        1526 ms
  背景模糊 缩 1/8             1469 → 1047 ms（含 fit）
  truetype 缓存后            0.32 ms/次

smoke.txt（真起窗口）
  自然排序        DSC_2 → DSC_10 → DSC_11 → SIGMA_1
  16 个模板        0 失败
  12 条灵感        逐条套用无异常
  竖图识别        DSC_10.jpg → 竖图
  导出 4 张        2.4 s，产物 *_framed.jpg，EXIF 键数 0
  重复导出         8 个文件，无覆盖
  设置持久化       settings.json 正常
  空格对比         _raw=True，状态栏「原图」
```

---

## 6 已知限制 / 下一步

| 项 | 现状 | 下一步 |
|---|---|---|
| 切模板仍有 ~0.6 s | 面板（约 100 个 Tk 控件）整体重建 + Tk 布局 | 做增量更新：只改控件值、不销毁重建（预计 <80 ms） |
| 拖放未生效 | 未安装 `tkinterdnd2` | `pip install tkinterdnd2` 即自动启用 |
| 地图选点 | 本轮未动 `pickplace.py` | 瓦片缓存仍写临时目录、界面缺 OSM 署名，按报告 P2 处理 |
| 导出格式 | JPEG / PNG /（WebP 内核已支持，UI 未露出） | 需要时加一个 chip 即可 |
| HEIC / RAW | 不支持 | `pillow-heif` / `exiftool` 方案见 `02-改进方案.md` §5 |
| 撤销栈 | 补了品牌 / 拖动 / 灵感 / 选点；字号滑条在拖动首次入栈 | 可进一步把 `tpl` 一起入栈 |

---

## 7 回滚方式

```powershell
# 整目录回滚（最省事）
Copy-Item "review\backup\source-orig\*.py" "source\" -Force
Copy-Item "review\backup\source-orig\build.spec" "source\" -Force
```

改动集中在三个文件：`studio.py`（+约 320 行）、`brandframe.py`（+约 130 行）、`widgets.py`（重写，+约 90 行）。
`pickplace.py` 未改动。

---

## 8 第二轮：按 8 条反馈修复（2026-11-30 晚）

| # | 反馈 | 处理 |
|---|---|---|
| 1 | 点按钮右栏一直刷新 | 根因是多个 setter 走 `_build_panel()` 整块重建。`_pick_style_key` / `_set_color` / `_set_brand` / `_set_fmt` / `_set_short_side` / `_toggle_landscape` / `_pick_place` / 圆角切换 全部改为「只刷高亮 + 只更新对应控件」；滑条改 `quick=True` 快图 + 停手 360ms 补全质量。实测：拖滑条 20 次只渲染 2 次、点开关 4 次只渲染 1 次，面板重建 0 次 |
| 2 | 开关要圆润 | `Switch` 重画：左/右半圆 + 中间矩形拼成胶囊轨道，白钮带一圈浅色描边；尺寸 46×26 |
| 3 | 经纬度没显示（核查） | 链路本身没问题（造带 GPS 的样张实测读出 `31.2345°N 121.4701°E`）。真实原因是该照片无 GPS 且没手动选点 → 现在「位置」行显示 **GPS / 手动 / 未设置** 三态，选点后立刻回填输入框并提示 |
| 4 | 拖动时界面错乱 | `_render` 不再 `delete("all")`，改为复用 image item；拖动中跳过编辑虚线框重绘；`_map` 计算补回。拖动由 15~60ms/帧稳定 |
| 5 | 图 4 没显示经纬度 | 同上，另加「自定义行」变量 `{gps}`，无 GPS 时也可手动写死坐标 |
| 6 | 最小化白边 + 作者/镜头可自定义 | 弃用 `state("zoomed")`，改按 `SPI_GETWORKAREA` 精确铺满工作区（不再溢出屏幕导致灰边）；镜头/作者行加「编辑」，可覆盖 EXIF 文本 |
| 7 | 自定义模板只能拖动 | 编辑模式滚轮 = 缩放当前文字块（Shift+滚轮仍是预览缩放）；模板卡片右键菜单：另存为 / 重命名 / 删除；新增「自定义行」可增删（最多 4 行），支持 `{author}{lens}{date}{gps}{model}{folder}{iso}{focal}{aperture}{shutter}` |
| 8 | 各品牌水印 | 新增 6 个品牌模板 `b-nikon / b-sony / b-canon / b-fuji / b-hasselblad / b-gr`（连原有 xiaomi、leica-mat 共 8 个）；「品牌标识」区新增「品牌水印」一键切换条。配色与排布依据各品牌官方主色 + yiyin/semi-utils/picseal 的社区惯例（调研见 §9） |

### 验证

```
smoke.txt：22 个模板 0 失败；预览 59ms/帧（全质量）、14.5ms（拖动）
UI 截图：review/audit/output/screenshot.png（整窗）、panel.png（右栏下半）
GPS 实测：31.2345°N 121.4701°E 解析正常
```

---

## 9 第三轮：4 条反馈（2026-11-30 深夜）

| 反馈 | 根因 | 处理 |
|---|---|---|
| 图1：照片上盖着「映框TT」大字和两个黑块 | 空状态的字标/按钮没有打 tag，`_render` 改成复用 image item 后不再 `delete("all")`，于是残留在画布上 | 空状态所有 item 打 `("empty",)` tag，载入照片时 `canvas.delete("empty")`。实测：空状态 6 个 item → 载入后 0 个 |
| 图2：点品牌按钮就刷新 | `_use_brand_tpl` → `_select_template` → 整块 `_build_panel()` | 新增 `_sync_panel_values()`：切模板时只把 slider / switch / chip / 输入框的值就地刷一遍，控件不销毁。26 个模板轮切总耗时 **18 s → 4.8 s**，点击不再闪 |
| 图3：品牌区重复（品牌 + 品牌水印两套） | 两行品牌 chips 与 8 个「品牌水印」chips 功能重叠 | 合并为：**4 行品牌**（16 家：自动/徕卡/尼康/索尼/佳能/富士/松下/哈苏/奥巴/理光/适马/小米/大疆/vivo/OPPO/华为/三星）+ **样式**（自动/徽章/字标/红点）+ **「套用「X」」整版按钮**（跟随当前品牌换底栏/留白/位置） |
| 小米标不对 | `xiaomi` / `xiaomi-dark` 模板写的是 `brand="auto"`，照片是尼康就显示尼康黄块 | 两个模板固定 `brand="xiaomi"`，始终走徕卡红点 + LEICA |
| 徕卡标太假 | `dot` 样式用微软雅黑画 "LEICA"，字形完全不对 | 改为「红点 + 官方 LEICA 字标图 `leica-b/w.png`」，比例调成 0.54 : 1.12；无图时才退回文字 |
| 边框要加手机品牌（vivo 哈苏之类） | — | 新增 `vivo`（ZEISS 蓝徽章）、`oppo`（HASSELBLAD）、`huawei`（XMAGE 红徽章）、`samsung`（SAMSUNG），各带一个整版模板 `b-vivo / b-oppo / b-huawei / b-samsung`。EXIF 匹配同时支持 IQOO / ONEPLUS / HONOR |

模板总数 **22 → 26**，全部渲染 0 失败。对照图：`review/audit/output/brand_compare.png`。

---

## 10 第四轮：手机大厂水印模板（2026-11-30）

参照 vivo 官方对「蔡司边框水印」的说明——**所有联名边框都提供白色 / 黑色 / 透明三种背景**——
把手机厂水印抽象成两种版式能力，再落成 11 个模板：

| 能力 | 说明 |
|---|---|
| `third=True` | strip（满幅+底条）也能排三行：机型 / 参数 / 时间·地点 |
| `mode="overlay"` | 照片满幅、无边框，文字压在底部**渐变**上（白色系），即「透明底」 |

新增模板（共 37 个）：

| 模板 | 形态 |
|---|---|
| `m-xiaomi` / `m-xiaomi-dark` / `m-xiaomi-clear` | 小米徕卡 白条 / 黑条 / 透明 |
| `m-huawei` | 华为 XMAGE 白条三行 |
| `m-vivo` / `m-vivo-dark` / `m-vivo-clear` | vivo 蔡司 白条 / 黑条 / 透明 |
| `m-oppo` | OPPO 哈苏 白条三行 |
| `m-honor` | 荣耀 白条（右 HONOR） |
| `m-samsung` | 三星 Galaxy 透明 |
| `m-iphone` | iPhone 透明（小字） |

配套：`BRANDS` 增加 `honor`；`b-huawei / b-samsung / b-vivo / b-oppo` 保留为「整版」入口。
验证：37 个模板渲染 0 失败，切换总耗时 6.0 s。对照图 `review/audit/output/phone_compare.png`。

---

## 11 第五轮：一致性 / Rust 工具链 / 交互（2026-12-01）

### 11.1 预览与导出不一致（已修）

**根因**：预览用 820px 快图、导出用原始尺寸，而字号/留白/标识尺寸都写成 `max(13, round(short * k))` ——
绝对像素下限让两张图的**比例**不同（820 与 6000 差约 2%），所以预览看着刚好，导出就偏大/偏小。

**改法**：
1. 所有像素下限改成相对画布：`max(round(short*0.005), ...)`（brandframe 共 14 处）
2. 静止预览固定 1500px 主图，与导出的比例误差 **0.00–0.10%**（实测三个模板）
3. 拖动/缩放时才用 1000px 快图（差 ~1%，肉眼不可辨），帧率 16 ms/帧

| 模板 | 导出比例 | 预览比例 | 偏差 |
|---|---|---|---|
| yiyin | 0.7437 | 0.7437 | **0.00%** |
| m-xiaomi | 0.7567 | 0.7567 | **0.00%** |
| yiyin-orig | 0.7953 | 0.7945 | 0.10% |

### 11.2 Rust 工具链 + 渲染核（已跑通）

- 工具链装在项目内 `toolchain\`（rustup + cargo + w64devkit，约 1.6 GB，不碰 C 盘）
- Rust 渲染核 `rust\`：读 EXIF 全字段 + GPS、四边留白、底栏三行
- **5.31 MB** 单文件；与 Python 版像素差 0.35%（仅字体抗锯齿），输出尺寸、机型、参数、日期、经纬度全部一致
- 踩坑与构建方法见 `rust\README.md`

### 11.3 交互（参考 Lightroom / 像素蛋糕）

| 功能 | 操作 |
|---|---|
| 数值精确输入 | **双击**滑条右侧的数值 → 输入框，直接填数字（回车生效） |
| 复制参数 | `Ctrl+Shift+C` 复制当前 23 项参数 |
| 粘贴参数 | `Ctrl+Shift+V` 套用到当前照片（批量修图必备） |

### 11.4 目录调整

为保证 GNU ld 能处理路径，项目真实目录改为 ASCII：

```
D:\DHS-Work\test\FrameStudio\          ← 真实目录（新）
D:\DHS-Work\test\壹印 Frame Studio     ← 同名 junction，指向上面的目录，用法不变
```

`toolchain\`、`rust\` 都在真实目录内，全部 ASCII。

---

## 12 第六轮：空状态重做 + Rust 渲染核补全（2026-12-01）

### 12.1 启动页（空状态）

上一版按钮的 hover 用 `itemconfig(tag, fill=...)` 改了同 tag 下**文字**的颜色，导致两个按钮变成纯色块；
字标用的是 `#232529`（几乎和背景同色）。重做：

- 相框图标（圆角描边 + 山形 + 橙色太阳）
- 白字标 `映框TT` + `FRAME STUDIO · 本地相框工作台`
- 橙色主按钮「选择文件夹」+ 描边次按钮「选择图片」
- 底部提示「拖文件夹进窗口 · Ctrl+O · ← → 翻图」
- 矩形与文字分离 tag，hover 只改矩形

### 12.2 Rust 渲染核

| 指标 | 结果 |
|---|---|
| exe | **2.34 MB**（strip + LTO） |
| 模板 | 37 个，与 Python 共用 `templates.json` |
| 版式 | mat / strip / float / overlay |
| EXIF + GPS | 与 Python 逐字一致 |
| 与 Python 像素差 | 0.30–0.46%（四个模板实测，尺寸完全一致） |
| 单张 2400×1600 | 160–210 ms（含解码编码） |

新增 `rust/src/meta.rs`（EXIF）、`rust/src/render.rs`（版式 + 模板 + logo）、`main.rs`（CLI + 批量）。

---

## §13 阶段一收官：真实键盘交互 + CLI 单文件模式

### 1. 键盘快捷键（此前只是状态栏空文案）
`rust/ui/src/main.rs::update()` 开头新增快捷键处理，先判 `ctx.memory(|m| m.focused().is_some())` 得 `typing`：

| 键 | 行为 |
|---|---|
| 空格（按住） | 预览切到**未套框原图**，左上角出「原图」胶囊标签；松开还原 |
| ← / → | 上一张 / 下一张（带边界判定） |
| ↑ / ↓ | 上一个 / 下一个模板，`rem_euclid` 循环，并 `sync_params_from_tpl()` |
| Ctrl+F | 把焦点送进搜索框（`filter_focus` 标志 + `te.request_focus()`） |

- `show_raw` 时用独立纹理 `raw_tex`，按 `raw_for != Some(file_idx)` 判断是否重传，避免每帧重新上传 1500px 原图。
- 原图模式下关闭拖拽（`if drag.dragged() && !self.show_raw`），否则拖拽会产生「看起来没反应」的困惑。
- 输入框有焦点时空格照常输入（`space && !typing`）。

验证（`review/audit/output/_p0/`）：
- `k2.png` 按 `→` 后照片从第 1 张切到第 2 张，状态栏 `in.jpg · 横图 · 1580×1190`。
- 连按 `↓` 三次，`settings.json` 的 `tpl` 依次 `yiyin-right → yiyin-min → brand-strip → brand-strip-dark`，方向单调递增、落盘正确。
- `space.png` 空格后显示原图 `float_check.png`（无套框）。

### 2. CLI `-i` 支持单文件
`rust/src/main.rs` 批量分支原来只会 `std::fs::read_dir(&dir)`，传单个文件时静默匹配 0 张（`完成 0/0 张`，退出码仍是 0，脚本完全看不出错）。改为：

```rust
let mut files: Vec<PathBuf> = Vec::new();
if dir.is_file() {
    files.push(dir.clone());
} else if let Ok(rd) = std::fs::read_dir(&dir) { /* 原过滤逻辑 */ }
```

注意 `-o` 在批量模式下仍按**目录**处理（内部 `out.join("{stem}_framed.jpg")`），单文件想指定确切文件名要用位置参数：`yingkuang-core.exe in.jpg out.jpg --tpl yiyin`。

### 3. 回归
31 个模板全量渲染：**31/31 成功，0 失败**（输出在 `review/audit/output/_reg2/`，输入 `_p0/in.jpg`，单张 100 ms 级）。

---

## §14 阶段一收尾 + 阶段二 + 阶段三

### 收尾三项
1. **导出进度不再压叠快捷键**：`exporting = self.export_job.is_some()`，为真时整段快捷键提示不画；「取消」按钮位置从 `sr.right() - 226.0` 收到 `sr.right() - 62.0`（宽 54 + 8 边距）。
2. **`edit_target` / `restore_mode` 补 `settings_dirty`**：这两处切换此前只改内存，重启后回滚。
3. 重新编译并同步：`rust/bin/yingkuang-ui.exe` 与根目录 `映框TT.exe`（16948736 B，13:10）。

### 阶段二
| 项 | 实现 | 验证 |
|---|---|---|
| 拖放 | `ctx.input(|i| i.raw.dropped_files.clone())`；目录 → `scan_dir`，图片 → 单张（按扩展名白名单） | 代码路径与「打开文件夹」一致 |
| Ctrl+O / Ctrl+E | 快捷键块里 `i.modifiers.command && i.key_pressed(Key::O / Key::E)`；O 走 `rfd::pick_folder()`，E 直接 `do_export()`（`export_job.is_none()` 才允许） | Ctrl+E 实测导出 22 张成功 |
| 浅色模式配色 | 「左/右/居中」按钮原来硬编码 `TXT_DIM` + `rgb(32,33,38)`，改 `p.dim` + `p.card_hi` | 深色下观感不变，浅色下不再是深色块 |
| 滚轮缩放 | `self.zoom`（0.2–4.0），`if scroll.abs() > 0.5 && ui.rect_contains_pointer(ui.max_rect())` 累乘 `1.0 + scroll * 0.0015`；`k = fit * zoom`，绘制用 `ui.painter().with_clip_rect(ui.max_rect())` 裁剪；右下角显示百分比，双击还原 1.0 | — |
| 导出格式/画质/尺寸 | `Settings` 加 `out_format`（jpg/png）、`quality`（60–100）、`max_side`（0/4096/2560/1920）；`encode_out(img, fmt, q, max_side)` 先 Lanczos3 缩最长边再编码；`uniq_out` 增加 `ext` 参数 | 3000×2000 → 成品 **1920×1428 PNG**；设置 1428×1010 时保持原尺寸不放大 |
| 撤销/重做 | `Snap{ tpl_idx, bar, ratio, logo_pos, color, show[7], off_*, scale_*, edit_target, font_name }`；`hist`/`hist_at`/`hist_last`/`hist_lock`；`track()` 在 `self.dirty` 帧比对去重，500ms 内的连续变化合并（拖滑条只留一条）；`restore_snap` 时 `hist_lock = true` 防自污染；Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z | `yiyin → ↓ → yiyin-one → Ctrl+Z → yiyin → Ctrl+Y → yiyin-one` |

### 阶段三
1. **`thumb_signature` 去掉右栏依赖**：原来拼 13 个参数（bar/ratio/radius/color/brand/logo_style/logo_pos/show/scale_*），拖一次滑条就把 31 张缩略图全部作废重建。缩略图本来就用模板原始参数渲染，签名只需 `format!("{}|{}", self.templates.len(), self.font_name)`。
2. **`load_trim` 缓存**：`static OnceLock<Mutex<HashMap<String, RgbaImage>>>`，命中直接 clone（logo 尺寸小，memcpy 远便宜于磁盘解码 + 全图 alpha 扫描）。31 张缩略图共用同一批 logo。
3. **胶片条索引竞态**：原来后台线程只回传重排后的 `pos`，主线程用**实时** `file_idx` 反推真实索引——后台跑着时用户换图/换目录就会错位。改为提交时把 `map: Vec<usize>`（pos → 真实索引）固定下来一起 move 进线程，消息变成 `(gen, real, img)`；`film_gen` 随 `reset_caches` 自增，迟到结果按 `gen != self.film_gen` 丢弃，纹理名也带上 gen 防止旧句柄复用。
4. **`meta.rs` 边界**：`pretty[w.len()..]` → `pretty.get(w.len()..).unwrap_or("")`（`to_uppercase` 可能改变字节长度，如 ß→SS）；`raw_date[..10]` → `match raw_date.get(..10)`（EXIF 可能写入非 UTF-8 边界或损坏日期，字节切片会 panic）。

### 回归
31 模板 × 全量：**31/31 成功**，`review/audit/output/_reg3/`，总耗时 3.67 s（含 31 次进程启动）。

---

## §15 复审遗留收尾 + 4 项体验增强 + 用户三条反馈

### 一、两处遗留
| 项 | 改动 | 位置 |
|---|---|---|
| 切主题刷新缩略图 | `thumb_signature()` 追加 `self.dark` → `format!("{}|{}|{}", templates.len(), font_name, dark)` | `rust/ui/src/main.rs:816` |
| EXIF 细节 | 长曝光快门 `v >= 1.0` 且非整数时保留一位小数（`1.3s` / `2.5s`），整数仍 `2s` | `rust/src/meta.rs` |

> **踩坑**：`by_num` 一度按字面加了 `f.tag.context() == exif::Context::Tiff`，把 **Exif 子 IFD 一并排除** —— FNumber/ExposureTime/ISO/FocalLength/LensModel 全在 `Context::Exif`，结果 `lens`、`params` 直接变空串。正确的是 `!= exif::Context::Gps`（只挡 GPS 的 0x0001/0x0003 撞号）。

### 二、4 项体验增强
1. **导出当前**：`do_export(only_current: bool)`；右栏底部并排「导出当前」（只导 `files[file_idx]`）+「导出全部」，沿用格式/画质/尺寸/可恢复档位与 `uniq_out` 防重名。
2. **文字覆写**：`Meta` 新增 `ov_model/ov_params/ov_artist/ov_gps: Option<String>`，访问器 `model_raw()/author_text()/gps_text()`；`model_short()/pretty_model()/params()` 开头优先返还覆写值（手填机型原样显示，不剥品牌前缀）。右栏「文字覆写」折叠组 4 个输入框 + 「清空覆写」，随 `settings.json` 持久化。
3. **画布平移（Pan）**：`pan: egui::Vec2`；中键或右键拖动累加 `pointer.delta()`（用 `ui.max_rect()` 判命中，避免 self-feedback 倍增）；预览整体 `.translate(self.pan)`；双击或切图时 `zoom = 1.0; pan = Vec2::ZERO`。
4. **拖动可视化反馈**：拖动文字块时顶部黑底胶囊显示 `正在移动：机型   X +4.2%   Y -1.5%`；`|off_x| < 1.2%` 时磁吸归零并画一条橙色垂直中线。

### 三、用户三条反馈（m01553）
| 反馈 | 结论 |
|---|---|
| 「图1字白色，最好有白天黑夜模式」 | 用户跑的是旧版（无日夜）。新版顶栏「日/夜」按钮改为带底色 pill（`.fill(p.card).corner_radius(7.0)`），hover 提示「切换到日间模式（白底）」 |
| 「图2这些都是啥」 | 副行乱码根因是 `by_num` 过滤过严（见上）；修后 `--dump` 出 `lens="TAMRON 28-75mm F/2.8 Di III VXD G2 A063Z"`、`params="75mm f/2.8 1/1600s ISO 100"`，渲染副行 `… A063Z \| captianpirce \| 2026.11.22 \| 29.8426°N 118.2771°E`，无乱码 |
| 「不能自动识别横图竖图，右侧栏功能变少」 | 旧版观感。新版 `exif_orientation()` 按 1–8 转正（`DSC_3451.JPG` 6048×4032 + Orientation=6 → 4032×6048 竖图 → 成品 4354×6753）；右栏为 7 个显示开关 + 3 个折叠组（标题补副标签「机型·参数·作者·位置」「位置·字号·字体」「格式·画质·尺寸·可恢复」+ `.show_background(true)`），功能比旧版多 |

### 四、验证
- `cargo clippy --release --all-targets`：core / ui 均 **0 warning 0 error**。
- 导出（headless，`YK_EXPORT` / `YK_EXPORT_CUR` 钩子）：
  - `export-current → 1 张`（`a_framed.jpg` 247,223 B）
  - `export-all → 7 张`
- 截图：`review/audit/output/_vshots/ui_dark2.png`（深色）、`ui_light.png`（浅色）—— 折叠组底色、日夜按钮、双导出按钮均正常。
- **设置污染修复**：`save_settings()` 在 `YK_SHOT` / `YK_LIGHT` 下直接 return；`settings.json` 的 `dark` 复位为 `true`、`ov_*` 清空（此前被截图测试写成 light + 假覆写值）。
- 二进制：`yingkuang-ui.exe` / `映框TT.exe` 16,962,048 B（16:13）、`yingkuang-core.exe` 7,754,240 B（15:56）。

### 五、平移相关修正（截图发现）
- **预览裁剪区**：`pv` 的 clip 从 `ui.max_rect()` 收到「预览区（不含状态行）」—— `max_rect().max.y - status_h`，平移/放大时图片与投影不再画到状态栏上。
- **拖拽命中区**：`ui.allocate_rect(rect, Sense::drag())` → `ui.interact(rect, ui.id().with("preview_drag"), Sense::drag())`，平移后 `rect` 越界不再撑大 `ui.min_rect` 影响后续布局。
- **状态栏提示自适应**：`layout_no_wrap` 量全量文案宽度，超过面板宽 62% 时退回短文案（`空格 原图 · ← → 照片 · ↑ ↓ 模板`），窄窗口不再出现「Ctrl+」被截断。
- **测试钩子**：新增 `YK_PAN=x,y`（启动即设定 pan），配合 `YK_SHOT` 可无鼠标截图验证平移；`YK_EXPORT_CUR=1` 让自动导出走「导出当前」分支。

## §16 字体扩展 + 继续上次 + 锁定排版（m01878 / m01984）

### 一、fonts/ 目录自动加载（零配置）
- `fonts_dir()`：exe 同级 `fonts/`，不存在则 `create_dir_all`。
- `build_font_list()`：内置 5 个系统字体（`msyh/simsun/simhei/Deng/arial`，文件不存在则跳过）→ 再扫 `fonts/` 下 `.ttf/.otf`。
- `struct FontOpt { name, reg, bold }`：常规与粗体都是完整路径，`apply_font()` 直接 `render::load_font(&path)`，不再拼 `C:\Windows\Fonts`。
- **同族合并规则**：文件名去掉 `-Bold/-bold/_Bold/ Bold/-Regular/-regular/_Regular/ Regular/-Heavy/ Heavy/-Black/ Black` 得到基名，同基名归一组；组内非粗体文件作常规、粗体文件作粗体；只有粗体时该文件兼作两者；`Light/Medium/Italic` 不合并，各自独立成项。
- 实测 `YK_FONTDUMP=1` 输出（放 TestFont-Regular.ttf + TestFont-Bold.ttf + Montserrat-Bold.ttf 后）：
  `微软雅黑 / 宋体 / 黑体 / 等线 / Arial / Montserrat / TestFont` —— 共 7 项，TestFont 已正确合并为一个条目。
- 字体被删/改名时 `apply_font()` 回落到 `fonts.first()`，不会 panic。

### 二、软件内导入字体
- 字体行三个控件：下拉框 + `＋导入` + `目录`。
- `import_fonts()`：`rfd::FileDialog::add_filter("字体", &["ttf","otf"]).pick_files()` 多选 → 复制进 `fonts/` → 重建列表 → 按基名匹配选中刚导入的那个 → `apply_font()`；失败给状态栏提示。
- `目录` 按钮：`explorer <fonts_dir>` 打开目录，hover 提示已加载的自定义字体数量。
- **拖放**：`dropped_files` 分支新增字体分支（`fext == "ttf" || "otf"`），拖进窗口即复制并切换。
- 空状态提示改为「也可以把文件夹 / 图片 / 字体（.ttf .otf）拖进窗口」。
- `fonts/README.txt` 写清三种导入方式与命名规则。

### 三、空状态「继续上次」
- App 新字段 `last_dir: String`（从 `settings.json` 读）。
- `resolve_dir()`：绝对路径直接用；相对路径按 **exe 目录** 解析（兼容旧版存的 `review\audit\output\_v` 这类相对值）；不存在返回 `None`。
- 保存时改为写绝对路径（相对 → `current_dir().join(p)`），避免下次启动 cwd 不同找不到。
- 空状态第三个 pill 按钮「继续上次：<目录名>」（300×30，圆角 15，hover 变亮），点击才 `scan_dir` 载入 —— 不自动加载，避免大目录拖慢启动；目录名超 16 字截断加 `…`。按钮存在时下方提示语下移到 y=140。

### 四、锁定排版（防误触）
- `Settings.lock_layout: bool`，`#[serde(default = "def_lock")]` 默认 `true`；App 同名字段。
- 预览拖动逻辑：`if drag.dragged() && !self.show_raw { if self.lock_layout { self.pan += d; } else { …移动文字块… } }`
- 光标：锁定时 `CursorIcon::Grab`，解锁时 `CursorIcon::Move`；拖动提示/橙色中线只在解锁时出现。
- 「排版」组顶部加 `☑ 锁定排版（左键拖动 = 平移画布）`，hover 说明「中键/右键始终平移」；下方标签随状态切换「先取消锁定，再在预览上拖动」/「在预览上拖动可移动」。
- 中键 / 右键平移保持原有行为不变。

### 五、验证
- `cargo clippy --release`（ui）**0 warning 0 error**。
- `YK_FONTDUMP` 列表见上；`YK_OPEN=<dir>` 启动即载入目录（新增钩子，供无鼠标截图）。
- 截图：`review/audit/output/_vshots/f2.png`（空状态三个按钮 + 「继续上次：_v」）、`f3.png`（选中自定义字体 TestFont=等线 后的预览，文字正常渲染）、`f4.png`（`YK_PANEL=1` 展开「排版」：锁定复选框 + 编辑对象 + X/Y 滑条）。
- 字体切换实测：`settings.json` 的 `font_name` 设为 `TestFont` 后预览机型/参数/副行字形随字体变化，无 panic。
- 二进制：`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 同步（17:0x，约 16.96 MB）。
- 测试用字体（TestFont-* / Montserrat-Bold，共 ~42 MB）已删除，`settings.json` 的 `font_name` 复位为「微软雅黑」。

### 六、新增测试钩子
| 变量 | 作用 |
|---|---|
| `YK_FONTDUMP=1` | 启动时把扫描到的字体列表写 `%TEMP%\yingkuang_fonts.txt` |
| `YK_OPEN=<dir>` | 启动即 `scan_dir` 载入该目录 |
| `YK_PANEL=1` | 「排版」折叠组默认展开 |

---

## §17 UI 模块拆分 + 浅色主题修复（18:30）

### 一、模块拆分：单文件 2781 → 994 行
| 文件 | 行数 | 职责 |
|---|---|---|
| `src/main.rs` | 994 | 入口、`App`/`Settings` 结构、快捷键、状态同步、`update()` 只剩五段调用 |
| `src/theme.rs` | 196 | `Pal` 调色板、`pill`/`win_btn`/`hdr`/`group`/`chip_btn` |
| `src/util.rs` | 306 | 字体列表/目录解析/logo 目录/`scan_dir`/`load_rgb`/`parse_color` |
| `src/export.rs` | 255 | `ExportMsg`/`ExportJob`/`uniq_out`/`encode_out`/`do_export`/`poll_export` |
| `src/cache.rs` | 189 | 缩略图/预览/胶片条后台加载与 `thumb_signature` |
| `src/panels/topbar.rs` | 82 | 自绘顶栏（品牌、打开文件夹、导出、日夜、最小化/最大化/关闭） |
| `src/panels/sidebar_left.rs` | 101 | 模板卡片（我的模板 / 内置 / 搜索 / 删除） |
| `src/panels/sidebar_right.rs` | 410 | 尺寸、标识位置、底色、显示内容、文字覆写、排版、输出、导出按钮 |
| `src/panels/canvas.rs` | 435 | 胶片条、存模板弹窗、预览画布与状态栏 |

拆分原则：`theme`/`util` 是真模块（`mod theme; mod util;`），`export`/`cache`/`panels/*` 用 `include!` 片段（同一模块作用域），
避免给 40+ 个 `App` 字段加 `pub(crate)` 的连锁改动 —— 逻辑零改动，只移动代码。

`update()` 现在形如：

```rust
self.ui_topbar(ctx, p);
self.ui_left(ctx, p);
self.ui_right(ctx, p);
if self.dirty { self.track(); }
self.ui_bottom(ctx, p);
self.ui_canvas(ctx, p);
```

### 二、颜色收口
`Pal` 新增 8 个字段（深/浅）：`track`、`border`、`border_hi`、`btn`、`btn_hi`、`bar_track`、`hint`、`badge`。
业务代码里 40+ 处 `Color32::from_rgb` 全部改走调色板；`Color32::from_rgb(26,13,0)`（主按钮文字）抽成常量 `ON_ACCENT`。
仅保留 5 处直接 `from_rgb`：3 处「卡片色 + hover 提亮」的相对运算、1 处用户自选色、1 处橙色渐隐。

新增 `theme::chip_btn(ui, p, label, selected, size, size_v)`，统一胶囊按钮的圆角（= 高度一半）、字号、hover、选中态，替换 5 处重复样板。

### 三、交互增强
- **双击顶栏最大化/还原**：`ui.interact(顶栏 rect, Sense::click_and_drag())` + `double_clicked()` → `ViewportCommand::Maximized(!max)`；命中区排除右侧 520px 的窗口按钮，避免双击按钮误触发。
- **预览左下常驻模式胶囊**：锁定排版时显示「浏览模式 · 左键拖动平移画布」，解锁时显示「排版模式 · 拖动移动『机型』」，固定贴在裁剪区左下，不随平移/缩放移动。

### 四、浅色主题的四个真 bug
1. **主题守卫失效**：原来用 `if self.dark != ctx.style().visuals.dark_mode`，系统本身就是浅色时条件为假，整段 `set_visuals` 不执行 → 控件全是 egui 默认灰。改为 `theme_applied: Option<bool>` 记录「上次应用过的主题」，`None` 时必然执行一次。
2. **滚动条 handle 深灰**：egui 0.31 `scroll_area.rs:1234` 在 `ScrollStyle::floating` 下 handle 取 `visuals.fg_stroke.color`。改为 `ScrollStyle::solid()`，handle 走 `widgets.inactive.bg_fill = p.track`。
3. **左栏右侧一道 27px 黑缝**：面板之间的缝隙露出的是 viewport 清除色（实测 `(9,9,9)`），与主题无关。正解是 `eframe::App::clear_color()` 按主题返回 `pal(self.dark).bg`。（先试过每帧 `ctx.layer_painter(LayerId::background()).rect_filled(screen_rect, ...)`，它会盖住面板自身的 `fill`，深色主题整屏变纯黑，已回退。）
4. **预览投影在浅色下像一条灰杠**：`from_black_alpha(90)` 叠在 246 底上等于 (159,160,161)。浅色降为 24。

### 五、本轮踩坑
- `include!` 片段里拆出的函数要自带 `fn` 和 `impl` 两层闭合括号，少写两层 → `error: this file contains an unclosed delimiter`。
- `Pal` 只出现在 `pal()` 返回值里，没进 `use theme::{...}` 列表 → 四个 panels 文件同时报 `E0425: cannot find type Pal`。
- `LayerId::background()` 不等于「最底层」，同 `Order::Background` 内按 id 排序，用它铺底会覆盖面板。

### 六、验证
- `cargo clippy --release --all-targets`（core/ui）：**0 warning 0 error**；`cargo build --release` 通过。
- 浅色/深色截图：`review/audit/output/_vshots/s10_light.png`、`s10_dark.png`、`p_light.png`、`p_dark.png`。
- 像素采样：缝隙 (220/230/240/250, y=120) 浅色 `(206,211,219)/(246,247,249)`、深色 `(58,61,69)/(0,0,0)` —— 均与面板同色，黑缝消失。
- 产物：`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 均 **17,018,880 B（18:26）**。

---

## §18 内置模板精简 31 → 17 + CLI `--tpl` 静默失效修复（21:05）

### 一、合并策略
「只因品牌不同而重复」的模板合并为一个版式，品牌不再写死在模板里 —— 全部 `brand: "auto"`，由照片 EXIF 的 make 决定画哪个标。

| 新 ID | 名称 | 合并自 | 关键参数 |
|---|---|---|---|
| `yiyin` | 经典白框 | yiyin | mat 13.5 / 4.0 / two / right |
| `mat-min` | 极简细边 | yiyin-one, yiyin-min | mat 8.0 / 2.8 / one / right |
| `mat-gallery` | 画廊厚边 | leica-mat, fuji-frame, samsung-galaxy | mat 15.0 / 6.5 / two / left, third |
| `mat-center` | 居中展览 | b-hasselblad, hasselblad-square | mat 15.0 / 7.0 / center / center, third, `250,249,246` |
| `mat-right` | 德式右对齐 | yiyin-right, leica-moment | mat 12.0 / 7.5 / right / left, third, `250,250,248` |
| `film` | 暗房胶片 | film | mat 11.0 / 2.8 / two / left, `12,12,12` |
| `polaroid` | 拍立得 | polaroid | mat 30.0 / 4.5 / center / center |
| `clean` | 纯净白边 | clean | mat 0 / 4.0 / none |
| `brand-strip` | 满幅白条 | brand-strip, xiaomi-ultra, oppo-hasselblad, vivo-zeiss, huawei-xmage | strip 12.0 / two / left, third |
| `brand-strip-dark` | 满幅黑条 | brand-strip-dark, sony-alpha, honor-image | strip 12.0 / two / left, third, `14,14,14` |
| `strip-one` | 极简底条 | b-gr, dji-aerial, apple-shot | strip 8.5 / one / left |
| `yiyin-orig` | 毛玻璃悬浮 | yiyin-orig | float 5.0 / stack / center, bg blur, r 2.1, shadow 6 |
| `yiyin-white` | 白底悬浮 | yiyin-white, yiyin-plain | float 5.0 / stack / center, r 2.1, shadow 6 |
| `brand-clear` | 底部渐变 | brand-clear | overlay 17.0 / two / right |
| `square` | 1:1 方图 | square | strip 10.5, shape 1:1, fits square |
| `portrait` | 4:5 竖图 | portrait | strip 10.5, shape 4:5, fits portrait |
| `landscape` | 3:2 横图 | landscape | strip 10.5, shape 3:2, fits landscape |

`ORDER`（`rust/ui/src/util.rs:149`）同步为这 17 个 ID 的次序，左栏分组仍是「我的模板 / 内置」。

### 二、顺手挖出的真 bug：`--tpl` 一直静默失效
`rust/src/main.rs` 的参数解析只认 `-t` / `--template`，写 `--tpl leica-mat` 时会掉进 `other` 分支被当成**输出文件名**，模板静默回落成 `yiyin`。
意味着此前所有「N 模板回归全通过」的结论都只有效于 `yiyin` 一个模板 —— 这次用 `Get-FileHash` 抓到 `yiyin.jpg` / `mat-center.jpg` / `film.jpg` 三个 md5 完全相同才发现。

修法：
```rust
"-t" | "--tpl" | "--template" => { … }
other => {
    if other.starts_with('-') && other.len() > 1 {
        eprintln!("警告：未识别的参数「{}」，已忽略（模板请用 -t / --tpl / --template）", other);
    } else if output.is_none() && !inputs.is_empty() { … }
    …
}
```
修复后同一批输入渲染，三张 md5 分别 `A3D4F84E…` / `F5D3063F…` / `BB014621…`，模板真正生效。

### 三、验证
- `yingkuang-core --list`：**17 条**，desc 全部「名称：一句话说明」。
- 17 个模板逐个渲染 `review/audit/output/_p0/in.jpg` → `review/audit/output/_reg17/`：**17/17 成功**，拼图 `_reg17/_grid.jpg` 复核版式差异（画廊厚边 / 居中展览 / 德式右对齐 / 极简底条 / 暗房胶片 / 白底悬浮 各不相同）。
- UI 截图 `review/audit/output/_vshots/t17_dark.png`：左栏「我的模板 2 张 + 内置 17 张」，第二张内置卡片为「极简细边」，顺序与 `ORDER` 一致。
- `cargo clippy --release --all-targets`：core / ui 均 **0 warning 0 error**。
- 产物同步：`rust/bin/yingkuang-core.exe` 7,750,656 B、`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 均 17,003,008 B（20:57）。
- 清理：删除 `rust/ui/src/main.rs.bak_patch1`、`main.rs.bak_patch2`、`rust/bin/yingkuang-core.exe.bak`；本轮临时备份 `templates.json.bak-31` 在确认 17 项渲染无误后一并删除（模板有 git 之外的回滚需求时用 `review/` 里的记录重建即可）。


---

## §19 模式胶囊溢出修复 + 左栏卡片右键新建模板（21:40）

### 一、胶囊文字溢出（用户反馈「图1文字超了」）
`rust/ui/src/panels/canvas.rs` 原来按字数估算宽度：
```rust
let tw = txt.chars().count() as f32 * 6.4 + 20.0;
```
中文在 10px 字号下实际约 10px/字，`·`、`「」` 更宽，`排版模式 · 拖动移动「图标」` 16 字算成 102px，实际约 150px → 文字两头漏出橙色底。
改为真实字形度量：
```rust
let font = egui::FontId::proportional(10.0);
let tw = pv.layout_no_wrap(txt.clone(), font.clone(), fg).size().x + 20.0;
```
截图 `review/audit/output/_vshots/pill2.png`：橙色胶囊完整包住「排版模式 · 拖动移动「图标」」。

### 二、左栏模板卡片右键菜单（用户反馈「右键保存自定义模板，在左菜单模板那里」+「是新的自定义模板」）
`rust/ui/src/panels/sidebar_left.rs` 给卡片 `resp.context_menu(...)`：

| 菜单项 | 行为 | 出现条件 |
|---|---|---|
| 存为我的模板… | 切到该卡片模板 → 弹窗（名字预填「<模板名> 副本」）→ 存为**新的** `my:` 模板 | 所有模板 |
| 重命名… | 弹窗改名，`my:` key 与 desc 一起改 | 仅 `my:` |
| 删除 | 直接删除该自定义模板 | 仅 `my:` |

关键点：**新建绝不覆盖**。`fn unique_tpl_name(&self, base: &str) -> String`（`main.rs`）会查 `render::load_user()`，重名时依次试 `名字 2`、`名字 3`…，`save_current_as_template` 与右键预填都走它 —— 连点两次右键得到的是两张模板，而不是第二张把第一张盖掉。

弹窗改为双模式：新增 `pending_rename: Option<String>` 字段，`Some` 时标题「重命名模板」、按钮「重命名」、保存走 `rename_template(&old)`；`None` 时仍是「存为我的模板 / 保存 / save_current_as_template()`。关闭弹窗时一并清空 `pending_rename`。

### 三、踩坑
- `cn` 在 `ui.painter().text(..., cn, ...)` 里被 move（`text` 取 `impl ToString` 按值），后面闭包再用就报 `error[E0382]: borrow of moved value: cn --> src/panels/sidebar_left.rs:96:43`；改成 `&cn`。
- `App::new` 里的字段初始化缩进是 **12 空格**（`impl` 内再嵌一层），不是 struct 定义的 4 空格；按 8 空格写锚点导致 `AssertionError`，整批 main.rs 替换未落盘（`rw()` 是先算完再写，安全）→ 改锚点后重跑。
- egui 0.31 `Response::context_menu(&self, …)` 不消费 response，可以放在 `resp.on_hover_text(…)` 之前；`ui.close_menu()` 在 0.31 仍可用。

### 四、验证
- `cargo clippy --release --all-targets`（ui）：**0 warning 0 error**。
- 右键实测（`review/audit/ui-probe/g13_ctx.py`：ctypes 定位前台窗口 → `SetCursorPos` → 右键 down/up → 全屏截图）：
  `review/audit/output/_vshots/ctxmenu.png` 显示右键「我的模板 · 深色卡片」弹出三项「存为我的模板… / 重命名… / 删除」；右键内置模板只弹「存为我的模板…」。
- 胶囊：`pill2.png`（`lock_layout=false`、`edit_target=3`）文字完整。
- 产物：`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 均 **17,017,344 B（21:29）**；`rust/bin/yingkuang-core.exe` 7,749,632 B（21:00，本轮未改 core）。


---

## §20 右键删除导致越界 panic 的完整修复（01:55）

### 现象
右键「我的模板」→「删除」后进程直接退出，`exit code: 101`（Rust panic）。

### 用户指出的点（成立）
`rust/ui/src/panels/sidebar_left.rs` 循环末尾 `resp.on_hover_text(self.templates[idx].1.desc…)` 在删除后 `self.templates` 已重建、`idx` 失效 → 越界。
已修：循环内提前 `let desc = self.templates[idx].1.desc.clone().unwrap_or_default();`，右键删除时置 `deleted = true`，菜单关闭后 `if deleted { continue; }`。

### 补上第一处后仍然崩，真根因在下一轮迭代
`let items = self.tpl_filtered();` 在进 `ScrollArea` 前就算好了，元素是 `(旧下标, 名字)`。删掉一个模板后 `self.templates` 变短，但 `for (idx, cn) in items` 还在按旧下标继续跑，下一轮 `let is_mine_row = self.templates[idx].0.starts_with("my:")` 直接越界 —— 这比 124 行更早触发。

修法：
```rust
for (idx, cn) in items {
    // 上一轮可能删掉了模板，items 里存的旧下标会越界
    if idx >= self.templates.len() {
        continue;
    }
    let is_mine_row = self.templates[idx].0.starts_with("my:");
    …
}
```

### 复测（`review/audit/ui-probe/g14_del.py`）
脚本流程：备份 `user_templates.json` → 启动 → 右键第二张自定义模板 → 左键点「删除」→ 查进程 → 读文件 → 还原。
- 修前：`process alive after delete: False, exit code: 101`，`user templates before/after: 2 1`。
- 修后：`process alive after delete: True, exit code: None`，`user templates before/after: 2 1`，脚本最后把 `user_templates.json` 还原为 2 张。
- 截图 `review/audit/output/_vshots/del_menu.png`、`del_after.png`。

### 教训
「删除后列表变短」不是只影响紧邻的那一行 —— 凡是**在删除发生之前算好的索引集合**（`items`、`thumbs` 的 key 列表、历史快照里的 `tpl_idx`）都得在每轮重新校验；`reload_templates()` 只负责重建 `self.templates` 与 `self.tpl_idx`，不会替调用方修正已经拿在手里的旧下标。

### 产物
`cargo clippy --release --all-targets`（ui）**0 warning 0 error**；`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 均 **17,017,856 B（01:52）**。



## §21 预览拖动性能：720px 交互档 + float 底图缓存

### 目标
拖动文字块、拖动右栏滑条、滚轮缩放时画面要跟手；松手后自动回到 1500px 高清。

### 三层改造

1. **消除每帧整图拷贝与慢速缩放**（`ui/src/main.rs` + `ui/src/cache.rs`）
   - `preview_src: Option<(usize, std::sync::Arc<RgbImage>, String)>`，取源只 `clone()` 一个 `Arc`，不再 memcpy 整张 1500px 图。
   - 输出超限时改用 `render::resize_fast`（双线性近似，比 `imageops::resize` 的 Triangle 快数倍）；不超限直接 move `out`，去掉 `out.clone()`。

2. **720px 快速档 + 16ms 节流 + 松手 120ms 补高清**（`ui/src/cache.rs` + `ui/src/panels/canvas.rs`）
   - 切图时同时生成两档：`Arc::new(fit_max(&full, 1500))` 与 `Arc::new(fit_max(&full, 720))`，分别存 `preview_src` / `preview_fast`。
   - `rebuild_preview(&mut self, ctx, fast: bool)`：交互期输出上限 900px，静默期 1500px。
   - `canvas.rs` 状态机：`ctx.dragged_id().is_some()` 或滚轮 200ms 内 → `interacting`；交互期 `dirty && elapsed >= 16` 才渲染一帧 fast 档并置 `need_hi_res`；退出交互后 `hi_at` 计时 120ms 再渲一帧高清。滚轮处补 `last_zoom = Instant::now()`。

3. **float 版式底图缓存**（`src/render.rs` + `ui/src/cache.rs`）
   - `render_float` 拆成三块：`pub fn float_geom(im, m, t, ctx) -> FloatGeom`（pad/cw/ch/h/gap/fs_model/fs_param/fs_sub/logo_h）、`pub fn float_base(im, t, &FloatGeom) -> RgbImage`（背景模糊 + 投影 + 圆角照片）、`pub fn float_text(&mut RgbImage, m, t, ctx, &FloatGeom)`（文字 + logo）；`render_float` 只是两者相加，CLI 路径行为不变。
   - `pub fn float_key(im, m, t, ctx) -> String`：`cw×ch|fs_model|fs_param|fs_sub|logo_h|color|bg|radius`，不含图像内容（调用方拼 `file_idx|tpl_idx`）。
   - App 双槽：`float_cache`（高清）与 `float_cache_fast`（720）。**必须双槽** —— 单槽时交互期的 720 帧会把 1500 底图挤掉，松手补渲变成一次全量重算。

### 实测（`review/audit/ui-probe/g15_perf.py`，`YK_PERF=1` 打点原生毫秒）

| 模板 | 拖动帧 fast（中位/p90） | 松手补高清 hi（hit） | 首帧 hi（miss，一次性） |
|---|---|---|---|
| `yiyin-orig`（毛玻璃悬浮） | **2 ms** / 2 ms | **16 ms** | 260 ms |
| `yiyin-white`（白底悬浮） | **2 ms** / 3 ms | **17 ms** | 165 ms |
| `yiyin`（经典白框，mat） | 3 ms / 4 ms | 20 ms | 36 ms |

改造前同为 `yiyin-orig`：720px 全量渲染约 88 ms/帧（CLI 含解码编码口径）、1500px 334 ms；UI 端 80 ms 节流上限 ≈ 12 fps。改造后拖动期 2 ms/帧，60 fps 有富余。

### 踩坑
- 缓存单槽会让「松手补高清」退化成 216 ms 全量重算，看起来像松手后卡一下；拆双槽解决。
- `GetForegroundWindow()` 在启动脚本里常拿到终端窗口，鼠标拖到终端上什么都测不到；改 `EnumWindows` 按 PID 挑面积最大的可见窗口（`review/audit/ui-probe/winfind.py`）。
- 拖动第一次会 miss 一次 720 底图（约 43 ms），之后命中；属于一次性开销。

### 产物
`cargo clippy --release --all-targets`（core / ui）**0 warning 0 error**；`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 均 **17,015,808 B（11:20）**；17 模板回归 `review/audit/output/_reg17b/` **17/17 成功**，且与重构前 `_reg17/` **逐字节一致**（float 拆分零渲染回归）。


## §22 参考手机 App 新增 3 种版式 + 8 套模板（11:45）

### 来源
用户提供一款 Flutter 手机水印 App 的 APK（约 121 MB），解包后模板在
`assets/flutter_assets/assets/templates/`（JSON + 预览 PNG），共 8 组 31 套：
`ratio`、`watermark`、`glass`、`whiteBorder`、`person`、`card`、`color`、`simple`。
预览图导出到 `review/audit/apk/out/preview/`，分组拼图 `out/g_<group>.png`。

### 三种新渲染模式（`rust/src/render.rs`）
| mode | 参考 | 做法 |
|---|---|---|
| `side` | glass1..5 | 一侧留白栏（`ratio` = 栏宽百分比），栏内字标 + `f/ISO/S` 胶囊，照片充满另一侧；`logo_pos=="right"` 时栏在右 |
| `corner` | simple1..4 | 照片缩进 `ratio%` 白边，四行参数白字黑描边，按 `logo_pos` 放四角 |
| `inset` | whiteBorder1..4 | 细白边（`ratio` 约 1.6%），文字压在照片底部居中：`show.logo`→字标、`show.model`→型号、否则→参数 |

公共辅助：`cc()`（深/浅底两套字色）、`cap_items()`（f/ISO/S 三元组）、`sub_line()`（机型 | 镜头 | 作者 | 日期 | 位置）、
`draw()`、`draw_outlined()`（四向 0.045·size 描边）、`blend_rect()`。

### `Tpl.show` 字段
`pub show: Option<String>`，如 `"logo"` / `"params"` / `"model,logo"`；`Show::only(csv)` 先全关再按中英文关键字开项。
CLI 在 `--hide` 为空时套用模板自带 show；UI 在 `sync_params_from_tpl` 里同步到 7 个显示开关。

### 新增 8 套模板（总数 17 → 25）
| key | 名称 | 参数 |
|---|---|---|
| `imp-left` | 印象左留白 | side 33% / left / 白 |
| `imp-right` | 印象右留白 | side 33% / right / 白 |
| `imp-narrow` | 印象窄栏 | side 20% / left / 250,250,250 |
| `edge-brand` | 细白边·字标 | inset 1.6 / show=logo |
| `edge-param` | 细白边·参数 | inset 1.6 / show=params |
| `corner-param` | 简约四角 | corner 3.2 / left-bottom / show=params |
| `card-logo` | 卡片·字标 | strip 9.5 / center / show=model,logo |
| `card-param` | 卡片·参数 | strip 9.5 / one / show=params |

### 左栏分组（参考对方的分类导航）
`util::tpl_group(key)`：`my:`→我的模板、`imp-`→印象边框、`edge-`→白边边框、`corner-`→简约边框、
`card-`→卡片边框、`wm-`→水印边框、其余→经典边框。左栏由单一「内置」标题改为按组插入标题，
`ORDER` 同步重排为新组在前、经典在后。

### 验证
- 8 套模板逐个渲染：60–126 ms/张，输出 `review/audit/apk/out/render/*.jpg`，拼图 `new_modes.png` / `new_modes2.png`。
- UI 截图 `review/audit/output/_vshots/h_imp-left.png`、`h_card-logo.png`：左栏分组标题、选中卡高亮、
  预览版式、右栏显示开关同步全部正确。
- `cargo clippy --release --all-targets`（ui）**0 warning 0 error**。

### 踩坑
- `draw_outlined` 一开始画八向描边，白字被自己的黑边盖成灰字；改四向后干净。
- 四角参数的 ISO 一开始只显示数字 `100`，要自己补 `ISO ` 前缀（`m.params()` 才带前缀）。
- `card-logo` 用 `layout:"one"` 时字标与型号不在同一行居中，改 `center` 后与参考一致。
- UI 侧 `t.show` 与 CLI 侧 `tpl.show` 是同一字段，两处解析逻辑必须保持一致（否则「预览与导出不一致」重现）。

## §23 多图拼图工作台（v1.4.0）

**需求**：新增与单图相框彻底解耦的「多图拼图」，顶栏切换工作台；不改 `render.rs` 现有逻辑，核心进 `collage.rs`，UI 进 `collage_ui.rs`。

### 新增文件

| 文件 | 行数 | 内容 |
|---|---|---|
| `rust/src/collage.rs` | 约 690 | 数据结构、14 种内置版式、`render_collage`、4 个单测 |
| `rust/ui/src/collage_ui.rs` | 约 800 | `WorkspaceMode`、`CollageState`、左栏版式卡片、右栏参数、画布、胶片条、后台导出 |

### 修改文件

`rust/ui/src/main.rs`（`mod collage_ui`、三字段、Ctrl+1/2、模式分流、`YK_MODE` / `YK_COLLAGE_LAYOUT` / `YK_COLLAGE_AUTOFILL` 测试钩子）、`rust/ui/src/panels/{topbar,sidebar_left,sidebar_right,canvas}.rs`（按 `self.mode` 分发 + 顶栏分段胶囊）、`rust/ui/src/util.rs`（`scan_dir` 过滤 `拼图` 前缀）、`rust/ui/src/cache.rs`（`reset_caches` 清拼图缓存）、`rust/ui/Cargo.toml`（1.4.0）。

### 验证

| 项 | 结果 |
|---|---|
| `cargo test --release` | **8 passed, 0 failed**（含 4 个拼图单测） |
| `cargo check --workspace` | 0 error 0 warning |
| `cargo clippy --release --workspace --all-targets` | **0 warning** |
| 2 图 / 4 图 / 3×3 / 左一右三 / 竖长图 / 横长图 | 截图 `_vshots/{c2,c4-grid,c9-grid,rel_collage,long-v,long-h}.png` 全部正确 |
| 拼图导出 | `_v/拼图.jpg` 1,673,086 B、4096×4096，重名自动 `拼图-2.jpg` |
| 绿色版实跑 | `dist\映框TT-v1.4.0-win64.zip` 解压后 `collapse`/`frame` 两种工作台截图均正常 |

### 修过的 bug

1. **长图预览全白**：`rebuild()` 的 `idxs` 按 `layout.slots.len()`（`long-v` 只有 1 个占位）分配，只取到第一个空位 → images = `[None]`。改为 `self.slots.iter().map(|s| s.photo_idx).collect()`。
2. **长图格子数不对**：`sync_slots()` 长图分支不截断，保留旧版式的空格。改为 `retain(|s| s.photo_idx.is_some())`，空则补 1 格。
3. **autofill 只填 2 张**：`min(files.len(), slots.len())` 在长图模式下受限。长图改 `files.len().min(9)`。
4. **长图首格空**：`put_in_empty` 在长图模式直接 push，不填空位。改为先填空位、满了再 push。
5. **版式卡片看不出格子**：原来每格都 `rect_filled(inner, 1.0, p.card_hi)`，白格子盖白底。重写为 `LayoutGlyph`（先铺 `p.track` 底再画 bars）。

### 产物

`rust/bin/yingkuang-ui.exe` 与根 `映框TT.exe` 均 **18,446,848 B（19:53）**；`dist\映框TT-v1.4.0-win64.zip` **7,663,684 B**。

## §24 moxcms 全链路色彩管理（v13 提示词 B）

### 依赖
`cargo add moxcms -p yingkuang-core`（0.8.1，纯 Rust）、`flate2 = "1"`（1.1.11，用于 PNG `iCCP` 的 zlib）。均为零 C 依赖，未引入 `lcms2`。

### core/src/icc.rs（重写，442 行）
- `OutputColorSpace { KeepOriginal(默认), DisplayP3, Srgb }` + `key/label/from_key`（兼容 `"display-p3"`、`"s-rgb"`，未知落回 keep）。
- `builtin_icc_bytes(space)`：moxcms 内置 profile `encode()`，实测 sRGB 612 B / P3 598 B。
- `convert_rgb8(img, src_icc, target) -> (RgbImage, Option<Vec<u8>>)`：KeepOriginal 直通；源 ICC 缺失按 sRGB；`v*257` 扩 u16 → `create_transform_16bit(Perceptual)` → `(v+128)/257`；任何 Err 回落原图。
- PNG `iCCP`：`icc_to_png_chunk` / `png_chunk_to_icc`（`ICC Profile\0` + method 0 + zlib）。
- `attach_icc` 先 `to_raw()` 再按目标格式重编 → JPG↔PNG 跨格式不再丢 ICC；新增 `attach_icc_raw`。
- `unify_collage_images(iccs, target)`：全一致 + keep → 零转换只写共同 ICC；混色域 + keep → 统一 Display P3；显式目标 → 该色域。

### UI 接线
- `Settings.output_color_space: String`（`#[serde(default = "def_cs")]` → `"keep"`，旧配置兼容）+ App 字段 + `save_settings` 写回。
- 设置弹窗「色彩管理（导出色彩空间）」三个胶囊：保持原图色域 / Display P3 / sRGB。
- `export.rs::encode_out(..., cs)`：三处调用点传入；`keep` 走原 `attach_icc` 透传，否则 `convert_rgb8` 后 `attach_icc_raw`。
- `collage_ui.rs::do_export_collage`：导出前按 `paths` 收集 ICC → `unify_collage_images` → 线程内逐图 `convert_rgb8` → 成品 `attach_icc_raw`。
- `develop_ui.rs::do_export_develop`：修图出图后转换 + 写 ICC（keep 时透传源）。

### 验证
| 用例 | 结果 |
|---|---|
| keep + jpg | 产物 588 B「sRGB built-in」= 源字节直通 |
| p3 + jpg | 598 B「Display P3」 |
| srgb + jpg | 612 B「sRGB IEC61966-2.1」 |
| p3 + png | 598 B Display P3（写入 PNG iCCP） |
| 拼图混色域（有 ICC + 无 ICC）+ keep | 598 B Display P3（统一） |
| 拼图两张都无 ICC + keep | 0 B（零转换直通） |

- `cargo test --release --workspace` **19 passed**（4 条新增 ICC 测试）。
- `cargo build --release --workspace` 通过（3m33s / 4m11s），0 error。
- `cargo clippy --workspace --all-targets` **21** 条均为历史风格类（`if` 可合并、参数 >7、clamp），icc.rs 新增 0 条。
- 体积：`rust/target/release/yingkuang-ui.exe` **18,698,240 B**、`yingkuang-core.exe` **8,558,080 B**；相对 v12.2 workspace 首编的 18,265,600 B，本轮（rawler 双轨 + 色彩管理）合计 +432,640 B（+2.4%）。

### 踩坑
- **workspace 后 exe 在 `rust/target/release/`**，不在 `rust/ui/target/release/`。验证脚本继续用旧路径 → 跑的是旧 exe，「ICC 全 0 B」是假象，排查约 20 分钟。
- PowerShell 内联多行 python 被引号吞 → 一律落 `.py` 文件再跑。
- PowerShell 5.1 `ConvertFrom-Json` 对象不能加新属性 → `settings.json` 用 python 改。
- 控制台 GBK：python `print` 输出 `✓` 会 `UnicodeEncodeError`，脚本输出只用 ASCII。
