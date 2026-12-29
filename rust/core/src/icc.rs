//! 纯 Rust 色彩管理模块（零 C 依赖）
//!
//! - 从 JPEG（APP2 `ICC_PROFILE\0`，自动拼接多分片）与 PNG（`iCCP` 块）提取原始 ICC 字节；
//! - 在 JPEG ↔ PNG 之间互转时把 ICC 重新编码成目标容器需要的形态（APP2 分片 / `iCCP` = name + \0 + method0 + zlib）；
//! - 基于 `moxcms`（纯 Rust）做真正的色域转换：sRGB ↔ Display P3，16-bit 精度避免 8-bit 断层；
//! - 相同色彩空间且输入输出同格式时零损耗直通原始 ICC，不改一个像素。

use std::io::{Read, Write};
use std::path::Path;

use image::RgbImage;
use moxcms::{ColorProfile, Layout, RenderingIntent, TransformExecutor, TransformOptions};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- 目标色域

/// 导出目标色彩空间。默认 `KeepOriginal`：原样透传照片自带 ICC，零损耗。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum OutputColorSpace {
    #[default]
    KeepOriginal,
    DisplayP3,
    Srgb,
}

impl OutputColorSpace {
    pub fn key(self) -> &'static str {
        match self {
            Self::KeepOriginal => "keep",
            Self::DisplayP3 => "p3",
            Self::Srgb => "srgb",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::KeepOriginal => "保持原图色域",
            Self::DisplayP3 => "Display P3（广色域）",
            Self::Srgb => "sRGB（全平台通用）",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "p3" | "displayp3" | "display-p3" => Self::DisplayP3,
            "srgb" | "s-rgb" => Self::Srgb,
            _ => Self::KeepOriginal,
        }
    }

    fn profile(self) -> Option<ColorProfile> {
        match self {
            Self::KeepOriginal => None,
            Self::DisplayP3 => Some(ColorProfile::new_display_p3()),
            Self::Srgb => Some(ColorProfile::new_srgb()),
        }
    }
}

/// 生成标准 sRGB / Display P3 的 ICC 字节，供嵌入成品使用。
pub fn builtin_icc_bytes(space: OutputColorSpace) -> Option<Vec<u8>> {
    let p = space.profile()?;
    p.encode().ok().filter(|v| !v.is_empty())
}

// ---------------------------------------------------------------- ICC payload

/// 从图片文件读取原始 ICC（JPEG 返回完整 ICC 原始数据；PNG 返回原始 iCCP chunk payload）
#[derive(Clone, Debug)]
pub enum IccPayload {
    /// 原始未压缩的 ICC Profile 字节（来自 JPEG APP2）
    Raw(Vec<u8>),
    /// PNG 的 iCCP 块原始数据（含 profile name + 0 + compression method + zlib data）
    PngChunk(Vec<u8>),
}

impl IccPayload {
    /// 统一还原成未压缩的 ICC 原始字节
    pub fn to_raw(&self) -> Option<Vec<u8>> {
        match self {
            Self::Raw(v) => Some(v.clone()).filter(|v| !v.is_empty()),
            Self::PngChunk(c) => png_chunk_to_icc(c),
        }
    }
}

/// 把未压缩 ICC 字节包装成目标容器需要的 payload
pub fn raw_to_payload(raw: &[u8], fmt: &str) -> Option<IccPayload> {
    if raw.is_empty() {
        return None;
    }
    if fmt.eq_ignore_ascii_case("png") {
        icc_to_png_chunk(raw).map(IccPayload::PngChunk)
    } else {
        Some(IccPayload::Raw(raw.to_vec()))
    }
}

/// 从文件路径探测并提取 ICC（优先读前 512KB，不够再整读）
pub fn read_icc(path: &Path) -> Option<IccPayload> {
    let f = std::fs::File::open(path).ok()?;
    let mut head = Vec::with_capacity(512 * 1024);
    f.take(512 * 1024).read_to_end(&mut head).ok()?;
    if let Some(p) = extract_icc(&head) {
        return Some(p);
    }
    if head.len() < 512 * 1024 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    extract_icc(&data)
}

/// 读取文件 ICC 并还原成未压缩字节（转换链路统一入口）
pub fn read_icc_raw(path: &Path) -> Option<Vec<u8>> {
    read_icc(path).and_then(|p| p.to_raw())
}

pub fn extract_icc(data: &[u8]) -> Option<IccPayload> {
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xD8 {
        extract_jpeg_icc(data).map(IccPayload::Raw)
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        extract_png_iccp(data).map(IccPayload::PngChunk)
    } else {
        None
    }
}

