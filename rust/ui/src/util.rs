//! 无状态的工具与常量：字体扫描、模板排序、图像小工具。
#![allow(dead_code)]

use std::path::PathBuf;

use eframe::egui;

use image::{ImageReader, RgbImage};
use gleam_core::{exif_orientation, render};

use crate::theme::{THUMB_H, THUMB_W};

/// 可选字体：(显示名, 常规文件, 粗体文件)
pub const FONTS: &[(&str, &str, &str)] = &[
    ("微软雅黑", "msyh.ttc", "msyhbd.ttc"),
    ("宋体", "simsun.ttc", "simsun.ttc"),
    ("黑体", "simhei.ttf", "simhei.ttf"),
    ("等线", "Deng.ttf", "Dengb.ttf"),
    ("Arial", "arial.ttf", "arialbd.ttf"),
];

/// 一个可选字体：显示名 + 常规文件 + 粗体文件（完整路径）
pub struct FontOpt {
    pub name: String,
    pub reg: String,
    pub bold: String,
}

/// exe 同级 fonts/ 目录（不存在则创建）
pub fn fonts_dir() -> PathBuf {
    let d = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("fonts")))
        .unwrap_or_else(|| PathBuf::from("fonts"));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// 探测 stickers/ 目录：优先已有贴纸的 exe 同级或项目根目录，找不到则在 exe 同级创建
pub fn stickers_dir() -> PathBuf {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("stickers"));
            cands.push(d.join("../stickers"));
            cands.push(d.join("../../stickers"));
            cands.push(d.join("../../../stickers"));
        }
    }
    cands.push(PathBuf::from("stickers"));
    cands.push(PathBuf::from("../stickers"));
    cands.push(PathBuf::from("../../stickers"));
    for c in &cands {
        if c.is_dir() {
            return c.clone();
        }
    }
    let d = cands.into_iter().next().unwrap_or_else(|| PathBuf::from("stickers"));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// 扫描 stickers/ 目录下的自定义 PNG / WebP 贴纸
pub fn scan_stickers() -> Vec<PathBuf> {
    let dir = stickers_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new(); };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .map(|s| matches!(s.to_ascii_lowercase().as_str(), "png" | "webp"))
                    .unwrap_or(false)
        })
        .collect();
    out.sort();
    out
}

/// 解析上次目录：绝对路径直接用；相对路径按 exe 目录解析（兼容旧设置）
pub fn resolve_dir(s: &str) -> Option<PathBuf> {
    if s.trim().is_empty() {
        return None;
    }
    let p = PathBuf::from(s);
    let p = if p.is_absolute() {
        p
    } else {
        std::env::current_exe().ok()?.parent()?.join(p)
    };
    if p.is_dir() { Some(p) } else { None }
}

