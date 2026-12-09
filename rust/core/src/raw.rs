//! 轻量纯 Rust RAW（尼康 NEF / DNG / ARW / CR2 / RAF）解码支持
//!
//! 尼康全系 NEF（包括传统无损压缩及 Z8/Z9/Zf 的 HE/HE* 高效率压缩 RAW）均在文件内部嵌入了
//! 带机内色彩科学的全尺寸高质量 JPEG 预览流。本模块扫描并提取其中体积最大的完整 JPEG 流，
//! 配合 EXIF Orientation 转正，实现毫秒级打开、修图、套相框、拼图与 EXIF 保留，
//! 零 C 依赖、单文件分发。

use std::path::Path;

use image::DynamicImage;

/// 判断路径是否为支持的相机 RAW 格式（含尼康 NEF）
pub fn is_raw_path(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "nef" | "nrw" | "dng" | "arw" | "cr2" | "raf" | "orf" | "rw2" | "pef"
            )
        })
        .unwrap_or(false)
}

/// 从 RAW 文件（如尼康 NEF）中提取最大的高清内嵌 JPEG 字节流
pub fn extract_largest_jpeg(data: &[u8]) -> Option<&[u8]> {
    let mut best: Option<&[u8]> = None;
    let mut i = 0usize;
    let n = data.len();
    while i + 4 < n {
        // 寻找 JPEG SOI（0xFF 0xD8）紧跟常见段头（0xFF 0xE0/E1/E2/DB/C0/C4/FE）
        if data[i] == 0xFF
            && data[i + 1] == 0xD8
            && data[i + 2] == 0xFF
            && matches!(
                data[i + 3],
                0xE0 | 0xE1 | 0xE2 | 0xDB | 0xC0 | 0xC2 | 0xC4 | 0xFE
            )
        {
            if let Some(end) = find_jpeg_end(data, i) {
                let slice = &data[i..end];
                // 忽略小于 16KB 的微小缩略图，只选高清全尺寸预览流
                if slice.len() > 16 * 1024 && best.map(|b| slice.len() > b.len()).unwrap_or(true) {
                    best = Some(slice);
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    best
}

/// 按 JPEG 语法段步进定位对应的 EOI（0xFF 0xD9），避免被压缩熵流里的随机字节误截断
fn find_jpeg_end(data: &[u8], start: usize) -> Option<usize> {
    let n = data.len();
    let mut i = start + 2;
    while i + 1 < n {
        if data[i] != 0xFF {
            return None;
        }
        let mut m = data[i + 1];
        while m == 0xFF {
            i += 1;
            if i + 1 >= n {
                return None;
            }
            m = data[i + 1];
        }
        i += 2;
        if m == 0xD9 {
            return Some(i);
        }
        if m == 0xDA {
            // 进入扫描熵编码流：向后寻找 0xFF 0xD9（跳过 0xFF 0x00 填充与 RSTn 0xD0..=0xD7）
            while i + 1 < n {
                if data[i] == 0xFF {
                    let next = data[i + 1];
                    if next == 0xD9 {
                        return Some(i + 2);
                    }
                    if next == 0x00 || (0xD0..=0xD7).contains(&next) || next == 0xFF {
                        i += 2;
                        continue;
                    }
                    // 其他合法段标记（如多扫描帧里的 DHT/SOS）回到外层解析
                    break;
                }
                i += 1;
            }
            continue;
        }
        if (0xD0..=0xD8).contains(&m) || m == 0x01 {
            continue;
        }
        if i + 2 > n {
            return None;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > n {
            return None;
        }
        i += seg_len;
    }
    None
}

/// 解码 RAW 文件（含尼康 NEF），自动按 EXIF Orientation 转正
pub fn decode_raw(path: &Path) -> Option<DynamicImage> {
    let data = std::fs::read(path).ok()?;
    let jpeg = extract_largest_jpeg(&data)?;
    let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).ok()?;
    let o = crate::exif_orientation(&path.to_string_lossy());
    let oriented = match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    Some(oriented)
}


// ═══════════════════ 双轨之二：rawler 14-bit 线性显影轨 ═══════════════════

use crate::develop::LinearImage;

/// RAW 双轨加载结果
pub enum RawTrack {
    /// 浏览轨：raw 内嵌 JPEG 预览（毫秒级，带机内色彩科学）
    Preview(DynamicImage),
    /// 显影轨：传感器线性光（14-bit 精度，供修图/导出做真正的高光恢复）
    Linear(LinearImage),
}

/// 是否应当尝试线性轨（只有 RAW 才需要；JPG/PNG 走原有管线）
pub fn can_develop(path: &Path) -> bool {
    is_raw_path(path)
}

/// 用 rawler 解出 14-bit 线性光数据。
///
/// 管线：Rescale（黑/白电平归一化）→ Demosaic（PPG）→ FujiRotate → CropActiveArea
/// → WhiteBalance（as-shot）→ Calibrate（相机矩阵 → sRGB primaries）→ CropDefault，
/// **跳过 `SRgb` 步**，因此拿到的是未 gamma 编码的线性光，>1.0 的高光余量完整保留。
///
/// 遇到 rawler 不支持的压缩（尼康 HE/HE*、部分加密 DNG 等）或任何解码失败都返回 `None`，
/// 调用方据此回退到 [`decode_raw`] 的内嵌 JPEG 预览 —— 不 panic、不白屏。
pub fn decode_linear(path: &Path) -> Option<LinearImage> {
    use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};

    let raw = rawler::decode_file(path).ok()?;
    let steps = [
        ProcessingStep::Rescale,
        ProcessingStep::Demosaic,
        ProcessingStep::FujiRotate,
        ProcessingStep::CropActiveArea,
        ProcessingStep::WhiteBalance,
        ProcessingStep::Calibrate,
        ProcessingStep::CropDefault,
    ];
    let inter = RawDevelop::new_with(&steps).develop_intermediate(&raw).ok()?;

    let lin = match inter {
        Intermediate::ThreeColor(c) => LinearImage {
            width: c.width as u32,
            height: c.height as u32,
            data: c.data,
        },
        Intermediate::FourColor(c) => LinearImage {
            width: c.width as u32,
            height: c.height as u32,
            data: c.data.iter().map(|p| [p[0], p[1], p[2]]).collect(),
        },
        Intermediate::Monochrome(p) => LinearImage {
            width: p.width as u32,
            height: p.height as u32,
            data: p.data.iter().map(|v| [*v, *v, *v]).collect(),
        },
    };
    if lin.is_empty() {
        return None;
    }
    let o = crate::exif_orientation(&path.to_string_lossy());
    Some(lin.oriented(o))
}

/// 双轨加载：要线性就给线性（失败自动回退），只要浏览就只抽内嵌预览。
pub fn load_raw(path: &Path, want_linear: bool) -> Option<RawTrack> {
    if want_linear {
        if let Some(lin) = decode_linear(path) {
            return Some(RawTrack::Linear(lin));
        }
    }
    decode_raw(path).map(RawTrack::Preview)
}