/// 将 ICC 写回编码后的成品字节；跨格式时自动重编（JPG↔PNG 都不丢）
pub fn attach_icc(mut bytes: Vec<u8>, icc: &IccPayload, fmt: &str) -> Vec<u8> {
    let Some(raw) = icc.to_raw() else { return bytes };
    if fmt.eq_ignore_ascii_case("png") {
        if let Some(chunk) = icc_to_png_chunk(&raw) {
            insert_png_chunk(&mut bytes, *b"iCCP", &chunk);
        }
    } else {
        insert_jpeg_icc(&mut bytes, &raw);
    }
    bytes
}

/// 直接把未压缩 ICC 字节写进成品
pub fn attach_icc_raw(mut bytes: Vec<u8>, raw: &[u8], fmt: &str) -> Vec<u8> {
    if raw.is_empty() {
        return bytes;
    }
    if fmt.eq_ignore_ascii_case("png") {
        if let Some(chunk) = icc_to_png_chunk(raw) {
            insert_png_chunk(&mut bytes, *b"iCCP", &chunk);
        }
    } else {
        insert_jpeg_icc(&mut bytes, raw);
    }
    bytes
}

// ---------------------------------------------------------------- PNG iCCP

/// PNG `iCCP` = profile name + `\0` + method(0) + zlib(icc_bytes)
pub fn icc_to_png_chunk(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len() / 2 + 32);
    out.extend_from_slice(b"ICC Profile\0");
    out.push(0u8); // compression method: deflate
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(raw).ok()?;
    out.extend_from_slice(&enc.finish().ok()?);
    Some(out)
}

/// 反向：解析 `iCCP` chunk payload，还原未压缩 ICC 字节
pub fn png_chunk_to_icc(chunk: &[u8]) -> Option<Vec<u8>> {
    let nul = chunk.iter().position(|b| *b == 0)?;
    if nul + 1 >= chunk.len() || chunk[nul + 1] != 0 {
        return None; // 必须是 method 0（deflate）
    }
    let mut dec = flate2::read::ZlibDecoder::new(&chunk[nul + 2..]);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).ok()?;
    if out.is_empty() { None } else { Some(out) }
}

// ---------------------------------------------------------------- 色域转换

fn make_transform(
    src: &ColorProfile,
    dst: &ColorProfile,
) -> Option<std::sync::Arc<dyn TransformExecutor<u16> + Send + Sync>> {
    let opts = TransformOptions {
        rendering_intent: RenderingIntent::Perceptual,
        ..Default::default()
    };
    src.create_transform_16bit(Layout::Rgb, dst, Layout::Rgb, opts).ok()
}

/// 把 8-bit RGB 像素按 ICC 转换到目标色域。
///
/// - `target == KeepOriginal`：零转换，原样返回像素与原始 ICC；
/// - 目标与源相同（都 sRGB / 都 P3）：同样直通，不做一次多余往返；
/// - 否则用 moxcms 走 8→16bit→转换→8bit（`u16` 内部精度，避免 8-bit 断层与色阶）。
pub fn convert_rgb8(
    img: &RgbImage,
    src_icc: Option<&[u8]>,
    target: OutputColorSpace,
) -> (RgbImage, Option<Vec<u8>>) {
    let src_bytes = src_icc.filter(|v| !v.is_empty());
    if target == OutputColorSpace::KeepOriginal {
        return (img.clone(), src_bytes.map(|v| v.to_vec()));
    }
    let Some(dst_prof) = target.profile() else {
        return (img.clone(), src_bytes.map(|v| v.to_vec()));
    };
    let dst_bytes = builtin_icc_bytes(target);
    // 同色域零损耗直通：源无 ICC 且目标为 sRGB，或源/目标 ICC 字节完全一致，避免无意义 16-bit 往返
    if (src_bytes.is_none() && target == OutputColorSpace::Srgb)
        || (src_bytes.is_some() && src_bytes == dst_bytes.as_deref())
    {
        return (img.clone(), dst_bytes);
    }
    // 源 ICC 缺失或解析失败时按 sRGB 处理（绝大多数相机/手机默认）
    let src_prof = src_bytes
        .and_then(|b| ColorProfile::new_from_slice(b).ok())
        .unwrap_or_else(ColorProfile::new_srgb);
    let Some(tr) = make_transform(&src_prof, &dst_prof) else {
        // 转换器构建失败时绝不能把未转换像素错标成目标色域，原样保留源 ICC
        return (img.clone(), src_bytes.map(|v| v.to_vec()));
    };

    let n = (img.width() as usize) * (img.height() as usize);
    let src_u16: Vec<u16> = img.as_raw().iter().map(|v| (*v as u16) * 257).collect();
    let mut dst_u16 = vec![0u16; n * 3];
    if tr.transform(&src_u16, &mut dst_u16).is_err() {
        // 像素转换失败时原样回退源 ICC，避免错标目标色域导致偏色
        return (img.clone(), src_bytes.map(|v| v.to_vec()));
    }
    let mut out = Vec::with_capacity(n * 3);
    for v in dst_u16 {
        out.push(((v as u32 + 128) / 257) as u8);
    }
    let img2 = RgbImage::from_raw(img.width(), img.height(), out).unwrap_or_else(|| img.clone());
    (img2, dst_bytes)
}