/// 内置 5 个系统字体 + exe 同级 fonts/ 目录下的 .ttf / .otf（零配置扩展）
pub fn build_font_list() -> Vec<FontOpt> {
    let mut out: Vec<FontOpt> = Vec::new();
    for (n, r, b) in FONTS {
        let rp = format!(r"C:\Windows\Fonts\{}", r);
        if std::path::Path::new(&rp).exists() {
            out.push(FontOpt {
                name: (*n).to_string(),
                reg: rp,
                bold: format!(r"C:\Windows\Fonts\{}", b),
            });
        }
    }
    // 用户字体目录：exe 同级 fonts/
    let dir = fonts_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return out;
    };
    // 按去掉 Bold/Heavy 之类的基名分组，同组选一个常规 + 一个粗体
    let mut groups: std::collections::BTreeMap<String, (Option<String>, Option<String>)> =
        std::collections::BTreeMap::new();
    for e in rd.flatten() {
        let p = e.path();
        let is_font = p
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| matches!(s.to_ascii_lowercase().as_str(), "ttf" | "otf"))
            .unwrap_or(false);
        if !is_font {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if stem.is_empty() {
            continue;
        }
        let low = stem.to_ascii_lowercase();
        let is_bold = low.contains("bold") || low.contains("heavy") || low.contains("black");
        let base = stem
            .replace("-Bold", "")
            .replace("-bold", "")
            .replace("_Bold", "")
            .replace("_bold", "")
            .replace(" Bold", "")
            .replace("-Regular", "")
            .replace("-regular", "")
            .replace("_Regular", "")
            .replace("_regular", "")
            .replace(" Regular", "")
            .replace("-Heavy", "")
            .replace(" Heavy", "")
            .replace("-Black", "")
            .replace(" Black", "")
            .trim()
            .to_string();
        let path = p.to_string_lossy().to_string();
        let slot = groups.entry(base).or_insert((None, None));
        if is_bold {
            slot.1 = Some(path);
        } else if slot.0.is_none() {
            slot.0 = Some(path);
        }
    }
    for (name, (reg, bold)) in groups {
        let Some(reg) = reg.or_else(|| bold.clone()) else { continue };
        let bold = bold.unwrap_or_else(|| reg.clone());
        if out.iter().any(|f| f.name == name) {
            continue;
        }
        out.push(FontOpt { name, reg, bold });
    }
    // 自检开关：把扫描结果写到缓存文件，便于无人值守验证
    if std::env::var("YK_FONTDUMP").is_ok() {
        let txt: String = out
            .iter()
            .map(|f| format!("{}\treg={}\tbold={}", f.name, f.reg, f.bold))
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(cache_dir().join("gleam_fonts.txt"), txt);
    }
    out
}

/// 排序权重：我的模板置顶，内置按 ORDER
/// 左栏分组名（按 key 前缀，参考手机端的模板分类）
pub fn tpl_group(key: &str) -> &'static str {
    if key.starts_with("my:") {
        "我的模板"
    } else if key.starts_with("imp-") {
        "印象边框"
    } else if key.starts_with("edge-") || key.starts_with("sig-") {
        "白边边框"
    } else if key.starts_with("corner-") {
        "简约边框"
    } else if key.starts_with("card-") {
        "卡片边框"
    } else if key.starts_with("wm-") || key == "brand-strip" || key == "brand-strip-dark" {
        "水印边框"
    } else if key.starts_with("ratio-") || key == "frost" || key == "paper" {
        "背景模糊"
    } else if key == "brand-clear" {
        "渐变叠字"
    } else if key.starts_with("film") || key == "xpan-cinema" {
        "复古胶片"
    } else if key.starts_with("gallery-") || key.starts_with("polaroid") {
        "艺术画廊"
    } else if key.starts_with("tint-") {
        "莫兰迪色框"
    } else if key == "square" || key == "portrait" || key == "landscape" {
        "画幅裁切"
    } else if key.starts_with("color-") {
        "色卡"
    } else if key.starts_with("poster-") {
        "海报"
    } else {
        // mat 系：classic / mat-*
        "经典白框"
    }
}

/// 功能模块：模板先归模块（左栏第一级），模块内再按 tpl_group 分组（第二级）
pub const MODULES: &[&str] = &["我的模板", "边框", "色卡", "海报", "画幅"];

pub fn tpl_module(key: &str) -> &'static str {
    if key.starts_with("my:") {
        "我的模板"
    } else if key.starts_with("color-") {
        "色卡"
    } else if key.starts_with("poster-") {
        "海报"
    } else if key == "square" || key == "portrait" || key == "landscape" {
        "画幅"
    } else {
        "边框"
    }
}

/// 二级分组严格排序表：保证同一个分组名（如「艺术画廊」「背景模糊」）永远连续出现、绝不重复
pub const GROUP_ORDER: &[&str] = &[
    "我的模板",
    "印象边框",
    "白边边框",
    "卡片边框",
    "水印边框",
    "背景模糊",
    "渐变叠字",
    "复古胶片",
    "艺术画廊",
    "莫兰迪色框",
    "经典白框",
    "色卡",
    "海报",
    "画幅裁切",
];

