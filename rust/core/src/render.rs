//! 渲染核：模板参数 + 四种版式（mat / strip / float / overlay）

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use ab_glyph::{FontArc, FontVec, PxScale};
use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage, RgbaImage};
use imageproc::drawing::{draw_text_mut, text_size};
use serde::{Deserialize, Serialize};

use crate::meta::Meta;

pub fn load_font(path: &str) -> Option<FontArc> {
    let buf = std::fs::read(path).ok()?;
    FontVec::try_from_vec_and_index(buf, 0).ok().map(FontArc::from)
}

fn def_mode() -> String { "mat".into() }
fn def_bar() -> f32 { 12.0 }
fn def_ratio() -> f32 { 4.0 }
fn def_color() -> String { "255,255,255".into() }

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Tpl {
    #[serde(default = "def_mode")] pub mode: String,
    #[serde(default = "def_bar")] pub bar: f32,
    #[serde(default = "def_ratio")] pub ratio: f32,
    #[serde(default)] pub layout: String,
    #[serde(default)] pub logo_pos: String,
    #[serde(default = "def_color")] pub color: String,
    #[serde(default)] pub brand: String,
    #[serde(default)] pub brand_size: Option<f32>,
    #[serde(default)] pub logo_style: Option<String>,
    #[serde(default)] pub shape: Option<String>,
    #[serde(default)] pub bg: Option<String>,
    #[serde(default)] pub radius: Option<f32>,
    #[serde(default)] pub shadow: Option<f32>,
    #[serde(default)] pub third: bool,
    #[serde(default)] pub desc: Option<String>,
    // —— 自由排版（偏移按画布百分比，字号为倍率）——
    #[serde(default)] pub off_model: Option<[f32; 2]>,
    #[serde(default)] pub off_param: Option<[f32; 2]>,
    #[serde(default)] pub off_sub: Option<[f32; 2]>,
    #[serde(default)] pub off_logo: Option<[f32; 2]>,
    #[serde(default)] pub scale_model: Option<f32>,
    #[serde(default)] pub scale_param: Option<f32>,
    #[serde(default)] pub scale_sub: Option<f32>,
    #[serde(default)] pub scale_logo: Option<f32>,
    #[serde(default)] pub font: Option<String>,
    /// 建议画幅：portrait / landscape / square（None = 通用）
    #[serde(default)] pub fits: Option<String>,
    /// 该模板建议显示的内容（逗号分隔，如 "logo,params"）；切模板时写进 UI 开关
    #[serde(default)] pub show: Option<String>,
    /// 色卡：取色数量（None / 0 = 不画色卡）
    #[serde(default)] pub palette_n: Option<usize>,
    /// 色卡形状：dot（圆点）/ square（方块）
    #[serde(default)] pub palette_shape: Option<String>,
    /// 色卡标注：hex / none
    #[serde(default)] pub palette_label: Option<String>,
    /// 海报：背景 solid / gradient / blur
    #[serde(default)] pub poster_bg: Option<String>,
    /// 海报：渐变第二色（"r,g,b"）
    #[serde(default)] pub poster_color2: Option<String>,
    /// 海报：版式 stack（标题+照片+底部带）/ letterbox（上下黑边+字幕）/ split（左照片+右侧票根）
    #[serde(default)] pub poster_layout: Option<String>,
    /// 海报：固定文案（可在右栏改）
    #[serde(default)] pub poster_title: Option<String>,
    #[serde(default)] pub poster_subtitle: Option<String>,
    #[serde(default)] pub poster_footer: Option<String>,
    /// 海报：装饰 none / barcode / lines / dots
    #[serde(default)] pub poster_deco: Option<String>,
    /// 边框装饰：double_line（博物馆双层细线）/ sprocket（35mm胶片齿孔）/ corner_marks（取景器角标）/ film_frame（暗房细框）
    #[serde(default)] pub frame_deco: Option<String>,
}

impl Default for Tpl {
    fn default() -> Self {
        Self {
            mode: def_mode(), bar: def_bar(), ratio: def_ratio(),
            layout: "two".into(), logo_pos: "right".into(), color: def_color(),
            brand: "auto".into(), brand_size: None, logo_style: None,
            shape: None, bg: None, radius: None, shadow: None,
            third: false, desc: None,
            off_model: None, off_param: None, off_sub: None, off_logo: None,
            scale_model: None, scale_param: None, scale_sub: None, scale_logo: None,
            font: None, fits: None, show: None,
            palette_n: None, palette_shape: None, palette_label: None,
            poster_bg: None, poster_color2: None, poster_layout: None,
            poster_title: None, poster_subtitle: None, poster_footer: None, poster_deco: None,
            frame_deco: None,
        }
    }
}

pub fn templates() -> HashMap<String, Tpl> {
    serde_json::from_str(include_str!("../../../templates.json")).unwrap_or_default()
}

/// 数据目录：优先「含 templates.json 的项目根」，开发态从 target\release 向上找，
/// 这样调试与发布写的是同一批 settings.json / user_templates.json。
pub fn data_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    if exe_dir.join("templates.json").exists() {
        return exe_dir;
    }
    let mut cur: &std::path::Path = exe_dir.as_path();
    for _ in 0..4 {
        match cur.parent() {
            Some(up) if up.join("templates.json").exists() => return up.to_path_buf(),
            Some(up) => cur = up,
            None => break,
        }
    }
    exe_dir
}

pub fn user_templates_path() -> PathBuf {
    data_dir().join("user_templates.json")
}

/// 用户自建模板（key 以 "my:" 开头）
pub fn load_user() -> BTreeMap<String, Tpl> {
    std::fs::read_to_string(user_templates_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_user(map: &BTreeMap<String, Tpl>) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(map)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    std::fs::write(user_templates_path(), text)
}

/// 内置 + 用户模板
pub fn templates_all() -> BTreeMap<String, Tpl> {
    let mut m: BTreeMap<String, Tpl> = templates().into_iter().collect();
    for (k, v) in load_user() {
        m.insert(k, v);
    }
    m
}

/// 显示内容开关
#[derive(Clone, Debug)]
pub struct Show {
    pub model: bool,
    pub params: bool,
    pub lens: bool,
    pub author: bool,
    pub date: bool,
    pub gps: bool,
    pub logo: bool,
}

impl Default for Show {
    fn default() -> Self {
        Self { model: true, params: true, lens: true, author: true,
               date: true, gps: true, logo: true }
    }
}

impl Show {
    /// "gps,date,logo" → 关掉对应项（也认中文）
    pub fn hide_from(&mut self, list: &str) {
        for item in list.split([',', ' ', '、']) {
            match item.trim() {
                "model" | "机型" => self.model = false,
                "params" | "参数" => self.params = false,
                "lens" | "镜头" => self.lens = false,
                "author" | "作者" => self.author = false,
                "date" | "时间" => self.date = false,
                "gps" | "位置" | "经纬度" => self.gps = false,
                "logo" | "图标" => self.logo = false,
                _ => {}
            }
        }
    }
    /// 只显示列出的项（模板用，如 "logo,params"）；认中英文
    pub fn only(csv: &str) -> Show {
        let mut s = Show {
            model: false, params: false, lens: false, author: false,
            date: false, gps: false, logo: false,
        };
        for it in csv.split([',', ' ', '|', '\u{ff0c}']) {
            match it.trim().to_ascii_lowercase().as_str() {
                "model" | "\u{673a}\u{578b}" => s.model = true,
                "params" | "param" | "\u{53c2}\u{6570}" => s.params = true,
                "lens" | "\u{955c}\u{5934}" => s.lens = true,
                "author" | "\u{4f5c}\u{8005}" => s.author = true,
                "date" | "\u{65f6}\u{95f4}" | "\u{65e5}\u{671f}" => s.date = true,
                "gps" | "\u{4f4d}\u{7f6e}" => s.gps = true,
                "logo" | "\u{6807}\u{8bc6}" => s.logo = true,
                _ => {}
            }
        }
        s
    }

    /// 反向写成模板的 `show` 字段：全开 = None（等价"不限制"），否则只列开启项
    pub fn to_csv(&self) -> Option<String> {
        if self.model && self.params && self.lens && self.author
            && self.date && self.gps && self.logo
        {
            return None;
        }
        let mut v: Vec<&str> = Vec::new();
        if self.model { v.push("model"); }
        if self.params { v.push("params"); }
        if self.lens { v.push("lens"); }
        if self.author { v.push("author"); }
        if self.date { v.push("date"); }
        if self.gps { v.push("gps"); }
        if self.logo { v.push("logo"); }
        // 全关要写成 "none"（空串会被当成"不限制"，重载后变全开）
        if v.is_empty() {
            return Some("none".to_string());
        }
        Some(v.join(","))
    }

}

pub struct Ctx {
    pub bold: Option<FontArc>,
    pub reg: Option<FontArc>,
    pub logo_dir: String,
    pub show: Show,
}

impl Default for Ctx {
    fn default() -> Self {
        Self { bold: None, reg: None, logo_dir: "assets/logo_png".to_string(),
               show: Show::default() }
    }
}

fn parse_rgb(s: &str) -> [u8; 3] {
    let mut out = [255u8; 3];
    for (i, p) in s.split(',').take(3).enumerate() {
        if let Ok(v) = p.trim().parse::<i32>() {
            out[i] = v.clamp(0, 255) as u8;
        }
    }
    out
}

fn is_dark(s: &str) -> bool {
    let c = parse_rgb(s);
    (c[0] as f32 + c[1] as f32 + c[2] as f32) / 3.0 < 110.0
}

/// 居中裁切到指定比例
fn cover(im: &RgbImage, rw: f32, rh: f32) -> RgbImage {
    let (w, h) = (im.width() as f32, im.height() as f32);
    let t = rw / rh;
    if w / h > t {
        let nw = (h * t).round() as u32;
        let x = ((w - nw as f32) / 2.0) as u32;
        imageops::crop_imm(im, x, 0, nw.max(1), im.height()).to_image()
    } else if w / h < t {
        let nh = (w / t).round() as u32;
        let y = ((h - nh as f32) / 2.0) as u32;
        imageops::crop_imm(im, 0, y, im.width(), nh.max(1)).to_image()
    } else {
        im.clone()
    }
}

/// 一次算完的自适应字号：先按比例缩，再补一次微调（原来是逐像素循环）
fn fit_size(font: &FontArc, size: f32, text: &str, max_w: f32, floor: f32) -> f32 {
    if text.is_empty() || max_w <= 8.0 {
        return size;
    }
    let w0 = text_size(PxScale::from(size), font, text).0 as f32;
    if w0 <= max_w {
        return size;
    }
    let mut s = (size * (max_w / w0).max(floor)).max(8.0);
    // 字宽不是严格线性，缩完再校一次
    let w1 = text_size(PxScale::from(s), font, text).0 as f32;
    if w1 > max_w {
        s = (s * (max_w / w1) * 0.99).max(8.0);
    }
    s
}

fn draw(canvas: &mut RgbImage, font: &FontArc, size: f32, x: f32, y: f32, text: &str, c: [u8; 3]) {
    if text.is_empty() {
        return;
    }
    draw_text_mut(canvas, Rgb(c), x.round() as i32, y.round() as i32, PxScale::from(size), font, text);
}

/// 用 fast_image_resize 缩放（社区基准比 imageops::resize 快 2.9–14×）
pub fn resize_fast(src: &RgbImage, w: u32, h: u32) -> RgbImage {
    use fast_image_resize as fr;
    let (w, h) = (w.max(1), h.max(1));
    if src.width() == w && src.height() == h {
        return src.clone();
    }
    let view = match fr::images::ImageRef::new(
        src.width(), src.height(), src.as_raw(), fr::PixelType::U8x3) {
        Ok(v) => v,
        Err(_) => return imageops::resize(src, w, h, FilterType::Lanczos3),
    };
    let mut dst = fr::images::Image::new(w, h, fr::PixelType::U8x3);
    let mut resizer = fr::Resizer::new();
    let opts = fr::ResizeOptions::new()
        .resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3));
    if resizer.resize(&view, &mut dst, &opts).is_err() {
        return imageops::resize(src, w, h, FilterType::Lanczos3);
    }
    RgbImage::from_raw(w, h, dst.into_vec()).unwrap_or_else(|| RgbImage::new(w, h))
}