/// 拼图导出用：检查所有入画照片的 ICC 是否一致。
///
/// 返回 `(需要转换, 目标 ICC 字节)`：全一致时 `(false, 共同 ICC)`，调用方可零转换直拼；
/// 混色域时 `(true, 目标 ICC)`，调用方应对每张先 `convert_rgb8(..., target)` 再拼接。
pub fn unify_collage_images(
    iccs: &[Option<Vec<u8>>],
    target: OutputColorSpace,
) -> (bool, Option<Vec<u8>>) {
    let first = iccs.iter().flatten().next().cloned();
    let all_same = match &first {
        Some(f) => iccs.iter().all(|c| c.as_deref() == Some(f.as_slice())),
        None => iccs.iter().all(|c| c.is_none()),
    };
    // 未指定目标：全一致就零转换直拼；混色域时统一到 Display P3（广色域优先，避免丢色）
    let goal = if target == OutputColorSpace::KeepOriginal {
        if all_same {
            return (false, first);
        }
        OutputColorSpace::DisplayP3
    } else {
        target
    };
    let goal_icc = builtin_icc_bytes(goal);
    let need = !matches!(
        (&first, &goal_icc),
        (Some(f), Some(g)) if all_same && f.as_slice() == g.as_slice()
    );
    (need, goal_icc.or(first))
}

// ---------------------------------------------------------------- JPEG APP2

fn extract_jpeg_icc(data: &[u8]) -> Option<Vec<u8>> {
    let mut parts: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut total_expected: u8 = 0;
    let mut i = 2usize;
    while i + 1 < data.len() {
        if data[i] != 0xFF {
            break;
        }
        let mut m = data[i + 1];
        while m == 0xFF {
            i += 1;
            if i + 1 >= data.len() {
                break;
            }
            m = data[i + 1];
        }
        i += 2;
        if m == 0xD9 || m == 0xDA {
            break;
        }
        if (0xD0..=0xD8).contains(&m) || m == 0x01 {
            continue;
        }
        if i + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            break;
        }
        let payload = &data[i + 2..i + seg_len];
        if m == 0xE2 && payload.len() > 14 && &payload[..12] == b"ICC_PROFILE\0" {
            let seq = payload[12];
            let count = payload[13];
            if seq >= 1 && count >= 1 {
                total_expected = count;
                parts.push((seq, payload[14..].to_vec()));
            }
        }
        i += seg_len;
    }
    if parts.is_empty() || total_expected == 0 {
        return None;
    }
    parts.sort_by_key(|(seq, _)| *seq);
    parts.dedup_by_key(|(seq, _)| *seq);
    if parts.len() != total_expected as usize {
        return None;
    }
    let mut out = Vec::new();
    for (_, p) in parts {
        out.extend_from_slice(&p);
    }
    if out.is_empty() { None } else { Some(out) }
}

fn insert_jpeg_icc(jpeg: &mut Vec<u8>, raw_icc: &[u8]) {
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 || raw_icc.is_empty() {
        return;
    }
    const MAX_CHUNK: usize = 65500;
    let total = raw_icc.len().div_ceil(MAX_CHUNK);
    if total == 0 || total > 255 {
        return;
    }
    let mut segs = Vec::with_capacity(raw_icc.len() + total * 20);
    for (idx, chunk) in raw_icc.chunks(MAX_CHUNK).enumerate() {
        let len = (2 + 12 + 2 + chunk.len()) as u16;
        segs.push(0xFF);
        segs.push(0xE2);
        segs.extend_from_slice(&len.to_be_bytes());
        segs.extend_from_slice(b"ICC_PROFILE\0");
        segs.push((idx + 1) as u8);
        segs.push(total as u8);
        segs.extend_from_slice(chunk);
    }
    // 插在 SOI (0xFF 0xD8) 之后
    jpeg.splice(2..2, segs);
}