pub fn tpl_rank(k: &str) -> usize {
    let m = MODULES.iter().position(|m| *m == tpl_module(k)).unwrap_or(0);
    let g = GROUP_ORDER.iter().position(|g| *g == tpl_group(k)).unwrap_or(50);
    let inner = if k.starts_with("my:") {
        0
    } else {
        ORDER.iter().position(|o| *o == k).unwrap_or(180)
    };
    m * 100_000 + g * 500 + inner
}

/// 同一个字段在不同版式含义不同，右栏按版式给语义名
pub fn bar_label(t: &render::Tpl) -> &'static str {
    match t.mode.as_str() {
        "side" => "照片留白",
        "overlay" => "渐变高",
        "poster" if t.poster_layout.as_deref() == Some("letterbox") => "黑边高",
        _ => "底栏",
    }
}

pub fn ratio_label(t: &render::Tpl) -> &'static str {
    match t.mode.as_str() {
        "side" => "侧栏宽",
        "inset" => "白边",
        "poster" if t.poster_layout.as_deref() == Some("split") => "票根宽",
        _ => "留白",
    }
}

/// 当前模板下各右栏控件是否真的影响渲染（与 render.rs 各 render_* 实际读取的字段一一对应）。
/// 不生效的控件在右栏置灰，避免"拖了没反应"。
#[derive(Clone, Copy)]
pub struct Caps {
    pub bar: bool,
    pub ratio: bool,
    pub radius: bool,
    pub brand: bool,
    pub logo_style: bool,
    pub logo_pos: bool,
    pub color: bool,
    /// off_model / off_param / off_sub / off_logo（预览拖动）
    pub off: bool,
    pub scale_model: bool,
    pub scale_param: bool,
    pub scale_sub: bool,
    pub scale_logo: bool,
    pub show_model: bool,
    pub show_logo: bool,
    pub show_params: bool,
    /// 镜头 / 作者 / 时间 / 位置
    pub show_sub: bool,
    /// 留白滑条上限：side 的 ratio 是侧栏宽度占比，量级远大于其它版式
    pub ratio_max: f32,
}

pub fn caps_of(t: &render::Tpl) -> Caps {
    let all = Caps {
        bar: true, ratio: true, radius: false, brand: true, logo_style: true,
        logo_pos: true, color: true, off: true,
        scale_model: true, scale_param: true, scale_sub: true, scale_logo: true,
        show_model: true, show_logo: true, show_params: true, show_sub: true,
        ratio_max: 12.0,
    };
    match t.mode.as_str() {
        // strip 只用 bar（pad 算出来但不用）；副行只有 third=true 时才画
        "strip" => Caps { ratio: false, show_sub: t.third, ..all },
        // float 没有底栏，logo 恒在机型左侧；模糊背景时底色不参与
        "float" => Caps {
            bar: false, radius: true, logo_pos: false,
            color: t.bg.as_deref() != Some("blur"), ..all
        },
        // overlay 文字直接压照片：底色与 logo_pos 都不参与
        "overlay" => Caps { ratio: false, logo_pos: false, color: false, ..all },
        // side：bar=照片四周留白，ratio=侧栏宽度占比；左右由 layout 决定（logo_pos 不参与）
        "side" => Caps { logo_pos: false, ratio_max: 45.0, ..all },
        // corner：文字恒为白字黑描边（不铺底色）；四角位置由 layout 决定
        "corner" => Caps { bar: false, ratio: false, logo_pos: false, color: false, ..all },
        // inset：ratio=白边宽度，文字压照片底部居中
        "inset" => Caps { bar: false, logo_pos: false, ..all },
        // panel：模糊背景 + 居中色卡面板；底栏/留白/圆角/底色/位置都不参与
        "panel" => Caps {
            bar: false, ratio: false, logo_pos: false, color: false, ..all
        },
        // poster：bar=底部带/黑边高（split 不用），ratio=四周留白/票根宽（letterbox 不用），
        // radius=照片圆角；文字块居中
        "poster" => {
            let split = t.poster_layout.as_deref() == Some("split");
            let letterbox = t.poster_layout.as_deref() == Some("letterbox");
            Caps {
                logo_pos: false,
                radius: true,
                bar: !split,
                ratio: !letterbox,
                ratio_max: if split { 45.0 } else { 12.0 },
                ..all
            }
        }
        // mat：除圆角外全部生效
        _ => all,
    }
}