/// 超宽时截断并加省略号（再缩字号也放不下的长文案）
fn truncate_to(font: &FontArc, size: f32, text: &str, max_w: f32) -> String {
    if max_w <= 8.0 || text_w(font, size, text) <= max_w {
        return text.to_string();
    }
    let ell = text_w(font, size, "…");
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        if text_w(font, size, &probe) + ell > max_w {
            break;
        }
        out = probe;
    }
    out.push('…');
    out
}

fn text_w(font: &FontArc, size: f32, text: &str) -> f32 {
    text_size(PxScale::from(size), font, text).0 as f32
}

// ---------------------------------------------------------------- 品牌
const BRAND_KEYS: &[(&str, &str)] = &[
    ("XIAOMI", "xiaomi"), ("LEICA", "leica"), ("SONY", "sony"), ("NIKON", "nikon"),
    ("CANON", "canon"), ("FUJI", "fujifilm"), ("PANASONIC", "lumix"), ("LUMIX", "lumix"),
    ("OLYMPUS", "olympus"), ("OM DIGITAL", "olympus"), ("HASSELBLAD", "hasselblad"),
    ("PENTAX", "pentax"), ("RICOH", "ricoh"), ("SIGMA", "sigma"), ("SONGDIAN", "songdian"),
    ("VIVO", "vivo"), ("IQOO", "vivo"), ("OPPO", "oppo"), ("ONEPLUS", "oppo"),
    ("HUAWEI", "huawei"), ("HONOR", "honor"), ("SAMSUNG", "samsung"),
    ("DJI", "dji"), ("APPLE", "apple"),
];

fn detect_brand(m: &Meta) -> String {
    let k = format!("{} {}", m.make, m.model_raw()).to_uppercase();
    for (needle, key) in BRAND_KEYS {
        if k.contains(needle) {
            return (*key).to_string();
        }
    }
    "unknown".into()
}

fn logo_base(brand: &str) -> &str {
    match brand {
        "lumix" => "panasonic",
        "xiaomi" => "xiaomi-official",
        other => other,
    }
}

fn exists(p: &str) -> bool {
    if std::path::Path::new(p).is_file() {
        return true;
    }
    // 文件不存在时看编译期内嵌表（单文件 exe 靠这个）
    let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
    crate::embedded::logo(name).is_some()
}

/// 品牌徽章（官方方块）：nikon 黄底、xiaomi 橙块
fn badge_file(dir: &str, brand: &str) -> Option<String> {
    let base = logo_base(brand);
    for name in [format!("{}-badge.png", base), format!("{}.png", base)] {
        let p = format!("{}/{}", dir, name);
        if exists(&p) {
            return Some(p);
        }
    }
    None
}

/// 字标：{brand}-w/b.png，缺了再退回 {brand}.png
fn word_file(dir: &str, brand: &str, white: bool) -> Option<String> {
    let base = logo_base(brand);
    let cands = if white {
        [format!("{}-w.png", base), format!("{}.png", base)]
    } else {
        [format!("{}-b.png", base), format!("{}.png", base)]
    };
    for name in cands {
        let p = format!("{}/{}", dir, name);
        if exists(&p) {
            return Some(p);
        }
    }
    None
}