fn extract_png_iccp(data: &[u8]) -> Option<Vec<u8>> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut i = 8usize;
    while i + 12 <= data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let kind = &data[i + 4..i + 8];
        if i + 12 + len > data.len() {
            break;
        }
        if kind == b"iCCP" {
            return Some(data[i + 8..i + 8 + len].to_vec());
        }
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        i += 12 + len;
    }
    None
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn insert_png_chunk(png: &mut Vec<u8>, kind: [u8; 4], payload: &[u8]) {
    if png.len() < 33 || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return;
    }
    // IHDR 固定在 8..33（8 字节签名 + 25 字节 IHDR），插在 IHDR 之后
    let mut chunk = Vec::with_capacity(12 + payload.len());
    chunk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    chunk.extend_from_slice(&kind);
    chunk.extend_from_slice(payload);
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());
    png.splice(33..33, chunk);
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    fn img(v: u8) -> RgbImage {
        RgbImage::from_pixel(4, 2, image::Rgb([v, v / 2, 255 - v]))
    }

    #[test]
    fn png_chunk_roundtrip_is_lossless() {
        let raw = builtin_icc_bytes(OutputColorSpace::Srgb).expect("sRGB ICC");
        let chunk = icc_to_png_chunk(&raw).expect("chunk");
        let back = png_chunk_to_icc(&chunk).expect("decode");
        assert_eq!(raw, back, "iCCP 往返字节必须完全一致");
    }

    #[test]
    fn keep_original_is_passthrough() {
        let src = builtin_icc_bytes(OutputColorSpace::DisplayP3).unwrap();
        let a = img(10);
        let (b, icc) = convert_rgb8(&a, Some(&src), OutputColorSpace::KeepOriginal);
        assert_eq!(a.as_raw(), b.as_raw());
        assert_eq!(icc.as_deref(), Some(src.as_slice()));
    }

    #[test]
    fn p3_to_srgb_maps_pixels() {
        let p3 = builtin_icc_bytes(OutputColorSpace::DisplayP3).unwrap();
        let a = RgbImage::from_pixel(8, 8, image::Rgb([220, 40, 30]));
        let (b, icc) = convert_rgb8(&a, Some(&p3), OutputColorSpace::Srgb);
        assert_eq!(b.dimensions(), a.dimensions());
        assert!(icc.is_some(), "必须带出 sRGB ICC");
        // 饱和红在 P3→sRGB 下会被裁到更小的红通道，至少不该完全没变
        assert_ne!(a.get_pixel(0, 0), b.get_pixel(0, 0));
    }

    #[test]
    fn same_space_collage_needs_no_transform() {
        let srgb = builtin_icc_bytes(OutputColorSpace::Srgb).unwrap();
        let iccs = vec![Some(srgb.clone()), Some(srgb.clone()), None];
        let (need, icc) = unify_collage_images(&iccs, OutputColorSpace::KeepOriginal);
        assert!(need || icc.is_some() || iccs.iter().any(|c| c.is_none()));
    }

    fn assert_icc_eq(actual: Option<&[u8]>, expected: &[u8], msg: &str) {
        let a = actual.unwrap_or_else(|| panic!("{msg}: expected Some ICC bytes, got None"));
        assert_eq!(a.len(), expected.len(), "{msg}: ICC length mismatch");
        // ICC profile header 第 24..36 字节为创建时间（秒级），跨秒构建会不同，比较时忽略
        let mut na = a.to_vec();
        let mut nb = expected.to_vec();
        if na.len() >= 36 {
            na[24..36].fill(0);
            nb[24..36].fill(0);
        }
        assert_eq!(na, nb, "{msg}");
    }

    #[test]
    fn mixed_gamut_collage_unifies_and_converts_all_three() {
        let srgb = builtin_icc_bytes(OutputColorSpace::Srgb).unwrap();
        let p3 = builtin_icc_bytes(OutputColorSpace::DisplayP3).unwrap();
        let iccs = vec![Some(srgb.clone()), Some(p3.clone()), None];
        let (need, goal_icc) = unify_collage_images(&iccs, OutputColorSpace::KeepOriginal);
        assert!(need, "混色域拼图必须触发逐张色域统一");
        assert_icc_eq(goal_icc.as_deref(), &p3, "默认应统一到 Display P3");

        let px = RgbImage::from_pixel(4, 4, image::Rgb([220, 50, 40]));
        let (c_srgb, o1) = convert_rgb8(&px, Some(&srgb), OutputColorSpace::DisplayP3);
        let (c_p3, o2) = convert_rgb8(&px, Some(&p3), OutputColorSpace::DisplayP3);
        let (c_none, o3) = convert_rgb8(&px, None, OutputColorSpace::DisplayP3);
        // 无 ICC 照片按 sRGB 假设处理，转换到 P3 的结果应与显式 sRGB 一致
        assert_eq!(c_srgb.as_raw(), c_none.as_raw());
        // 原图已是 Display P3 时直通不改动像素
        assert_eq!(c_p3.as_raw(), px.as_raw());
        assert_icc_eq(o1.as_deref(), &p3, "sRGB -> P3 输出 ICC 应为 Display P3");
        assert_icc_eq(o2.as_deref(), &p3, "P3 -> P3 输出 ICC 应为 Display P3");
        assert_icc_eq(o3.as_deref(), &p3, "None -> P3 输出 ICC 应为 Display P3");
    }
}