/// 模板显示顺序（按版式逻辑，不按字母序）
pub const ORDER: &[&str] = &[
    // 印象边框
    "imp-left", "imp-right", "imp-narrow", "imp-dark", "imp-wide",
    // 白边边框（仅保留 2 个）
    "edge-both", "sig-plain",
    // 卡片边框
    "card-both", "card-plain",
    // 水印边框
    "wm-left", "wm-right", "wm-dark", "wm-thin", "brand-strip", "brand-strip-dark",
    // 背景模糊
    "ratio-blur", "ratio-frost", "ratio-min",
    // 渐变叠字
    "brand-clear",
    // 复古胶片
    "film", "film-35mm", "film-120", "film-kodak", "film-fuji", "xpan-cinema",
    // 艺术画廊
    "polaroid", "polaroid-dark", "gallery-double", "gallery-viewfinder",
    "gallery-stamp", "gallery-tape", "gallery-stitch",
    // 莫兰迪色框
    "tint-sage", "tint-matcha", "tint-terracotta", "tint-ivory-gold",
    "tint-kraft", "tint-burgundy", "tint-prussian",
    // 经典白框
    "classic", "mat-min", "mat-gallery", "mat-center",
    // 画幅裁切
    "square", "portrait", "landscape",
    // 色卡
    "color-classic", "color-fine", "color-frame", "color-mini",
    // 海报
    "poster-movie", "poster-vogue", "poster-exhibition", "poster-boarding",
    "poster-postcard", "poster-weekly", "poster-honour", "poster-grad",
    "poster-sunset", "poster-blur",
];

pub const BRANDS: &[(&str, &str)] = &[
    ("auto", "自动"), ("leica", "徕卡"), ("nikon", "尼康"), ("sony", "索尼"),
    ("canon", "佳能"), ("fujifilm", "富士"), ("lumix", "松下"), ("hasselblad", "哈苏"),
    ("olympus", "奥巴"), ("ricoh", "理光"), ("sigma", "适马"), ("xiaomi", "小米"),
    ("vivo", "vivo"), ("oppo", "OPPO"), ("huawei", "华为"), ("honor", "荣耀"),
    ("samsung", "三星"), ("dji", "大疆"), ("apple", "Apple"), ("unknown", "无"),
];


pub fn find_logo_dir() -> String {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("assets/logo_png"));
            cands.push(d.join("logo_png"));
            cands.push(d.join("../assets/logo_png"));
            cands.push(d.join("../../assets/logo_png"));
        }
    }
    cands.push(PathBuf::from("assets/logo_png"));
    cands.push(PathBuf::from("../assets/logo_png"));
    cands.push(PathBuf::from("../../assets/logo_png"));
    for c in cands {
        if c.is_dir() {
            return c.to_string_lossy().to_string();
        }
    }
    "assets/logo_png".to_string()
}

/// 内置样例图（无照片时给模板卡片当底图）
pub fn find_sample() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("assets/sample.jpg"));
            cands.push(d.join("assets/sample.jpg"));
            cands.push(d.join("../assets/sample.jpg"));
        }
    }
    cands.push(PathBuf::from("assets/sample.jpg"));
    cands.push(PathBuf::from("../assets/sample.jpg"));
    cands.push(PathBuf::from("../../assets/sample.jpg"));
    cands.into_iter().find(|p| p.is_file())
}

/// 应用图标
pub fn load_icon() -> Option<egui::IconData> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("assets/app.ico"));
            cands.push(d.join("app.ico"));
        }
    }
    cands.push(PathBuf::from("assets/app.ico"));
    cands.push(PathBuf::from("../assets/app.ico"));
    for p in cands {
        if let Ok(img) = image::open(&p) {
            let rgba = img.to_rgba8();
            return Some(egui::IconData {
                rgba: rgba.as_raw().clone(),
                width: rgba.width(),
                height: rgba.height(),
            });
        }
    }
    None
}