/// 台标图缓存：同一张 logo 在 31 个缩略图里被反复裁边，磁盘读+全图 alpha 扫描很贵
fn trim_cache() -> &'static Mutex<HashMap<String, RgbaImage>> {
    static C: OnceLock<Mutex<HashMap<String, RgbaImage>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_trim(path: &str) -> Option<RgbaImage> {
    if let Ok(m) = trim_cache().lock() {
        if let Some(v) = m.get(path) {
            return Some(v.clone());
        }
    }
    let img = match image::open(path) {
        Ok(i) => i.to_rgba8(),
        Err(_) => {
            // 磁盘上没有就取内嵌副本（绿色版/单文件 exe）
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            let bytes = crate::embedded::logo(name)?;
            image::load_from_memory(bytes).ok()?.to_rgba8()
        }
    };
    let mut min_x = img.width();
    let mut min_y = img.height();
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for (x, y, px) in img.enumerate_pixels() {
        if px[3] > 8 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if max_x <= min_x || max_y <= min_y {
        return None;
    }
    let cropped = imageops::crop_imm(&img, min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
        .to_image();
    if let Ok(mut m) = trim_cache().lock() {
        m.insert(path.to_string(), cropped.clone());
    }
    Some(cropped)
}

fn paste_alpha(canvas: &mut RgbImage, logo: &RgbaImage, bx: i32, by: i32) {
    for (x, y, px) in logo.enumerate_pixels() {
        let (cx, cy) = (bx + x as i32, by + y as i32);
        if cx < 0 || cy < 0 || cx >= canvas.width() as i32 || cy >= canvas.height() as i32 {
            continue;
        }
        let a = px[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        let d = canvas.get_pixel_mut(cx as u32, cy as u32);
        for c in 0..3 {
            d[c] = (px[c] as f32 * a + d[c] as f32 * (1.0 - a)).round() as u8;
        }
    }
}

/// 在 (x, y) 处画品牌标：
/// nikon → 官方黄块徽章；leica / xiaomi → 红点 + LEICA 字标；其它 → 品牌字标；无图 → 文字
/// 选 logo 图片：返回 (图, 是否红点样式)
fn pick_logo(ctx: &Ctx, brand: &str, white: bool, style: &str) -> (Option<RgbaImage>, bool) {
    let auto = style.is_empty() || style == "auto";
    let want_badge = style == "badge" || (auto && brand == "nikon");
    let want_dot = style == "dot" || (auto && (brand == "leica" || brand == "xiaomi"));
    let mut img: Option<RgbaImage> = None;
    let mut is_dot = false;
    if want_badge {
        img = badge_file(&ctx.logo_dir, brand).and_then(|p| load_trim(&p));
    }
    if img.is_none() && want_dot {
        is_dot = true;
        img = word_file(&ctx.logo_dir, "leica", white).and_then(|p| load_trim(&p));
    }
    if img.is_none() {
        img = word_file(&ctx.logo_dir, brand, white).and_then(|p| load_trim(&p));
    }
    (img, is_dot)
}

/// 无字标图时的兜底文字
fn brand_label(brand: &str) -> &str {
    match brand {
        "apple" => "iPhone",
        "samsung" => "SAMSUNG",
        "honor" => "HONOR",
        "vivo" => "ZEISS",
        "oppo" => "HASSELBLAD",
        "huawei" => "XMAGE",
        "sigma" => "SIGMA",
        "songdian" => "SONGDIAN",
        other => other,
    }
}

/// 按目标高度 h 计算 logo 实际占宽（用于给文字让位，避免重叠）
fn logo_width(ctx: &Ctx, brand: &str, h: f32, style: &str, white: bool) -> f32 {
    match pick_logo(ctx, brand, white, style) {
        (Some(im), is_dot) => {
            let k = h / im.height().max(1) as f32;
            let mut w = im.width() as f32 * k;
            if is_dot {
                w += h * 0.60 + h * 0.24;
            }
            w + h * 0.34   // 与机型文字之间的呼吸位
        }
        _ => {
            // 与 draw_logo 的兜底文字保持一致（否则文字 logo 会压住机型）
            match &ctx.bold {
                Some(f) => text_w(f, h * 0.9, brand_label(brand)) + h * 0.35,
                None => h * 2.6,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_logo(canvas: &mut RgbImage, ctx: &Ctx, brand: &str, x: f32, y: f32,
             h: f32, align: &str, white: bool, style: &str) -> f32 {
    let brand = brand.to_string();
    let (img, is_dot) = pick_logo(ctx, &brand, white, style);

    // 无图：用文字代替（iPhone / 三星 / 荣耀等只有字标的品牌）
    if img.is_none() {
        let font = match &ctx.bold {
            Some(f) => f,
            None => return 0.0,
        };
        if brand == "unknown" {
            return 0.0;
        }
        let label = brand_label(&brand);
        let size = h * 0.9;
        let tw = text_w(font, size, label);
        let x0 = match align {
            "right" => x - tw,
            "center" => x - tw / 2.0,
            _ => x,
        };
        let c = if white { [255u8, 255, 255] } else { [30u8, 30, 30] };
        draw(canvas, font, size, x0, y + h * 0.04, label, c);
        return tw;
    }

    let logo = img.unwrap();
    let dot_w = if is_dot { h * 0.60 + h * 0.24 } else { 0.0 };
    let w = h * logo.width() as f32 / logo.height() as f32;
    let total = dot_w + w;
    let x0 = match align {
        "right" => x - total,
        "center" => x - total / 2.0,
        _ => x,
    };
    if is_dot {
        let d = h * 0.60;
        let cy = y + h * 0.5;
        let cx = x0 + d / 2.0;
        let r = d / 2.0;
        let n = (r * 2.0).max(4.0) as i32;
        for iy in 0..n {
            for ix in 0..n {
                let px = cx - r + ix as f32;
                let py = cy - r + iy as f32;
                let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                if dist <= r && px >= 0.0 && py >= 0.0
                    && (px as u32) < canvas.width() && (py as u32) < canvas.height() {
                    canvas.put_pixel(px as u32, py as u32, Rgb([227, 6, 19]));
                }
            }
        }
    }
    let scaled = imageops::resize(&logo, w.max(1.0) as u32, h.max(1.0) as u32, FilterType::Lanczos3);
    paste_alpha(canvas, &scaled, (x0 + dot_w).round() as i32, y.round() as i32);
    total
}

// ---------------------------------------------------------------- 主入口
pub fn render(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let mut img = im.clone();
    if let Some(sh) = &t.shape {
        if let Some((a, b)) = sh.split_once(':') {
            if let (Ok(a), Ok(b)) = (a.parse::<f32>(), b.parse::<f32>()) {
                img = cover(&img, a, b);
            }
        }
    }
    match t.mode.as_str() {
        "float" => render_float(&img, m, t, ctx),
        "overlay" => render_overlay(&img, m, t, ctx),
        "side" => render_side(&img, m, t, ctx),
        "corner" => render_corner(&img, m, t, ctx),
        "inset" => render_inset(&img, m, t, ctx),
        "panel" => render_panel(&img, m, t, ctx),
        "poster" => render_poster(&img, m, t, ctx),
        _ => render_flat(&img, m, t, ctx),
    }
}

fn sub_line(m: &Meta, show: &Show) -> String {
    let mut bits: Vec<String> = Vec::new();
    if show.lens && !m.lens.is_empty() { bits.push(m.lens.clone()); }
    if show.author && !m.author_text().is_empty() { bits.push(m.author_text().to_string()); }
    if show.date && !m.date.is_empty() { bits.push(m.date.clone()); }
    if show.gps && !m.gps_text().is_empty() { bits.push(m.gps_text().to_string()); }
    bits.join("  |  ")
}

fn brand_of(m: &Meta, t: &Tpl) -> String {
    if t.brand.is_empty() || t.brand == "auto" {
        detect_brand(m)
    } else {
        t.brand.clone()
    }
}

// ---------------------------------------------------------------- mat / strip
fn draw_frame_deco(canvas: &mut RgbImage, ox: u32, oy: u32, w: u32, h: u32, pad: u32, dark: bool, deco: &str) {
    let (cw, ch) = (canvas.width(), canvas.height());
    let short = w.min(h) as f32;
    let stroke_px = (short * 0.0022).round().max(1.0) as i32;
    let put = |img: &mut RgbImage, x: i32, y: i32, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
            img.put_pixel(x as u32, y as u32, Rgb(c));
        }
    };
    let draw_rect_line = |img: &mut RgbImage, x0: i32, y0: i32, x1: i32, y1: i32, thick: i32, c: [u8; 3]| {
        for t in 0..thick {
            for x in (x0 - t)..=(x1 + t) {
                put(img, x, y0 - t, c);
                put(img, x, y1 + t, c);
            }
            for y in (y0 - t)..=(y1 + t) {
                put(img, x0 - t, y, c);
                put(img, x1 + t, y, c);
            }
        }
    };
    match deco {
        "double_line" => {
            let gap = ((pad as f32 * 0.34).round() as i32).max(4);
            let c = if dark { [198, 174, 128] } else { [176, 152, 108] };
            draw_rect_line(canvas, ox as i32 - gap, oy as i32 - gap, (ox + w) as i32 + gap - 1, (oy + h) as i32 + gap - 1, stroke_px, c);
        }
        "film_frame" => {
            let gap = ((pad as f32 * 0.25).round() as i32).max(3);
            let c = if dark { [220, 220, 224] } else { [45, 45, 48] };
            draw_rect_line(canvas, ox as i32 - gap, oy as i32 - gap, (ox + w) as i32 + gap - 1, (oy + h) as i32 + gap - 1, stroke_px, c);
        }
        "corner_marks" => {
            let gap = ((pad as f32 * 0.32).round() as i32).max(4);
            let arm = (short * 0.032).round().max(10.0) as i32;
            let c = if dark { [200, 200, 206] } else { [75, 78, 86] };
            let (lx, ty) = (ox as i32 - gap, oy as i32 - gap);
            let (rx, by) = ((ox + w) as i32 + gap - 1, (oy + h) as i32 + gap - 1);
            for t in 0..stroke_px {
                for d in 0..arm {
                    put(canvas, lx + d, ty - t, c); put(canvas, lx - t, ty + d, c);
                    put(canvas, rx - d, ty - t, c); put(canvas, rx + t, ty + d, c);
                    put(canvas, lx + d, by + t, c); put(canvas, lx - t, by - d, c);
                    put(canvas, rx - d, by + t, c); put(canvas, rx + t, by - d, c);
                }
            }
        }
        "sprocket" => {
            // 35mm 胶片上下齿孔
            let hole_h = ((oy as f32 * 0.44).round() as i32).max(8);
            let hole_w = ((hole_h as f32 * 0.72).round() as i32).max(6);
            let step = (hole_w as f32 * 2.15).round() as i32;
            let hc = if dark { [235, 232, 225] } else { [34, 34, 36] };
            let top_y = (oy as i32 - hole_h) / 2;
            let bot_y = (oy + h) as i32 + ((ch as i32 - (oy + h) as i32) / 2).min(oy as i32) - hole_h / 2;
            let mut x = ox as i32 + step / 3;
            while x + hole_w < (ox + w) as i32 {
                for yy in top_y..(top_y + hole_h) {
                    for xx in x..(x + hole_w) {
                        put(canvas, xx, yy, hc);
                    }
                }
                if bot_y > (oy + h) as i32 && bot_y + hole_h < ch as i32 {
                    for yy in bot_y..(bot_y + hole_h) {
                        for xx in x..(x + hole_w) {
                            put(canvas, xx, yy, hc);
                        }
                    }
                }
                x += step;
            }
        }
        "stamp" => {
            // 复古邮票齿孔：四边外缘半圆锯齿 + 内细框
            let r = ((pad as f32 * 0.28).round() as i32).max(5);
            let step = (r as f32 * 2.85).round() as i32;
            let hole_c = if dark { [28, 28, 32] } else { [226, 224, 218] };
            let carve = |img: &mut RgbImage, cx: i32, cy: i32, rad: i32| {
                let r2 = (rad * rad) as i32;
                for dy in -rad..=rad {
                    for dx in -rad..=rad {
                        if dx * dx + dy * dy <= r2 {
                            put(img, cx + dx, cy + dy, hole_c);
                        }
                    }
                }
            };
            let mut x = step / 2;
            while x < cw as i32 {
                carve(canvas, x, 0, r);
                carve(canvas, x, ch as i32 - 1, r);
                x += step;
            }
            let mut y = step / 2;
            while y < ch as i32 {
                carve(canvas, 0, y, r);
                carve(canvas, cw as i32 - 1, y, r);
                y += step;
            }
            let gap = ((pad as f32 * 0.26).round() as i32).max(3);
            let lc = if dark { [160, 152, 138] } else { [186, 174, 152] };
            draw_rect_line(canvas, ox as i32 - gap, oy as i32 - gap, (ox + w) as i32 + gap - 1, (oy + h) as i32 + gap - 1, stroke_px, lc);
        }
        "dashed" => {
            // 手作缝线虚线框
            let gap = ((pad as f32 * 0.34).round() as i32).max(4);
            let dash = (short * 0.016).round().max(6.0) as i32;
            let step = dash * 2;
            let c = if dark { [196, 188, 172] } else { [138, 128, 114] };
            let (lx, ty) = (ox as i32 - gap, oy as i32 - gap);
            let (rx, by) = ((ox + w) as i32 + gap - 1, (oy + h) as i32 + gap - 1);
            let mut x = lx;
            while x <= rx {
                let x_end = (x + dash).min(rx);
                for xx in x..=x_end {
                    for t in 0..stroke_px {
                        put(canvas, xx, ty - t, c);
                        put(canvas, xx, by + t, c);
                    }
                }
                x += step;
            }
            let mut y = ty;
            while y <= by {
                let y_end = (y + dash).min(by);
                for yy in y..=y_end {
                    for t in 0..stroke_px {
                        put(canvas, lx - t, yy, c);
                        put(canvas, rx + t, yy, c);
                    }
                }
                y += step;
            }
        }
        "tape" => {
            // 手账四角斜贴半透明和纸胶带
            let len = (short * 0.11).round().max(26.0);
            let half_w = (short * 0.024).round().max(6.0);
            let tape_c: [f32; 3] = if dark { [226.0, 206.0, 172.0] } else { [218.0, 198.0, 162.0] };
            let alpha = 0.62f32;
            let corners = [
                (ox as f32 + len * 0.18, oy as f32 + len * 0.18, -0.785f32),
                ((ox + w) as f32 - len * 0.18, oy as f32 + len * 0.18, 0.785f32),
                (ox as f32 + len * 0.18, (oy + h) as f32 - len * 0.18, 0.785f32),
                ((ox + w) as f32 - len * 0.18, (oy + h) as f32 - len * 0.18, -0.785f32),
            ];
            for (tcx, tcy, ang) in corners {
                let (ca, sa) = (ang.cos(), ang.sin());
                let rad = (len * 0.6 + half_w).ceil() as i32;
                let (icx, icy) = (tcx.round() as i32, tcy.round() as i32);
                for dy in -rad..=rad {
                    for dx in -rad..=rad {
                        let u = dx as f32 * ca + dy as f32 * sa;
                        let v = -dx as f32 * sa + dy as f32 * ca;
                        if u.abs() <= len * 0.5 && v.abs() <= half_w {
                            let (px, py) = (icx + dx, icy + dy);
                            if px >= 0 && py >= 0 && (px as u32) < cw && (py as u32) < ch {
                                let p = canvas.get_pixel_mut(px as u32, py as u32);
                                for i in 0..3 {
                                    p[i] = (p[i] as f32 * (1.0 - alpha) + tape_c[i] * alpha).round() as u8;
                                }
                            }
                        }
                    }
                }
            }
        }
        "contact_sheet" => {
            // 120 暗房接触印相：细白内框 + 顶部焦糖橙定位三角标
            let gap = ((pad as f32 * 0.24).round() as i32).max(3);
            draw_rect_line(canvas, ox as i32 - gap, oy as i32 - gap, (ox + w) as i32 + gap - 1, (oy + h) as i32 + gap - 1, stroke_px, [215, 215, 220]);
            let amber = [245, 142, 46];
            let tri_h = ((oy as f32 * 0.34).round() as i32).max(6);
            for frac in [0.18f32, 0.50, 0.82] {
                let mx = ox as i32 + (w as f32 * frac).round() as i32;
                let by = (oy as i32 / 2) + tri_h / 2;
                for row in 0..tri_h {
                    let span = (tri_h - row) / 2;
                    for dx in -span..=span {
                        put(canvas, mx + dx, by - row, amber);
                    }
                }
            }
        }
        _ => {}
    }
}

/// mat / strip 的版面度量（渲染与 layout_info 必须用同一份）
pub fn flat_metrics(w: u32, h: u32, t: &Tpl) -> (u32, u32) {
    let short = w.min(h) as f32;
    let ratio = if t.ratio > 0.0 { t.ratio } else { 4.0 };
    let pad = ((short * ratio / 100.0).round() as u32).max((short * 0.004).round() as u32);
    let bar = if t.bar > 0.0 { (short * t.bar / 100.0).round() as u32 } else { 0 };
    (pad, bar)
}

/// 版面信息：告诉调用方原图贴在哪、成品多大、能不能靠裁切还原
#[derive(Clone, Debug)]
pub struct LayoutInfo {
    pub pad: u32,
    pub bar: u32,
    pub ox: u32,
    pub oy: u32,
    pub orig_w: u32,
    pub orig_h: u32,
    pub canvas_w: u32,
    pub canvas_h: u32,
    /// 纯加边（mat/strip、无 shape 裁切）时为 true —— 裁掉边框即可拿回原图
    pub restorable: bool,
}

/// 画幅方向：landscape / portrait / square（6% 容差）
pub fn orient_of(w: u32, h: u32) -> &'static str {
    let (wf, hf) = (w as f32, h as f32);
    if wf > hf * 1.06 { "landscape" }
    else if hf > wf * 1.06 { "portrait" }
    else { "square" }
}

pub fn layout_info(im: &RgbImage, t: &Tpl) -> LayoutInfo {
    let (w, h) = (im.width(), im.height());
    let restorable = matches!(t.mode.as_str(), "mat" | "strip" | "side" | "float" | "poster") && t.shape.is_none();
    match t.mode.as_str() {
        "strip" => {
            let (_, bar) = flat_metrics(w, h, t);
            LayoutInfo {
                pad: 0, bar, ox: 0, oy: 0,
                orig_w: w, orig_h: h, canvas_w: w, canvas_h: h + bar, restorable,
            }
        }
        "side" => {
            let short = w.min(h) as f32;
            let pad = ((short * t.bar / 100.0).round() as u32).max(2);
            let col = ((w as f32 * t.ratio / 100.0).round() as u32).max(48);
            let left = t.layout != "right";
            let ox = if left { pad + col } else { pad };
            LayoutInfo {
                pad, bar: 0, ox, oy: pad,
                orig_w: w, orig_h: h,
                canvas_w: w + pad * 2 + col, canvas_h: h + pad * 2, restorable,
            }
        }
        _ => {
            let (pad, bar) = flat_metrics(w, h, t);
            LayoutInfo {
                pad, bar, ox: pad, oy: pad,
                orig_w: w, orig_h: h,
                canvas_w: w + pad * 2, canvas_h: h + pad + bar.max(pad), restorable,
            }
        }
    }
}

/// 精确版面信息（含 float 与 poster 的动态底栏高度，供裁切还原索引使用）
pub fn layout_info_ctx(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> LayoutInfo {
    let (w, h) = (im.width(), im.height());
    let restorable = matches!(t.mode.as_str(), "mat" | "strip" | "side" | "float" | "poster") && t.shape.is_none();
    match t.mode.as_str() {
        "float" => {
            let g = float_geom(im, m, t, ctx);
            LayoutInfo {
                pad: g.pad, bar: 0, ox: g.pad, oy: g.pad,
                orig_w: w, orig_h: h, canvas_w: g.cw, canvas_h: g.ch, restorable,
            }
        }
        "poster" => {
            let short = w.min(h) as f32;
            let title = t.poster_title.as_deref().unwrap_or("");
            let subtitle = t.poster_subtitle.as_deref().unwrap_or("");
            let footer = t.poster_footer.as_deref().unwrap_or("");
            let deco = t.poster_deco.as_deref().unwrap_or("none");
            let mut band_c = short * 0.02;
            if deco != "none" { band_c += short * 0.055; }
            if ctx.show.logo { band_c += short * 0.032; }
            if ctx.show.model { band_c += short * 0.032; }
            if ctx.show.params { band_c += short * 0.028; }
            if !sub_line(m, &ctx.show).is_empty() { band_c += short * 0.022; }
            if !footer.is_empty() { band_c += short * 0.026; }
            let mut lb_c = band_c;
            if !title.is_empty() { lb_c += short * 0.065; }
            if !subtitle.is_empty() { lb_c += short * 0.036; }
            let (cw, ch, px, py, _, _) = poster_geom(
                im, t, !title.is_empty() || !subtitle.is_empty(),
                band_c.round() as u32, lb_c.round() as u32,
            );
            LayoutInfo {
                pad: px, bar: 0, ox: px, oy: py,
                orig_w: w, orig_h: h, canvas_w: cw, canvas_h: ch, restorable,
            }
        }
        _ => layout_info(im, t),
    }
}

fn render_flat(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let (pad, bar) = flat_metrics(w, h, t);

    let (cw, ch, ox, oy) = if t.mode == "strip" {
        (w, h + bar, 0u32, 0u32)
    } else {
        (w + pad * 2, h + pad + bar.max(pad), pad, pad)
    };

    let dark = is_dark(&t.color);
    let mut canvas = RgbImage::from_pixel(cw, ch, Rgb(parse_rgb(&t.color)));
    imageops::replace(&mut canvas, im, ox as i64, oy as i64);
    if let Some(deco) = t.frame_deco.as_deref() {
        draw_frame_deco(&mut canvas, ox, oy, w, h, pad, dark, deco);
    }

    if bar == 0 {
        return canvas;
    }
    let inset = (short * 0.030).round() as u32;
    let lx = if t.mode == "mat" { ox } else { ox + inset };
    let rx = if t.mode == "mat" { cw - pad } else { cw - inset };
    let bar_top = (oy + h) as f32;
    let avail = (rx - lx) as f32;

    let bold = match &ctx.bold {
        Some(f) => f,
        None => return canvas,
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);

    let fl = (short * 0.005).max(6.0);
    let boost = if t.layout == "center" { 1.18 } else { 1.0 };
    let sf = |v: Option<f32>| v.unwrap_or(1.0).clamp(0.3, 3.0);
    let mut fs_model = (short * 0.0250 * boost * sf(t.scale_model)).round().max(fl);
    let mut fs_param = (short * 0.0192 * boost * sf(t.scale_param)).round().max(fl);
    let mut fs_sub = (short * 0.0152 * boost * sf(t.scale_sub)).round().max(fl);
    let logo_h = (short * 0.0245 * t.brand_size.unwrap_or(1.0) * sf(t.scale_logo)).round().max(fl);

    // 偏移：按画布百分比解析成像素
    let dxy = |o: Option<[f32; 2]>| match o {
        Some(v) => (v[0] * cw as f32 / 100.0, v[1] * ch as f32 / 100.0),
        None => (0.0, 0.0),
    };
    let (omx, omy) = dxy(t.off_model);
    let (opx, opy) = dxy(t.off_param);
    let (osx, osy) = dxy(t.off_sub);
    let (olx, oly) = dxy(t.off_logo);

    let brand = brand_of(m, t);
    let logo_style = t.logo_style.clone().unwrap_or_else(|| "auto".to_string());
    let has_logo = ctx.show.logo && brand != "unknown";
    let model_txt = if ctx.show.model { m.model_short() } else { String::new() };
    let mut param_txt = if ctx.show.params { m.params() } else { String::new() };
    let allow_sub = t.mode == "mat" || t.third;
    if !allow_sub && ctx.show.gps && !m.gps_text().is_empty() {
        param_txt = if param_txt.is_empty() {
            m.gps_text().to_string()
        } else {
            format!("{}  |  {}", param_txt, m.gps_text())
        };
    }
    let sub_txt = if allow_sub { sub_line(m, &ctx.show) } else { String::new() };

    let logo_w = if has_logo {
        logo_width(ctx, &brand, logo_h, &logo_style, dark)
    } else {
        0.0
    };
    fs_model = fit_size(bold, fs_model, &model_txt, avail - logo_w, 0.55);
    fs_param = fit_size(reg, fs_param, &param_txt, avail, 0.55);
    fs_sub = fit_size(reg, fs_sub, &sub_txt, avail, 0.55);
    let param_txt = truncate_to(reg, fs_param, &param_txt, avail);
    let sub_txt = truncate_to(reg, fs_sub, &sub_txt, avail);

    let h1 = fs_model * 1.52;
    let h2 = fs_param * 1.48;
    let h3 = fs_sub * 1.34;

    let c_strong = if dark { [244, 244, 244] } else { [20, 20, 20] };
    let c_mid = if dark { [198, 198, 198] } else { [74, 74, 74] };
    let c_faint = if dark { [158, 158, 158] } else { [122, 122, 122] };

    // ---- 行内容 + 对齐方式（two / one / right / center 四种版式）----
    #[derive(Clone, Copy, PartialEq)]
    enum Al { Left, Right, Center }
    let al = match t.layout.as_str() {
        "right" => Al::Right,
        "center" => Al::Center,
        _ => Al::Left,
    };
    let single = t.layout == "one";

    let mut lines: Vec<(String, f32, [u8; 3], f32, bool)> = Vec::new(); // (text, size, color, line_h, bold)
    if single {
        let fs_one = (short * 0.0185 * boost * sf(t.scale_model)).round().max(fl);
        let mut line = model_txt.clone();
        if !param_txt.is_empty() {
            line.push_str("  ");
            line.push_str(&param_txt);
        }
        if !sub_txt.is_empty() {
            line.push_str("  |  ");
            line.push_str(&sub_txt);
        }
        let fs = fit_size(reg, fs_one, &line, avail - logo_w, 0.55);
        let line = truncate_to(reg, fs, &line, avail - logo_w);
        lines.push((line, fs, c_strong, fs * 1.52, false));
    } else {
        lines.push((model_txt.clone(), fs_model, c_strong, h1, true));
        if !param_txt.is_empty() {
            lines.push((param_txt.clone(), fs_param, c_mid, h2, false));
        }
        if !sub_txt.is_empty() {
            lines.push((sub_txt.clone(), fs_sub, c_faint, h3, false));
        }
    }

    // 色卡行占掉 band 顶部，文字整体下移
    let band_h = (ch - (oy + h)) as f32;
    let pal_n = t.palette_n.unwrap_or(0);
    let pal_h = if pal_n > 0 {
        draw_palette_row(&mut canvas, im, t, pal_n, lx as f32, rx as f32, bar_top, band_h, reg)
    } else {
        0.0
    };
    let total_h: f32 = lines.iter().map(|l| l.3).sum();
    let rest = (band_h - pal_h).max(0.0);
    let y0 = bar_top + pal_h + (rest * 0.10).max((rest - total_h) / 2.0);

    let has_logo_row0 = has_logo && t.logo_pos != "center";
    let mut y = y0;
    for (i, (txt, fs, col, lh, is_bold)) in lines.iter().enumerate() {
        let font = if *is_bold { bold } else { reg };
        let tw = text_w(font, *fs, txt);
        // 机型行若有 logo，文字让位
        // 只有 logo 在右侧时才需要给右对齐/居中的机型行让位
        let shift = if i == 0 && has_logo_row0 && t.logo_pos != "left" { logo_w } else { 0.0 };
        // logo 在左时，机型行整体右移让位
        let left_shift = if i == 0 && has_logo && t.logo_pos == "left" { logo_w } else { 0.0 };
        let x = match al {
            Al::Left => lx as f32 + left_shift,
            Al::Right => (rx as f32 - tw - shift).max(lx as f32),
            Al::Center => ((lx + rx) as f32 / 2.0 - tw / 2.0 - shift / 2.0).max(lx as f32),
        };
        let (dx, dy) = if i == 0 { (omx, omy) }
                       else if i == 1 { (opx, opy) }
                       else { (osx, osy) };
        draw(&mut canvas, font, *fs, x + dx, y + dy, txt, *col);
        if i == 0 && has_logo {
            let lh_row = *lh;
            let ly = y + (fs - logo_h) * 0.5;
            let _ = lh_row;
            match t.logo_pos.as_str() {
                "left" => {
                    draw_logo(&mut canvas, ctx, &brand, lx as f32 + olx, ly + oly, logo_h, "left", dark, &logo_style);
                }
                "center" => {
                    draw_logo(&mut canvas, ctx, &brand, x + tw + logo_w * 0.35 + olx,
                              ly + oly, logo_h, "left", dark, &logo_style);
                }
                _ => {
                    draw_logo(&mut canvas, ctx, &brand, rx as f32 + olx, ly + oly, logo_h, "right", dark, &logo_style);
                }
            }
        }
        y += *lh;
    }
    canvas
}

// ---------------------------------------------------------------- overlay
// ================= side / corner / inset 三种版式（参考印象边框、简约边框、白边边框） =================

/// 圆角矩形填充（RgbImage 版，用于参数胶囊）
fn fill_round(canvas: &mut RgbImage, x0: i32, y0: i32, w: u32, h: u32, r: u32, c: [u8; 3]) {
    fill_round_alpha(canvas, x0, y0, w, h, r, c, 1.0)
}

/// 圆角矩形填充（可带透明度，用于色卡面板这类要透出背景的元素）
#[allow(clippy::too_many_arguments)]
fn fill_round_alpha(canvas: &mut RgbImage, x0: i32, y0: i32, w: u32, h: u32, r: u32,
                    c: [u8; 3], alpha: f32) {
    if w == 0 || h == 0 {
        return;
    }
    let (cw, ch) = (canvas.width() as i32, canvas.height() as i32);
    let ri = (r.min(w / 2).min(h / 2)) as i32;
    let wi = w as i32;
    let hi = h as i32;
    for yy in 0..hi {
        for xx in 0..wi {
            let (px, py) = (x0 + xx, y0 + yy);
            if px < 0 || py < 0 || px >= cw || py >= ch {
                continue;
            }
            let mut inside = true;
            if ri > 0 {
                let (dx, dy) = if xx < ri && yy < ri {
                    (ri - xx, ri - yy)
                } else if xx >= wi - ri && yy < ri {
                    (xx - (wi - ri - 1), ri - yy)
                } else if xx < ri && yy >= hi - ri {
                    (ri - xx, yy - (hi - ri - 1))
                } else if xx >= wi - ri && yy >= hi - ri {
                    (xx - (wi - ri - 1), yy - (hi - ri - 1))
                } else {
                    (0, 0)
                };
                if dx > 0 || dy > 0 {
                    inside = (dx * dx + dy * dy) as f32 <= (ri * ri) as f32;
                }
            }
            if inside {
                if alpha >= 1.0 {
                    canvas.put_pixel(px as u32, py as u32, Rgb(c));
                } else {
                    let d = canvas.get_pixel_mut(px as u32, py as u32);
                    for k in 0..3 {
                        d[k] = (c[k] as f32 * alpha + d[k] as f32 * (1.0 - alpha)).round() as u8;
                    }
                }
            }
        }
    }
}

/// 带描边的文字：四个方向先画深色底，再画亮色面（压在照片上时保证可读）
#[allow(clippy::too_many_arguments)]
fn draw_outlined(canvas: &mut RgbImage, font: &FontArc, size: f32, x: f32, y: f32,
                 text: &str, fill: [u8; 3], stroke: [u8; 3]) {
    if text.is_empty() {
        return;
    }
    let d = (size * 0.045).max(1.0);
    let dirs = [(-1.0f32, 0.0f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];
    for (ox, oy) in dirs {
        draw(canvas, font, size, x + ox * d, y + oy * d, text, stroke);
    }
    draw(canvas, font, size, x, y, text, fill);
}

/// 参数拆成胶囊项：(图标, 值)。图标沿用手机水印的 f / ISO / S
fn cap_items(m: &Meta) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    let focal = m.focal.trim().trim_end_matches("mm").trim().to_string();
    if !focal.is_empty() {
        v.push(("f".to_string(), focal));
    }
    let iso = m.iso.trim().trim_start_matches("ISO").trim().to_string();
    if !iso.is_empty() {
        v.push(("ISO".to_string(), iso));
    }
    let sh = m.shutter.trim().trim_end_matches('s').to_string();
    if !sh.is_empty() {
        v.push(("S".to_string(), sh));
    }
    v
}

fn lum_of(c: &[f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// 照片主色：降采样后跑 k-means（确定性初始化，结果可复现），按亮度从亮到暗返回 n 个颜色
pub fn palette_colors(im: &RgbImage, n: usize) -> Vec<[u8; 3]> {
    let n = n.clamp(1, 12);
    // 直接按步长采样（不做整图缩放）：约 64×64 个样本，拖动时每帧重算也够快
    let (w, h) = (im.width(), im.height());
    let step = (w.min(h) / 64).max(1);
    let mut px: Vec<[f32; 3]> = Vec::new();
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = im.get_pixel(x, y);
            px.push([p[0] as f32, p[1] as f32, p[2] as f32]);
            x += step;
        }
        y += step;
    }
    if px.is_empty() {
        return vec![[128, 128, 128]; n];
    }
    // 初始化：按亮度排序后等距取 n 个当质心
    let mut sorted = px.clone();
    sorted.sort_by(|a, b| lum_of(a).partial_cmp(&lum_of(b)).unwrap_or(std::cmp::Ordering::Equal));
    let mut cent: Vec<[f32; 3]> = (0..n).map(|i| sorted[i * sorted.len() / n]).collect();
    let mut assign = vec![0usize; px.len()];
    for _ in 0..10 {
        for (i, p) in px.iter().enumerate() {
            let mut best = 0usize;
            let mut bd = f32::MAX;
            for (k, c) in cent.iter().enumerate() {
                let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2);
                if d < bd {
                    bd = d;
                    best = k;
                }
            }
            assign[i] = best;
        }
        let mut sum = vec![[0f32; 3]; n];
        let mut cnt = vec![0f32; n];
        for (i, p) in px.iter().enumerate() {
            let k = assign[i];
            for c in 0..3 {
                sum[k][c] += p[c];
            }
            cnt[k] += 1.0;
        }
        for k in 0..n {
            if cnt[k] > 0.0 {
                for c in 0..3 {
                    cent[k][c] = sum[k][c] / cnt[k];
                }
            }
        }
    }
    let mut out: Vec<[u8; 3]> = cent
        .iter()
        .map(|c| {
            [
                c[0].clamp(0.0, 255.0) as u8,
                c[1].clamp(0.0, 255.0) as u8,
                c[2].clamp(0.0, 255.0) as u8,
            ]
        })
        .collect();
    out.sort_by(|a, b| {
        let la = lum_of(&[a[0] as f32, a[1] as f32, a[2] as f32]);
        let lb = lum_of(&[b[0] as f32, b[1] as f32, b[2] as f32]);
        lb.partial_cmp(&la).unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// 色卡行：band 顶部一行色块（圆点 / 方块）+ 可选 HEX 标注，返回占用的高度
#[allow(clippy::too_many_arguments)]
fn draw_palette_row(canvas: &mut RgbImage, im: &RgbImage, t: &Tpl, n: usize,
                    lx: f32, rx: f32, top: f32, band: f32, font: &FontArc) -> f32 {
    let cols = palette_colors(im, n);
    let square = t.palette_shape.as_deref() == Some("square");
    let label = t.palette_label.as_deref().unwrap_or("hex");
    let avail = (rx - lx).max(1.0);
    let gap = avail / (n as f32 * 1.6);
    let s = (band * 0.34).min(gap * 0.82).max(6.0);
    let total_w = s * n as f32 + gap * (n as f32 - 1.0);
    let x0 = lx + (avail - total_w) / 2.0;
    let y = top + band * 0.10;
    let fs = (s * 0.22).max(6.0);
    for (i, c) in cols.iter().enumerate() {
        let x = x0 + i as f32 * (s + gap);
        let r = if square { (s * 0.18) as u32 } else { (s / 2.0) as u32 };
        fill_round(canvas, x.round() as i32, y.round() as i32, s.round() as u32, s.round() as u32, r, *c);
        if label != "none" {
            let txt = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
            let tw = text_w(font, fs, &txt);
            draw(canvas, font, fs, x + (s - tw) / 2.0, y + s + fs * 0.35, &txt, [122, 122, 126]);
        }
    }
    s + if label != "none" { fs * 1.5 } else { 0.0 } + band * 0.06
}

/// 偏移：按画布百分比解析成像素（side / corner / inset 共用，与 mat / strip 同口径）
fn off_px(o: Option<[f32; 2]>, cw: u32, ch: u32) -> (f32, f32) {
    match o {
        Some(v) => (v[0] * cw as f32 / 100.0, v[1] * ch as f32 / 100.0),
        None => (0.0, 0.0),
    }
}

/// 字号 / 图标倍率（与其它版式的 sf 闭包同口径：clamp 0.3–3.0）
fn scale_of(v: Option<f32>) -> f32 {
    v.unwrap_or(1.0).clamp(0.3, 3.0)
}

/// 侧栏版式：一侧留白栏（图标 + 参数胶囊 + 副行 + 底部机型），另一侧是照片。
/// 栏内每个元素都吃 off_*（可拖动）与 scale_*（可调字号），与 mat / strip 口径一致。
fn render_side(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let pad = ((short * t.bar / 100.0).round() as u32).max(2);
    let col = ((w as f32 * t.ratio / 100.0).round() as u32).max(48);
    let left = t.layout != "right";
    let cw = w + pad * 2 + col;
    let ch = h + pad * 2;

    let dark = is_dark(&t.color);
    let mut canvas = RgbImage::from_pixel(cw, ch, Rgb(parse_rgb(&t.color)));
    let px = if left { pad + col } else { pad };
    imageops::replace(&mut canvas, im, px as i64, pad as i64);

    let bold = match &ctx.bold {
        Some(f) => f,
        None => return canvas,
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let fl = (short * 0.005).max(6.0);

    let (x0, x1) = if left {
        (pad, pad + col)
    } else {
        (cw - pad - col, cw - pad)
    };
    let cx = (x0 + x1) as f32 / 2.0;
    let col_w = (x1 - x0) as f32;

    let brand = brand_of(m, t);
    let logo_style = t.logo_style.clone().unwrap_or_else(|| "word".to_string());
    let white = dark;
    let (olx, oly) = off_px(t.off_logo, cw, ch);
    let (opx, opy) = off_px(t.off_param, cw, ch);
    let (osx, osy) = off_px(t.off_sub, cw, ch);
    let (omx, omy) = off_px(t.off_model, cw, ch);
    let s_logo = scale_of(t.scale_logo);
    let s_param = scale_of(t.scale_param);
    let s_sub = scale_of(t.scale_sub);
    let s_model = scale_of(t.scale_model);
    let mut ly = pad as f32 + h as f32 * 0.26;

    // 图标
    if ctx.show.logo && brand != "unknown" {
        let lh = (short * 0.050 * s_logo).round().max(fl);
        let lw0 = logo_width(ctx, &brand, lh, &logo_style, white);
        let scale = if lw0 > 1.0 { (col_w * 0.66 / lw0).clamp(0.5, 1.8) } else { 1.0 };
        let lh2 = lh * scale;
        let lw2 = lw0 * scale;
        draw_logo(&mut canvas, ctx, &brand, cx - lw2 / 2.0 + olx, ly + oly, lh2, "left", white, &logo_style);
        ly += lh2 + short * 0.085;
    }

    // 参数：手动覆写时用一行文字，否则走 f / ISO / S 胶囊
    if ctx.show.params {
        if let Some(txt) = m.ov_params.as_deref() {
            let fs2 = (short * 0.0180 * s_param).max(fl);
            let t2 = truncate_to(reg, fs2, txt, col_w);
            let tw2 = text_w(reg, fs2, &t2);
            draw(&mut canvas, reg, fs2, cx - tw2 / 2.0 + opx, ly + opy, &t2,
                 if dark { [206, 206, 210] } else { [106, 106, 110] });
            ly += fs2 * 1.6;
        } else {
            let items = cap_items(m);
            let cap_h = (short * 0.046 * s_param).round().max(12.0);
            let cap_w = (col_w * 0.70).round().max(40.0);
            let gap = cap_h * 0.62;
            let cap_bg = if dark { [62, 62, 66] } else { [243, 243, 245] };
            let cap_tx = if dark { [224, 224, 228] } else { [58, 58, 62] };
            let fs_cap = (cap_h * 0.52).max(fl);
            for (icon, val) in items.iter() {
                let bx = cx - cap_w / 2.0 + opx;
                let by = ly + opy;
                if by + cap_h > ch as f32 - pad as f32 {
                    break;
                }
                fill_round(&mut canvas, bx as i32, by as i32, cap_w as u32, cap_h as u32,
                           (cap_h * 0.30) as u32, cap_bg);
                let ty = by + (cap_h - fs_cap * 0.78) / 2.0;
                draw(&mut canvas, reg, fs_cap, bx + cap_h * 0.40, ty, icon, cap_tx);
                let vw = text_w(reg, fs_cap, val);
                draw(&mut canvas, reg, fs_cap, bx + cap_w - cap_h * 0.40 - vw, ty, val, cap_tx);
                ly += cap_h + gap;
            }
        }
    }

    // 副行：镜头 / 作者 / 日期 / 位置（含经纬度）
    let sub = sub_line(m, &ctx.show);
    if !sub.is_empty() {
        let fs2 = (short * 0.0155 * s_sub).max(fl);
        let t2 = truncate_to(reg, fs2, &sub, col_w);
        let tw2 = text_w(reg, fs2, &t2);
        draw(&mut canvas, reg, fs2, cx - tw2 / 2.0 + osx, ly + osy, &t2,
             if dark { [196, 196, 200] } else { [116, 116, 120] });
        ly += fs2 * 1.6;
    }

    // 机型：贴栏底。默认排版下不与上方元素重叠；用户手动拖过（off_model 非零）就尊重用户位置
    if ctx.show.model && !m.model_short().is_empty() {
        let fs = (short * 0.0180 * s_model).max(fl);
        let txt = truncate_to(reg, fs, &m.model_short(), col_w);
        let tw = text_w(reg, fs, &txt);
        let ty = (ch - pad) as f32 - fs * 2.0 + omy;
        let moved = t.off_model.map(|o| o != [0.0, 0.0]).unwrap_or(false);
        if ty > ly || moved {
            draw(&mut canvas, reg, fs, cx - tw / 2.0 + omx, ty, &txt,
                 if dark { [196, 196, 200] } else { [116, 116, 120] });
        }
    }
    canvas
}

/// 四角版式：机型 / 参数 / 副行（+ 可选图标）白字黑描边压在照片角落（tl / tr / bl / br）。
/// 每个元素都吃 off_*（可拖动）与 scale_*（可调字号）。
fn render_corner(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let mut canvas = im.clone();
    let bold = match &ctx.bold {
        Some(f) => f,
        None => return canvas,
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let fl = (short * 0.005).max(6.0);

    let (olx, oly) = off_px(t.off_logo, w, h);
    let (omx, omy) = off_px(t.off_model, w, h);
    let (opx, opy) = off_px(t.off_param, w, h);
    let (osx, osy) = off_px(t.off_sub, w, h);
    let s_logo = scale_of(t.scale_logo);
    let s_model = scale_of(t.scale_model);
    let s_param = scale_of(t.scale_param);
    let s_sub = scale_of(t.scale_sub);

    let fs_param = (short * 0.038 * t.brand_size.unwrap_or(1.0) * s_param).round().max(fl);
    let fs_model = (short * 0.030 * s_model).round().max(fl);
    let fs_sub = (short * 0.022 * s_sub).round().max(fl);
    let logo_h = (short * 0.040 * s_logo).round().max(fl);

    let brand = brand_of(m, t);
    let logo_style = t.logo_style.clone().unwrap_or_else(|| "word".to_string());
    let has_logo = ctx.show.logo && brand != "unknown";

    // (文本, 字号, 是否粗体, 归属：0=机型 1=参数 2=副行)
    let mut rows: Vec<(String, f32, bool, u8)> = Vec::new();
    if ctx.show.model && !m.model_short().is_empty() {
        rows.push((m.model_short(), fs_model, true, 0));
    }
    if ctx.show.params {
        if let Some(txt) = m.ov_params.as_deref() {
            if !txt.trim().is_empty() {
                rows.push((txt.to_string(), fs_param, false, 1));
            }
        } else {
            let iso_full = if m.iso.trim().is_empty() { String::new() } else { format!("ISO {}", m.iso.trim()) };
            for s in [m.focal.as_str(), m.aperture.as_str(), m.shutter.as_str(), iso_full.as_str()] {
                let s = s.trim();
                if !s.is_empty() {
                    rows.push((s.to_string(), fs_param, false, 1));
                }
            }
        }
    }
    let sub = sub_line(m, &ctx.show);
    if !sub.is_empty() {
        rows.push((sub, fs_sub, false, 2));
    }
    if rows.is_empty() && !has_logo {
        return canvas;
    }

    let lh_of = |fs: f32| fs * 1.44;
    let logo_block = if has_logo { logo_h * 1.35 } else { 0.0 };
    let total: f32 = logo_block + rows.iter().map(|r| lh_of(r.1)).sum::<f32>();
    let margin = short * 0.045;
    let (bx, by, right) = match t.layout.as_str() {
        "tl" => (margin, margin, false),
        "tr" => (w as f32 - margin, margin, true),
        "br" => (w as f32 - margin, h as f32 - margin - total, true),
        _ => (margin, h as f32 - margin - total, false),
    };

    let mut y = by;
    if has_logo {
        let align = if right { "right" } else { "left" };
        draw_logo(&mut canvas, ctx, &brand, bx + olx, y + oly, logo_h, align, true, &logo_style);
        y += logo_block;
    }
    for (txt, fs, is_bold, kind) in rows.iter() {
        let font = if *is_bold { bold } else { reg };
        let tw = text_w(font, *fs, txt);
        let x = if right { bx - tw } else { bx };
        let (dx, dy) = match *kind {
            0 => (omx, omy),
            2 => (osx, osy),
            _ => (opx, opy),
        };
        draw_outlined(&mut canvas, font, *fs, x + dx, y + dy, txt, [255, 255, 255], [0, 0, 0]);
        y += lh_of(*fs);
    }
    canvas
}

/// 内嵌版式：细白边 + 文字压照片底部居中。
/// 图标 / 机型 / 参数 / 副行按显示开关自上而下堆叠，每个元素都吃 off_*（可拖动）与 scale_*（可调字号）。
fn render_inset(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let pad = ((short * t.ratio / 100.0).round() as u32).max(1);
    let mut canvas = RgbImage::from_pixel(w + pad * 2, h + pad * 2, Rgb(parse_rgb(&t.color)));
    imageops::replace(&mut canvas, im, pad as i64, pad as i64);

    let bold = match &ctx.bold {
        Some(f) => f,
        None => return canvas,
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let fl = (short * 0.005).max(6.0);
    let base = (short * 0.0230).round().max(fl);

    let s_logo = scale_of(t.scale_logo);
    let s_model = scale_of(t.scale_model);
    let s_param = scale_of(t.scale_param);
    let s_sub = scale_of(t.scale_sub);
    let fs_model = (base * s_model).round().max(fl);
    let fs_param = (base * 0.90 * s_param).round().max(fl);
    let fs_sub = (base * 0.72 * s_sub).round().max(fl);
    let logo_h = (base * 1.30 * s_logo).round().max(fl);

    let brand = brand_of(m, t);
    let style = t.logo_style.clone().unwrap_or_else(|| "word".to_string());
    let has_logo = ctx.show.logo && brand != "unknown";
    let model_txt = if ctx.show.model { m.model_short() } else { String::new() };
    let param_txt = if ctx.show.params { m.params() } else { String::new() };
    let sub_txt = sub_line(m, &ctx.show);

    // (归属：0=图标 1=机型 2=参数 3=副行, 行高)
    let mut rows: Vec<(u8, f32)> = Vec::new();
    if has_logo {
        rows.push((0, logo_h * 1.25));
    }
    if !model_txt.is_empty() {
        rows.push((1, fs_model * 1.35));
    }
    if !param_txt.is_empty() {
        rows.push((2, fs_param * 1.35));
    }
    if !sub_txt.is_empty() {
        rows.push((3, fs_sub * 1.35));
    }
    if rows.is_empty() {
        return canvas;
    }

    let total: f32 = rows.iter().map(|r| r.1).sum();
    let bottom = pad as f32 + h as f32 - base * 0.9;
    let cx = pad as f32 + w as f32 / 2.0;
    let mut y = bottom - total;
    for (kind, hh) in rows {
        match kind {
            0 => {
                let (dx, dy) = off_px(t.off_logo, w, h);
                draw_logo(&mut canvas, ctx, &brand, cx + dx, y + dy, logo_h, "center", true, &style);
            }
            1 => {
                let (dx, dy) = off_px(t.off_model, w, h);
                let tw = text_w(bold, fs_model, &model_txt);
                draw_outlined(&mut canvas, bold, fs_model, cx - tw / 2.0 + dx, y + dy,
                              &model_txt, [255, 255, 255], [0, 0, 0]);
            }
            2 => {
                let (dx, dy) = off_px(t.off_param, w, h);
                let tw = text_w(reg, fs_param, &param_txt);
                draw_outlined(&mut canvas, reg, fs_param, cx - tw / 2.0 + dx, y + dy,
                              &param_txt, [255, 255, 255], [0, 0, 0]);
            }
            _ => {
                let (dx, dy) = off_px(t.off_sub, w, h);
                let tw = text_w(reg, fs_sub, &sub_txt);
                draw_outlined(&mut canvas, reg, fs_sub, cx - tw / 2.0 + dx, y + dy,
                              &sub_txt, [255, 255, 255], [0, 0, 0]);
            }
        }
        y += hh;
    }
    canvas
}

/// 文字块：图标 / 机型 / 参数 / 副行，自上而下居中堆叠；每个元素吃 off_*（拖动）与 scale_*（字号）。
/// dark=true 用于压暗背景（浅色字），false 用于浅色底（深色字）。返回结束时的 y。
#[allow(clippy::too_many_arguments)]
fn draw_text_block(canvas: &mut RgbImage, ctx: &Ctx, m: &Meta, t: &Tpl,
                   cx: f32, mut ty: f32, base: f32, dark: bool) -> f32 {
    let (cw, ch) = (canvas.width(), canvas.height());
    let bold = match &ctx.bold {
        Some(f) => f,
        None => return ty,
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let (olx, oly) = off_px(t.off_logo, cw, ch);
    let (omx, omy) = off_px(t.off_model, cw, ch);
    let (opx, opy) = off_px(t.off_param, cw, ch);
    let (osx, osy) = off_px(t.off_sub, cw, ch);
    let s_logo = scale_of(t.scale_logo);
    let s_model = scale_of(t.scale_model);
    let s_param = scale_of(t.scale_param);
    let s_sub = scale_of(t.scale_sub);
    let fl = (cw.min(ch) as f32 * 0.005).max(6.0);
    let brand = brand_of(m, t);
    let style = t.logo_style.clone().unwrap_or_else(|| "word".to_string());
    let (c_model, c_param, c_sub) = if dark {
        ([250u8, 250, 250], [222, 222, 222], [196, 196, 196])
    } else {
        ([26, 26, 28], [74, 74, 78], [112, 112, 116])
    };
    // 横向不超出画布、纵向不画到画布外（放不下就整行跳过，而不是被裁掉一半）
    let max_w = cw as f32 * 0.92;
    let bottom = ch as f32;

    if ctx.show.logo && brand != "unknown" {
        let lh = (base * 1.25 * s_logo).round().max(fl);
        if ty + lh <= bottom {
            draw_logo(canvas, ctx, &brand, cx + olx, ty + oly, lh, "center", dark, &style);
            ty += lh * 1.3;
        }
    }
    if ctx.show.model {
        let txt = m.model_short();
        if !txt.is_empty() {
            let f = fit_size(bold, (base * s_model).round().max(fl), &txt, max_w, 0.55);
            let txt = truncate_to(bold, f, &txt, max_w);
            if ty + f * 1.2 <= bottom {
                let tw = text_w(bold, f, &txt);
                draw(canvas, bold, f, cx - tw / 2.0 + omx, ty + omy, &txt, c_model);
                ty += f * 1.4;
            }
        }
    }
    if ctx.show.params {
        let txt = m.params();
        if !txt.is_empty() {
            let f = fit_size(reg, (base * 0.86 * s_param).round().max(fl), &txt, max_w, 0.55);
            let txt = truncate_to(reg, f, &txt, max_w);
            if ty + f * 1.2 <= bottom {
                let tw = text_w(reg, f, &txt);
                draw(canvas, reg, f, cx - tw / 2.0 + opx, ty + opy, &txt, c_param);
                ty += f * 1.4;
            }
        }
    }
    let sub = sub_line(m, &ctx.show);
    if !sub.is_empty() {
        let f = fit_size(reg, (base * 0.70 * s_sub).round().max(fl), &sub, max_w, 0.55);
        let sub = truncate_to(reg, f, &sub, max_w);
        if ty + f * 1.2 <= bottom {
            let tw = text_w(reg, f, &sub);
            draw(canvas, reg, f, cx - tw / 2.0 + osx, ty + osy, &sub, c_sub);
            ty += f * 1.4;
        }
    }
    ty
}

/// 色卡面板版式：模糊压暗的照片当背景，居中一块半透明圆角面板，
/// 面板里是色块 + HEX 标注；图标 / 机型 / 参数 / 副行排在面板下方，都可拖动（off_*）与调字号（scale_*）。
fn render_panel(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let fl = (short * 0.005).max(6.0);

    // 背景：模糊 + 压暗（与 float 的模糊背景同一套做法）
    let mut canvas = {
        let r = (short * 0.105 / 2.0).max(8.0);
        let mut bg = if r > 16.0 {
            let k = 4u32;
            let small = resize_fast(im, (w / k).max(1), (h / k).max(1));
            let b = imageops::blur(&small, (r / k as f32).max(2.0));
            resize_fast(&b, w, h)
        } else {
            imageops::blur(im, r)
        };
        for p in bg.pixels_mut() {
            for c in 0..3 {
                p[c] = (p[c] as f32 * 0.58) as u8;
            }
        }
        bg
    };

    let Some(reg) = ctx.reg.as_ref().or(ctx.bold.as_ref()) else {
        return canvas;
    };
    let n = t.palette_n.unwrap_or(6).clamp(1, 12);
    let cols = palette_colors(im, n);
    let rows = if n <= 3 { 1 } else { 2 };
    let per = n.div_ceil(rows);
    let square = t.palette_shape.as_deref() == Some("square");
    let label = t.palette_label.as_deref().unwrap_or("hex");

    let cell = (short * 0.11).max(24.0);
    let gap = cell * 0.55;
    let fs = (cell * 0.20).max(fl);
    let row_h = cell + fs * 1.9;
    let panel_w = per as f32 * cell + (per as f32 - 1.0) * gap + cell * 0.9;
    let panel_h = rows as f32 * row_h + (rows as f32 - 1.0) * gap + cell * 0.9;
    let px0 = (w as f32 - panel_w) / 2.0;
    let py0 = (h as f32 - panel_h) / 2.0;

    fill_round_alpha(&mut canvas, px0 as i32, py0 as i32, panel_w as u32, panel_h as u32,
                     (cell * 0.28) as u32, [255, 255, 255], 0.34);

    for (i, col) in cols.iter().enumerate() {
        let r = i / per;
        let c = i % per;
        let x = px0 + cell * 0.45 + c as f32 * (cell + gap);
        let y = py0 + cell * 0.45 + r as f32 * (row_h + gap);
        let rad = if square { (cell * 0.16) as u32 } else { (cell / 2.0) as u32 };
        fill_round(&mut canvas, x.round() as i32, y.round() as i32, cell.round() as u32,
                   cell.round() as u32, rad, *col);
        if label != "none" {
            let txt = format!("#{:02X}{:02X}{:02X}", col[0], col[1], col[2]);
            let tw = text_w(reg, fs, &txt);
            draw(&mut canvas, reg, fs, x + (cell - tw) / 2.0, y + cell + fs * 0.35, &txt, [235, 235, 238]);
        }
    }

    // 文字：面板下方居中（与海报共用同一个文字块）
    let base = (short * 0.0230).round().max(fl);
    let ty = py0 + panel_h + short * 0.035;
    draw_text_block(&mut canvas, ctx, m, t, w as f32 / 2.0, ty, base, true);
    canvas
}

/// 海报装饰：barcode（条码）/ lines（细线）/ dots（圆点）。同一位置永远同一组宽度，结果可复现。
fn draw_deco(canvas: &mut RgbImage, kind: &str, x: f32, y: f32, w: f32, h: f32, c: [u8; 3]) {
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    let (wi, hi) = (w.round().max(1.0) as i32, h.round().max(1.0) as i32);
    let put = |canvas: &mut RgbImage, px: i32, py: i32| {
        if px >= 0 && py >= 0 && (px as u32) < canvas.width() && (py as u32) < canvas.height() {
            canvas.put_pixel(px as u32, py as u32, Rgb(c));
        }
    };
    match kind {
        "barcode" => {
            let mut seed: u32 = 0x9E37_79B9;
            let mut cx = 0i32;
            while cx < wi {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let bw = 1 + ((seed >> 27) as i32 % 3);
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let gap = 1 + ((seed >> 28) as i32 % 3);
                let wbar = bw.min(wi - cx).max(1);
                for yy in 0..hi {
                    for xx in 0..wbar {
                        put(canvas, x0 + cx + xx, y0 + yy);
                    }
                }
                cx += wbar + gap;
            }
        }
        "lines" => {
            let th = ((hi as f32) * 0.08).round().max(1.0) as i32;
            for k in [0i32, hi / 2] {
                for yy in 0..th {
                    for xx in 0..wi {
                        put(canvas, x0 + xx, y0 + k + yy);
                    }
                }
            }
        }
        "dots" => {
            let d = ((hi as f32) * 0.5).round().max(2.0);
            let n = ((wi as f32) / (d * 2.2)).floor().max(1.0) as i32;
            let step = wi as f32 / n as f32;
            for i in 0..n {
                let cx = x0 as f32 + step * (i as f32 + 0.5);
                let cy = y0 as f32 + hi as f32 / 2.0;
                fill_round(canvas, (cx - d / 2.0).round() as i32, (cy - d / 2.0).round() as i32,
                           d.round() as u32, d.round() as u32, (d / 2.0) as u32, c);
            }
        }
        _ => {}
    }
}

/// 海报几何：(画布宽, 画布高, 照片 x, 照片 y, 底部带顶 y, 底部带高)
/// band_content / lb_content 是「装饰 + 文字块」的实测高度估计，用来兜住底部带与黑边，
/// 避免 EXIF 行被画到画布外。
fn poster_geom(im: &RgbImage, t: &Tpl, has_title: bool,
               band_content: u32, lb_content: u32) -> (u32, u32, u32, u32, f32, f32) {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let gap = (short * 0.02).round() as u32;
    match t.poster_layout.as_deref().unwrap_or("stack") {
        "letterbox" => {
            let bh = ((h as f32 * t.bar / 100.0).round() as u32).max(lb_content).max(8);
            (w, h + bh * 2, 0, bh, (h + bh) as f32, bh as f32)
        }
        "split" => {
            let stub = ((w as f32 * t.ratio / 100.0).round() as u32).max(48);
            (w + stub, h, 0, 0, 0.0, h as f32)
        }
        _ => {
            let mx = (short * t.ratio / 100.0).round() as u32;
            let title_h = if has_title { (short * 0.11).round() as u32 } else { 0 };
            let band = ((short * t.bar / 100.0).round() as u32).max(band_content);
            let py = mx + title_h + gap;
            (w + mx * 2, py + h + gap + band + mx, mx, py, (py + h + gap) as f32, band as f32)
        }
    }
}

/// 海报版式：背景（纯色 / 渐变 / 模糊）+ 圆角照片框 + 固定文案（标题 / 副标题 / 落款）+ 简单装饰；
/// EXIF 文字块排在底部带或票根里，都可拖动（off_*）与调字号（scale_*）。
fn render_poster(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let short = w.min(h) as f32;
    let fl = (short * 0.005).max(6.0);
    let layout = t.poster_layout.as_deref().unwrap_or("stack");
    let bg1 = parse_rgb(&t.color);
    let bg2 = t.poster_color2.as_deref().map(parse_rgb).unwrap_or(bg1);
    let dark = t.poster_bg.as_deref() == Some("blur") || is_dark(&t.color);
    let title = t.poster_title.as_deref().unwrap_or("");
    let subtitle = t.poster_subtitle.as_deref().unwrap_or("");
    let footer = t.poster_footer.as_deref().unwrap_or("");
    let deco = t.poster_deco.as_deref().unwrap_or("none");
    let rad = (short * t.radius.unwrap_or(0.0) / 100.0).round() as u32;
    let gap = (short * 0.02).round() as u32;

    let (cw, ch, px, py, band_top, band_h) = {
        let mut band_c = short * 0.02;
        if deco != "none" { band_c += short * 0.055; }
        if ctx.show.logo { band_c += short * 0.032; }
        if ctx.show.model { band_c += short * 0.032; }
        if ctx.show.params { band_c += short * 0.028; }
        if !sub_line(m, &ctx.show).is_empty() { band_c += short * 0.022; }
        if !footer.is_empty() { band_c += short * 0.026; }
        let mut lb_c = band_c;
        if !title.is_empty() { lb_c += short * 0.065; }
        if !subtitle.is_empty() { lb_c += short * 0.036; }
        poster_geom(im, t, !title.is_empty() || !subtitle.is_empty(),
                    band_c.round() as u32, lb_c.round() as u32)
    };

    // 背景
    let mut canvas = match t.poster_bg.as_deref() {
        Some("blur") => {
            let r = (short * 0.105 / 2.0).max(8.0);
            let mut bg = if r > 16.0 {
                let k = 4u32;
                let small = resize_fast(im, (cw / k).max(1), (ch / k).max(1));
                let b = imageops::blur(&small, (r / k as f32).max(2.0));
                resize_fast(&b, cw, ch)
            } else {
                let full = resize_fast(im, cw, ch);
                imageops::blur(&full, r)
            };
            for p in bg.pixels_mut() {
                for c in 0..3 {
                    p[c] = (p[c] as f32 * 0.58) as u8;
                }
            }
            bg
        }
        Some("gradient") => {
            let mut bg = RgbImage::new(cw, ch);
            for y in 0..ch {
                let k = if ch > 1 { y as f32 / (ch - 1) as f32 } else { 0.0 };
                let c = [
                    (bg1[0] as f32 * (1.0 - k) + bg2[0] as f32 * k).round() as u8,
                    (bg1[1] as f32 * (1.0 - k) + bg2[1] as f32 * k).round() as u8,
                    (bg1[2] as f32 * (1.0 - k) + bg2[2] as f32 * k).round() as u8,
                ];
                for x in 0..cw {
                    bg.put_pixel(x, y, Rgb(c));
                }
            }
            bg
        }
        _ => RgbImage::from_pixel(cw, ch, Rgb(bg1)),
    };

    // 照片（圆角按画布实际底色混合，避免四角泛白）
    if rad > 0 {
        let mask = round_mask(w, h, rad);
        let mut photo = im.clone();
        for (x, y, p) in photo.enumerate_pixels_mut() {
            let a = mask.get_pixel(x, y)[0] as f32 / 255.0;
            if a >= 1.0 {
                continue;
            }
            let bgp = *canvas.get_pixel((px + x).min(cw - 1), (py + y).min(ch - 1));
            for c in 0..3 {
                p[c] = (p[c] as f32 * a + bgp[c] as f32 * (1.0 - a)).round() as u8;
            }
        }
        imageops::replace(&mut canvas, &photo, px as i64, py as i64);
    } else {
        imageops::replace(&mut canvas, im, px as i64, py as i64);
    }

    let Some(bold) = ctx.bold.as_ref() else {
        return canvas;
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let (c_title, c_sub, c_foot) = if dark {
        ([250u8, 250, 250], [206, 206, 210], [160, 160, 166])
    } else {
        ([26, 26, 28], [90, 90, 94], [128, 128, 134])
    };
    let fs_title = (short * 0.045).round().max(fl);
    let fs_sub = (short * 0.024).round().max(fl);
    let fs_foot = (short * 0.018).round().max(fl);
    let base = (short * 0.0230).round().max(fl);
    let cx = cw as f32 / 2.0;

    match layout {
        "letterbox" => {
            let mut ty = band_top + band_h * 0.20;
            if !title.is_empty() {
                let tw = text_w(bold, fs_title, title);
                draw(&mut canvas, bold, fs_title, cx - tw / 2.0, ty, title, c_title);
                ty += fs_title * 1.45;
            }
            if !subtitle.is_empty() {
                let tw = text_w(reg, fs_sub, subtitle);
                draw(&mut canvas, reg, fs_sub, cx - tw / 2.0, ty, subtitle, c_sub);
                ty += fs_sub * 1.5;
            }
            draw_text_block(&mut canvas, ctx, m, t, cx, ty + band_h * 0.05, base * 0.8, dark);
        }
        "split" => {
            let sw = (cw - w) as f32;
            let scx = w as f32 + sw / 2.0;
            let mut ty = short * 0.10;
            if !title.is_empty() {
                let tw = text_w(bold, fs_title, title);
                draw(&mut canvas, bold, fs_title, scx - tw / 2.0, ty, title, c_title);
                ty += fs_title * 1.45;
            }
            if !subtitle.is_empty() {
                let tw = text_w(reg, fs_sub, subtitle);
                draw(&mut canvas, reg, fs_sub, scx - tw / 2.0, ty, subtitle, c_sub);
            }
            // 票根虚线
            for yy in 0..ch {
                if (yy / 6) % 2 == 0 && w.saturating_sub(1) < cw {
                    canvas.put_pixel(w - 1, yy, Rgb(c_foot));
                }
            }
            if deco != "none" {
                let dw = sw * 0.72;
                draw_deco(&mut canvas, deco, scx - dw / 2.0, h as f32 * 0.62, dw, short * 0.08, c_title);
            }
            draw_text_block(&mut canvas, ctx, m, t, scx, h as f32 * 0.80, base * 0.8, dark);
        }
        _ => {
            // 标题区（照片上方）
            let mx = short * t.ratio / 100.0;
            let title_h = py as f32 - mx - gap as f32;
            let mut ty = mx + title_h * 0.08;
            if !title.is_empty() {
                let tw = text_w(bold, fs_title, title);
                draw(&mut canvas, bold, fs_title, cx - tw / 2.0, ty, title, c_title);
                ty += fs_title * 1.35;
            }
            if !subtitle.is_empty() {
                let tw = text_w(reg, fs_sub, subtitle);
                draw(&mut canvas, reg, fs_sub, cx - tw / 2.0, ty, subtitle, c_sub);
            }
            // 底部带：装饰 + EXIF 文字块 + 落款
            let mut by = band_top + band_h * 0.10;
            if deco != "none" {
                let dw = cw as f32 * 0.5;
                draw_deco(&mut canvas, deco, cx - dw / 2.0, by, dw, short * 0.035, c_foot);
                by += short * 0.055;
            }
            by = draw_text_block(&mut canvas, ctx, m, t, cx, by, base, dark);
            if !footer.is_empty() {
                let tw = text_w(reg, fs_foot, footer);
                draw(&mut canvas, reg, fs_foot, cx - tw / 2.0, by + fs_foot * 0.3, footer, c_foot);
            }
        }
    }
    canvas
}

fn render_overlay(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let mut canvas = im.clone();
    let short = w.min(h) as f32;
    let bar = ((h as f32 * t.bar.max(8.0) / 100.0).round() as u32).max(24);

    // 底部渐变
    for i in 0..bar {
        let a = (200.0 * (i as f32 / (bar.max(2) - 1) as f32).powf(1.7)) / 255.0;
        let y = h - bar + i;
        for x in 0..w {
            let p = canvas.get_pixel_mut(x, y);
            for c in 0..3 {
                p[c] = ((p[c] as f32) * (1.0 - a)).round() as u8;
            }
        }
    }

    let bold = match &ctx.bold {
        Some(f) => f,
        None => return canvas,
    };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let fl = (short * 0.005).max(6.0);
    let sf = |v: Option<f32>| v.unwrap_or(1.0).clamp(0.3, 3.0);
    let fs_model = (short * 0.0235 * sf(t.scale_model)).round().max(fl);
    let fs_param = (short * 0.0178 * sf(t.scale_param)).round().max(fl);
    let fs_sub = (short * 0.0150 * sf(t.scale_sub)).round().max(fl);
    let logo_h = (short * 0.0225 * t.brand_size.unwrap_or(1.0) * sf(t.scale_logo)).round().max(fl);
    let dxy = |o: Option<[f32; 2]>| match o {
        Some(v) => (v[0] * w as f32 / 100.0, v[1] * h as f32 / 100.0),
        None => (0.0, 0.0),
    };
    let (omx, omy) = dxy(t.off_model);
    let (opx, opy) = dxy(t.off_param);
    let (osx, osy) = dxy(t.off_sub);
    let (olx, oly) = dxy(t.off_logo);
    let brand = brand_of(m, t);
    let logo_style = t.logo_style.clone().unwrap_or_else(|| "auto".to_string());

    let lx = (w as f32 * 0.045).round();
    let rx = (w as f32 * 0.955).round();
    let model_txt = if ctx.show.model { m.model_short() } else { String::new() };
    let param_txt = if ctx.show.params { m.params() } else { String::new() };
    let sub_txt = sub_line(m, &ctx.show);

    let rows = 1 + if param_txt.is_empty() { 0 } else { 1 }
        + if sub_txt.is_empty() { 0 } else { 1 };
    let line_h = [fs_model * 1.52, fs_param * 1.46, fs_sub * 1.42];
    let total: f32 = line_h[..rows].iter().sum();
    let mut y = h as f32 - bar as f32 * 0.20 - total;

    draw(&mut canvas, bold, fs_model, lx + omx, y + omy, &model_txt, [255, 255, 255]);
    if ctx.show.logo && brand != "unknown" {
        draw_logo(&mut canvas, ctx, &brand, rx + olx, y + oly, logo_h, "right", true, &logo_style);
    }
    y += line_h[0];
    if !param_txt.is_empty() {
        draw(&mut canvas, reg, fs_param, lx + opx, y + opy, &param_txt, [233, 233, 233]);
        y += line_h[1];
    }
    if !sub_txt.is_empty() {
        draw(&mut canvas, reg, fs_sub, lx + osx, y + osy, &sub_txt, [203, 203, 203]);
    }
    canvas
}

// ---------------------------------------------------------------- float
/// float 版式的几何与字号：底图（背景/投影/照片）只依赖这些量，
/// 拖文字只改 off_*，所以可以按 key 缓存底图、每帧只重绘文字层。
#[derive(Clone)]
pub struct FloatGeom {
    pub pad: u32,
    pub cw: u32,
    pub ch: u32,
    pub h: u32,
    pub gap: u32,
    pub fs_model: f32,
    pub fs_param: f32,
    pub fs_sub: f32,
    pub logo_h: f32,
}

pub fn float_geom(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> FloatGeom {
    let (w, h) = (im.width(), im.height());
    let pad = ((w as f32 * t.ratio / 100.0).round() as u32).max(((w.min(h) as f32) * 0.004) as u32);
    let cw = w + pad * 2;

    // float 的字号按画布宽度算（不是短边），竖图才不会把卡片撑高
    let fl = ((cw as f32) * 0.005).max(6.0);
    let sf = |v: Option<f32>| v.unwrap_or(1.0).clamp(0.3, 3.0);
    let fs_model = ((cw as f32) * 0.0232 * t.brand_size.unwrap_or(1.0) * sf(t.scale_model)).round().max(fl);
    let fs_param = ((cw as f32) * 0.0176 * t.brand_size.unwrap_or(1.0) * sf(t.scale_param)).round().max(fl);
    let fs_sub = ((cw as f32) * 0.0142 * t.brand_size.unwrap_or(1.0) * sf(t.scale_sub)).round().max(fl);
    let logo_h = ((cw as f32) * 0.0215 * t.brand_size.unwrap_or(1.0) * sf(t.scale_logo)).round().max(fl);

    let param_txt = if ctx.show.params { m.params() } else { String::new() };
    let sub_txt = sub_line(m, &ctx.show);
    let gap = (cw as f32 * 0.028).round() as u32;
    let bot = (cw as f32 * 0.032).round() as u32;
    let mut text_h = fs_model * 1.55;
    if !param_txt.is_empty() { text_h += fs_param * 1.54; }
    if !sub_txt.is_empty() { text_h += fs_sub * 1.46; }
    let ch = pad + h + gap + text_h as u32 + bot;
    FloatGeom { pad, cw, ch, h, gap, fs_model, fs_param, fs_sub, logo_h }
}

/// 底图缓存 key：画布尺寸、字号、底色、圆角——不含图像内容（调用方自行拼 file_idx）
pub fn float_key(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> String {
    let g = float_geom(im, m, t, ctx);
    format!(
        "{}x{}|{:.2}|{:.2}|{:.2}|{:.2}|{}|{}|{}",
        g.cw, g.ch, g.fs_model, g.fs_param, g.fs_sub, g.logo_h,
        t.color, t.bg.clone().unwrap_or_default(), t.radius.unwrap_or(2.1)
    )
}

/// 只画底图：背景（模糊/纯色）+ 投影 + 圆角照片。拖文字期间可以整帧复用。
pub fn float_base(im: &RgbImage, t: &Tpl, g: &FloatGeom) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let (pad, cw, ch) = (g.pad, g.cw, g.ch);

    // 背景
    let mut canvas = if t.bg.as_deref() == Some("blur") {
        let bg_full = resize_fast(im, cw, ch);
        let r = ((w.min(h) as f32) * 0.105 / 2.0).max(8.0);
        // 大半径时先降采样再模糊（视觉等价，快一个数量级）
        let mut bg = if r > 16.0 {
            let k = 4u32;
            let sw = (cw / k).max(1);
            let sh2 = (ch / k).max(1);
            let small = resize_fast(&bg_full, sw, sh2);
            let b = imageops::blur(&small, (r / k as f32).max(2.0));
            resize_fast(&b, cw, ch)
        } else {
            imageops::blur(&bg_full, r)
        };
        for p in bg.pixels_mut() {
            for c in 0..3 { p[c] = (p[c] as f32 * 0.58) as u8; }
        }
        bg
    } else {
        RgbImage::from_pixel(cw, ch, Rgb(parse_rgb(&t.color)))
    };

    // 投影
    let rad = (cw as f32 * t.radius.unwrap_or(2.1) / 100.0).round() as u32;
    if let Some(sh) = t.shadow {
        if sh > 0.0 {
            let off = (h as f32 * sh / 260.0).round() as i64;
            let blur = (h as f32 * sh / 130.0).max(2.0);
            // 半径大时降采样做阴影（全画布模糊会拖到几百毫秒）
            let k: u32 = if blur > 12.0 { 4 } else { 1 };
            let (sw, shh) = ((cw / k).max(1), (ch / k).max(1));
            let mut small: RgbaImage = RgbaImage::new(sw, shh);
            draw_round_rect(&mut small,
                            (pad / k) as i32,
                            ((pad as i64 + off) / k as i64) as i32,
                            (w / k).max(1), (h / k).max(1), (rad / k).max(1),
                            [0, 0, 0, 105]);
            let small = imageops::blur(&small, (blur / k as f32).max(1.0));
            let sh_img = if k == 1 {
                small
            } else {
                imageops::resize(&small, cw, ch, FilterType::Triangle)
            };
            for (x, y, px) in sh_img.enumerate_pixels() {
                if px[3] == 0 { continue; }
                let a = px[3] as f32 / 255.0;
                let d = canvas.get_pixel_mut(x, y);
                for c in 0..3 { d[c] = (d[c] as f32 * (1.0 - a)).round() as u8; }
            }
        }
    }

    // 主图（圆角）：按 mask alpha 与画布同位置背景混合，避免四角泛白
    let mut photo = im.clone();
    if rad > 0 {
        let mask = round_mask(w, h, rad);
        for (x, y, px) in photo.enumerate_pixels_mut() {
            let a = mask.get_pixel(x, y)[0] as f32 / 255.0;
            if a >= 1.0 { continue; }
            let bg = *canvas.get_pixel((pad + x).min(cw - 1), (pad + y).min(ch - 1));
            for c in 0..3 {
                px[c] = (px[c] as f32 * a + bg[c] as f32 * (1.0 - a)).round() as u8;
            }
        }
    }
    imageops::replace(&mut canvas, &photo, pad as i64, pad as i64);
    canvas
}

/// 只画文字层与 logo：底图已就绪时单帧 5–15 ms
pub fn float_text(canvas: &mut RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx, g: &FloatGeom) {
    let (cw, ch, pad, h, gap) = (g.cw, g.ch, g.pad, g.h, g.gap);
    let (fs_model, fs_param, fs_sub, logo_h) = (g.fs_model, g.fs_param, g.fs_sub, g.logo_h);
    let model_txt = if ctx.show.model { m.model_short() } else { String::new() };
    let param_txt = if ctx.show.params { m.params() } else { String::new() };
    let sub_txt = sub_line(m, &ctx.show);

    let bold = match &ctx.bold { Some(f) => f, None => return };
    let reg = ctx.reg.as_ref().unwrap_or(bold);
    let brand = brand_of(m, t);

    // 底色明暗决定文字与 logo 配色（浅色底必须用深色字）
    let on_dark = t.bg.as_deref() == Some("blur") || is_dark(&t.color);
    let c_model = if on_dark { [252u8, 252, 252] } else { [26, 26, 28] };
    let c_param = if on_dark { [222u8, 222, 222] } else { [74, 74, 78] };
    let c_sub = if on_dark { [196u8, 196, 196] } else { [112, 112, 116] };

    let dxy = |o: Option<[f32; 2]>| match o {
        Some(v) => (v[0] * cw as f32 / 100.0, v[1] * ch as f32 / 100.0),
        None => (0.0, 0.0),
    };
    let (omx, omy) = dxy(t.off_model);
    let (opx, opy) = dxy(t.off_param);
    let (osx, osy) = dxy(t.off_sub);
    let (olx, oly) = dxy(t.off_logo);

    let cx = cw as f32 / 2.0;
    let mut y = (pad + h) as f32 + gap as f32;
    let max_w = (cw - pad * 2) as f32;

    let logo_style = t.logo_style.clone().unwrap_or_else(|| "auto".to_string());
    let lm = if ctx.show.logo && brand != "unknown" {
        word_file(&ctx.logo_dir, &brand, on_dark).and_then(|p| load_trim(&p))
    } else {
        None
    };
    let lw = lm.as_ref().map(|l| logo_h * l.width() as f32 / l.height() as f32).unwrap_or(0.0);

    let fs_m = fit_size(bold, fs_model, &model_txt, max_w - lw - logo_h * 0.42, 0.55);
    let tw = text_w(bold, fs_m, &model_txt);
    let total_w = lw + if lw > 0.0 { logo_h * 0.42 } else { 0.0 } + tw;
    let x0 = cx - total_w / 2.0;
    if lm.is_some() {
        draw_logo(canvas, ctx, &brand, x0 + olx,
                  y + (fs_m - logo_h) * 0.52 + oly, logo_h, "left", on_dark, &logo_style);
        draw(canvas, bold, fs_m, x0 + lw + logo_h * 0.42 + omx, y + omy, &model_txt, c_model);
    } else {
        draw(canvas, bold, fs_m, cx - tw / 2.0 + omx, y + omy, &model_txt, c_model);
    }
    y += fs_model * 1.55;

    if !param_txt.is_empty() {
        let fs_p = fit_size(reg, fs_param, &param_txt, max_w, 0.55);
        let param_txt = truncate_to(reg, fs_p, &param_txt, max_w);
        let tw = text_w(reg, fs_p, &param_txt);
        draw(canvas, reg, fs_p, cx - tw / 2.0 + opx, y + opy, &param_txt, c_param);
        y += fs_param * 1.54;
    }
    if !sub_txt.is_empty() {
        let fs_s = fit_size(reg, fs_sub, &sub_txt, max_w, 0.55);
        let sub_txt = truncate_to(reg, fs_s, &sub_txt, max_w);
        let tw = text_w(reg, fs_s, &sub_txt);
        draw(canvas, reg, fs_s, cx - tw / 2.0 + osx, y + osy, &sub_txt, c_sub);
    }
}

fn render_float(im: &RgbImage, m: &Meta, t: &Tpl, ctx: &Ctx) -> RgbImage {
    let g = float_geom(im, m, t, ctx);
    let mut canvas = float_base(im, t, &g);
    float_text(&mut canvas, m, t, ctx, &g);
    canvas
}

fn round_mask(w: u32, h: u32, r: u32) -> RgbImage {
    let mut m = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
    if r == 0 { return m; }
    let rf = r as f32;
    for y in 0..h {
        // 只有四个角的 r×r 区域需要判断，其余全是白色
        let top = y < r;
        let bottom = y + r > h;
        if !top && !bottom {
            continue;
        }
        for x in 0..w {
            let left = x < r;
            let right = x + r > w;
            if !left && !right {
                continue;
            }
            let (xf, yf) = (x as f32, y as f32);
            let cx = if left { rf } else { w as f32 - rf };
            let cy = if top { rf } else { h as f32 - rf };
            let d = ((xf - cx).powi(2) + (yf - cy).powi(2)).sqrt();
            if d > rf {
                m.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
    }
    m
}

fn draw_round_rect(img: &mut RgbaImage, x: i32, y: i32, w: u32, h: u32, r: u32, c: [u8; 4]) {
    let rf = r as f32;
    for yy in 0..h {
        for xx in 0..w {
            let (px, py) = (x + xx as i32, y + yy as i32);
            if px < 0 || py < 0 || px >= img.width() as i32 || py >= img.height() as i32 {
                continue;
            }
            let (xf, yf) = (xx as f32, yy as f32);
            let cx = if xf < rf { rf } else if xf > w as f32 - rf { w as f32 - rf } else { xf };
            let cy = if yf < rf { rf } else if yf > h as f32 - rf { h as f32 - rf } else { yf };
            let d = ((xf - cx).powi(2) + (yf - cy).powi(2)).sqrt();
            if r > 0 && d > rf {
                continue;
            }
            img.put_pixel(px as u32, py as u32, image::Rgba(c));
        }
    }
}
