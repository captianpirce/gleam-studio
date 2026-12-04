//! 无状态的工具与常量：字体扫描、模板排序、图像小工具。
#![allow(dead_code)]

use std::path::PathBuf;

use eframe::egui;

use image::{ImageReader, RgbImage};
use yingkuang_core::{exif_orientation, render};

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
    // 自检开关：把扫描结果写到临时文件，便于无人值守验证
    if std::env::var("YK_FONTDUMP").is_ok() {
        let txt: String = out
            .iter()
            .map(|f| format!("{}\treg={}\tbold={}", f.name, f.reg, f.bold))
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(std::env::temp_dir().join("yingkuang_fonts.txt"), txt);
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
    } else if key.starts_with("edge-") {
        "白边边框"
    } else if key.starts_with("corner-") {
        "简约边框"
    } else if key.starts_with("card-") {
        "卡片边框"
    } else if key.starts_with("wm-") {
        "水印边框"
    } else if key.starts_with("sig-") {
        "签名边框"
    } else if key.starts_with("ratio-") {
        "留白边框"
    } else {
        "经典边框"
    }
}

pub fn tpl_rank(k: &str) -> usize {
    if k.starts_with("my:") {
        0
    } else {
        100 + ORDER.iter().position(|o| *o == k).unwrap_or(900)
    }
}

/// 模板显示顺序（按版式逻辑，不按字母序）
pub const ORDER: &[&str] = &[
    "imp-left", "imp-right", "imp-narrow", "imp-dark",
    "imp-wide", "edge-brand", "edge-param", "edge-both",
    "edge-none", "corner-param", "corner-tl", "corner-tr",
    "corner-br", "card-logo", "card-param", "card-both",
    "card-plain", "wm-left", "wm-right", "wm-dark",
    "wm-thin", "sig-brand", "sig-param", "sig-plain",
    "ratio-blur", "ratio-min", "classic", "mat-min",
    "mat-gallery", "mat-center", "mat-right", "film",
    "polaroid", "clean", "brand-strip", "brand-strip-dark",
    "strip-one", "frost", "paper", "brand-clear",
    "square", "portrait", "landscape",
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
                             Some(ref e) if ["jpg", "jpeg", "png", "webp", "tif", "tiff"].contains(&e.as_str()));
                    // 跳过本程序自己导出的成品，避免二次套框
                    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let is_out = stem.ends_with("_framed")
                        || (stem.contains("_framed-")
                            && stem.rsplit('_').next().map(|t| t.starts_with("framed")).unwrap_or(false));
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