/// 长边缩到 n（预览/缩略图的统一入口，避免全尺寸渲染把主线程卡死）
pub fn fit_max(im: &RgbImage, n: u32) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let long = w.max(h);
    if long <= n {
        return im.clone();
    }
    let k = n as f32 / long as f32;
    // 用 fast_image_resize（比 imageops 快数倍）
    render::resize_fast(im, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1))
}

pub fn load_rgb(p: &PathBuf) -> Option<RgbImage> {
    if gleam_core::raw::is_raw_path(p) {
        return gleam_core::raw::decode_raw(p).map(|im| im.to_rgb8());
    }
    let r = ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    let img = r.decode().ok()?;
    // 按 EXIF Orientation 转正（竖拍照片的像素常常是横的）
    let o = exif_orientation(&p.to_string_lossy());
    let img = match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    Some(img.to_rgb8())
}

pub fn parse_color(s: &str) -> [u8; 3] {
    let mut out = [255u8; 3];
    for (i, p) in s.split(',').take(3).enumerate() {
        if let Ok(v) = p.trim().parse::<i32>() {
            out[i] = v.clamp(0, 255) as u8;
        }
    }
    out
}

pub fn scan_dir(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    let ok_ext = matches!(p.extension().and_then(|s| s.to_str()).map(|s| s.to_lowercase()),
                             Some(ref e) if ["jpg", "jpeg", "png", "webp", "tif", "tiff", "nef", "nrw", "dng", "arw", "cr2", "raf", "orf", "rw2", "pef"].contains(&e.as_str()));
                    // 跳过本程序自己导出的成品，避免二次套框
                    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let is_out = stem.ends_with("_framed")
                        || (stem.contains("_framed-")
                            && stem.rsplit('_').next().map(|t| t.starts_with("framed")).unwrap_or(false))
                        // 拼图导出的成品同目录保存，也不要当输入
                        || stem.starts_with("拼图");
                    ok_ext && !is_out
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// 把渲染结果等比放进 THUMB_W×THUMB_H 的深色底（letterbox）
pub fn letterbox(img: &RgbImage, bg: [u8; 3]) -> RgbImage {
    let mut canvas = RgbImage::from_pixel(THUMB_W, THUMB_H, image::Rgb(bg));
    let k = (THUMB_W as f32 / img.width() as f32)
        .min(THUMB_H as f32 / img.height() as f32);
    let w = (img.width() as f32 * k).round().max(1.0) as u32;
    let h = (img.height() as f32 * k).round().max(1.0) as u32;
    let scaled = image::imageops::resize(img, w, h, image::imageops::FilterType::Triangle);
    let x = (THUMB_W - w) / 2;
    let y = (THUMB_H - h) / 2;
    image::imageops::replace(&mut canvas, &scaled, x as i64, y as i64);
    canvas
}



/// 按原图真实宽高比等比居中绘制缩略图（彻底解决竖图在横框胶片条里被压扁拉伸的问题）
pub fn draw_thumb_contain(painter: &egui::Painter, tex: &egui::TextureHandle, box_rect: egui::Rect) {
    let sz = tex.size_vec2();
    if sz.x <= 0.0 || sz.y <= 0.0 || box_rect.width() <= 0.0 || box_rect.height() <= 0.0 {
        return;
    }
    let scale = (box_rect.width() / sz.x).min(box_rect.height() / sz.y);
    let draw = egui::Rect::from_center_size(box_rect.center(), sz * scale);
    painter.image(
        tex.id(),
        draw,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

static CUSTOM_CACHE_DIR: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

fn default_cache_dir() -> &'static (PathBuf, bool) {
    static CACHE: std::sync::OnceLock<(PathBuf, bool)> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        let base_dir = gleam_core::render::data_dir();
        let probe = base_dir.join(".gs_cache_probe");
        let writable = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&probe)
            .is_ok();
        let _ = std::fs::remove_file(&probe);
        if writable {
            return (base_dir.join("cache"), true);
        }
        let fallback = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("GleamStudio")
            .join("cache");
        (fallback, false)
    })
}

/// 设置或清除用户自定义的缓存目录（空路径视为恢复默认）。
pub fn set_custom_cache_dir(dir: Option<PathBuf>) {
    let clean = dir.filter(|p| !p.as_os_str().is_empty());
    if let Ok(mut guard) = CUSTOM_CACHE_DIR.write() {
        *guard = clean;
    }
}

/// 当前是否启用了用户自定义缓存目录。
pub fn is_using_custom_cache_dir() -> bool {
    CUSTOM_CACHE_DIR
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|_| true))
        .unwrap_or(false)
}

/// 探测目录是否存在（不存在则尝试创建）且可写入。
pub fn probe_dir_writable(dir: &std::path::Path) -> Result<(), String> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Err(format!("无法创建目录：{}", e));
    }
    let probe = dir.join(".gs_cache_probe");
    match std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!("目录不可写：{}", e)),
    }
}

/// 返回当前生效的磁盘缓存目录路径（不主动创建空目录，适合界面展示与统计）。
pub fn cache_dir_path() -> PathBuf {
    if let Ok(guard) = CUSTOM_CACHE_DIR.read() {
        if let Some(custom) = guard.as_ref() {
            return custom.clone();
        }
    }
    default_cache_dir().0.clone()
}

/// 便携磁盘缓存目录（按需创建）：优先用户自定义目录；不可用时回退至默认目录（软件同级 `cache/` 或 `%LOCALAPPDATA%\GleamStudio\cache`）。
pub fn cache_dir() -> PathBuf {
    let custom = CUSTOM_CACHE_DIR.read().ok().and_then(|g| g.clone());
    if let Some(dir) = custom {
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    let def = default_cache_dir().0.clone();
    let _ = std::fs::create_dir_all(&def);
    def
}

/// 当前缓存目录是否落在软件同级便携默认目录中。
pub fn cache_dir_is_portable() -> bool {
    !is_using_custom_cache_dir() && default_cache_dir().1
}

/// 识别拾光室生成的临时缓存与调试文件名（白名单保护，绝不误删目录内的用户文件）。
fn is_gleam_cache_file_name(name: &str) -> bool {
    (name.starts_with("yk_dev_") && name.ends_with(".jpg"))
        || (name.starts_with("yk_dev_col_") && name.ends_with(".jpg"))
        || (name.starts_with("yk_col_dev_") && name.ends_with(".png"))
        || (name.starts_with("yk_frame_col_") && name.ends_with(".jpg"))
        || name == "gleam_collage_to_frame.png"
        || name == "gleam_perf.txt"
        || name == "gleam_fonts.txt"
}

fn cache_size_in_dir(dir: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut total = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            if is_gleam_cache_file_name(name) {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    total
}

fn paths_same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

/// 统计当前磁盘缓存总字节数（仅统计拾光室白名单缓存文件，包含旧版 `%TEMP%` 历史残留）。
pub fn cache_size_bytes() -> u64 {
    let cdir = cache_dir_path();
    let mut total = if cdir.exists() { cache_size_in_dir(&cdir) } else { 0 };
    let tdir = std::env::temp_dir();
    if !paths_same_dir(&cdir, &tdir) {
        total = total.saturating_add(cache_size_in_dir(&tdir));
    }
    total
}

fn is_kept_path(
    p: &std::path::Path,
    keep_raw: &std::collections::HashSet<PathBuf>,
    keep_canon: &std::collections::HashSet<PathBuf>,
) -> bool {
    if keep_raw.contains(p) {
        return true;
    }
    if let Ok(cp) = std::fs::canonicalize(p) {
        if keep_canon.contains(&cp) {
            return true;
        }
    }
    false
}

fn clean_cache_in_dir(
    dir: &std::path::Path,
    keep_raw: &std::collections::HashSet<PathBuf>,
    keep_canon: &std::collections::HashSet<PathBuf>,
) -> (u64, usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return (0, 0) };
    let mut freed = 0u64;
    let mut deleted = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            if is_gleam_cache_file_name(name) && p.is_file() && !is_kept_path(&p, keep_raw, keep_canon) {
                let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if std::fs::remove_file(&p).is_ok() {
                    freed = freed.saturating_add(len);
                    deleted += 1;
                }
            }
        }
    }
    (freed, deleted)
}

/// 清理磁盘缓存与旧版 `%TEMP%` 历史残留（仅删除拾光室白名单缓存文件，保留 `keep_paths` 中正在编辑的文件）。
/// 返回 `(释放字节数, 删除文件数)`。
pub fn clear_disk_cache(keep_paths: &std::collections::HashSet<PathBuf>) -> (u64, usize) {
    let mut keep_canon = std::collections::HashSet::with_capacity(keep_paths.len());
    for kp in keep_paths {
        if let Ok(cp) = std::fs::canonicalize(kp) {
            keep_canon.insert(cp);
        }
    }
    let cdir = cache_dir_path();
    let (mut freed, mut deleted) = if cdir.exists() {
        clean_cache_in_dir(&cdir, keep_paths, &keep_canon)
    } else {
        (0, 0)
    };

    let tdir = std::env::temp_dir();
    if !paths_same_dir(&cdir, &tdir) {
        let (f, d) = clean_cache_in_dir(&tdir, keep_paths, &keep_canon);
        freed = freed.saturating_add(f);
        deleted += d;
    }
    (freed, deleted)
}

/// 将字节数格式化为易读字符串。
pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(1536), "2 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 + 512 * 1024), "3.5 MB");
    }

    #[test]
    fn gleam_cache_file_name_matching() {
        assert!(is_gleam_cache_file_name("yk_dev_photo_deadbeef.jpg"));
        assert!(is_gleam_cache_file_name("yk_dev_col_photo_12345678.jpg"));
        assert!(is_gleam_cache_file_name("yk_col_dev_1700000000.png"));
        assert!(is_gleam_cache_file_name("yk_frame_col_1700000000.jpg"));
        assert!(is_gleam_cache_file_name("gleam_collage_to_frame.png"));
        assert!(is_gleam_cache_file_name("gleam_perf.txt"));
        assert!(is_gleam_cache_file_name("gleam_fonts.txt"));
        assert!(!is_gleam_cache_file_name("settings.json"));
        assert!(!is_gleam_cache_file_name("photo.jpg"));
        assert!(!is_gleam_cache_file_name("my_photo.jpg"));
        assert!(!is_gleam_cache_file_name("notes.txt"));
        assert!(!is_gleam_cache_file_name("yk_dev_other.png"));
    }

    #[test]
    fn whitelist_cleanup_preserves_user_files() {
        let dir = std::env::temp_dir().join(format!(
            "gs_cache_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        assert!(probe_dir_writable(&dir).is_ok());

        let cache_file = dir.join("yk_frame_col_123.jpg");
        let keep_file = dir.join("yk_dev_active_abcd1234.jpg");
        let user_photo = dir.join("my_photo.jpg");
        let user_note = dir.join("notes.txt");
        let sub_dir = dir.join("personal");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let sub_file = sub_dir.join("yk_frame_col_999.jpg");

        std::fs::write(&cache_file, b"12345").unwrap();
        std::fs::write(&keep_file, b"67890").unwrap();
        std::fs::write(&user_photo, b"photo").unwrap();
        std::fs::write(&user_note, b"note").unwrap();
        std::fs::write(&sub_file, b"nested").unwrap();

        assert_eq!(cache_size_in_dir(&dir), 10);

        let mut keep_raw = std::collections::HashSet::new();
        keep_raw.insert(keep_file.clone());
        let mut keep_canon = std::collections::HashSet::new();
        if let Ok(c) = std::fs::canonicalize(&keep_file) {
            keep_canon.insert(c);
        }
        let (freed, cnt) = clean_cache_in_dir(&dir, &keep_raw, &keep_canon);
        assert_eq!(cnt, 1);
        assert_eq!(freed, 5);
        assert!(!cache_file.exists());
        assert!(keep_file.exists());
        assert!(user_photo.exists());
        assert!(user_note.exists());
        assert!(sub_file.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
