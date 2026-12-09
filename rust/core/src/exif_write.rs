//! EXIF 回写：把原图的完整 EXIF 搬进导出成品
//!
//! - 解码时像素已按 Orientation 转正，回写时 Orientation 必须置 1，
//!   否则看图软件会二次旋转。
//! - 除 Orientation 外逐字节保留（含相机/镜头/曝光/GPS/日期/像素尺寸/
//!   MakerNote/缩略图），像素尺寸保持原图数值。
//! - JPEG：在 SOI 后插入 APP1 "Exif\0\0" 段；PNG：在 IHDR 后插入 eXIf 块。

use std::io::Read;
use std::path::Path;

/// 从图片文件读取 EXIF（返回 TIFF 块，不含 "Exif\0\0" 头）
///
/// 相机 JPEG 的 APP1 总在文件头部，先读前 512KB；找不到再回退读整文件，
/// 避免批量导出时每张图多一次完整 IO/内存拷贝。
pub fn read_exif(path: &Path) -> Option<Vec<u8>> {
    let f = std::fs::File::open(path).ok()?;
    let mut head = Vec::with_capacity(512 * 1024);
    f.take(512 * 1024).read_to_end(&mut head).ok()?;
    let is_jpeg = head.len() >= 2 && head[0] == 0xFF && head[1] == 0xD8;
    let is_png = head.starts_with(b"\x89PNG\r\n\x1a\n");
    if !is_jpeg && !is_png {
        return None;
    }
    if let Some(t) = extract_exif(&head) {
        return Some(t);
    }
    // 文件不足 512KB 时已经整读，确实没有 EXIF
    if head.len() < 512 * 1024 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    extract_exif(&data)
}

/// 从已读入的内存字节读取 EXIF（JPEG / PNG）
pub fn extract_exif(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xD8 {
        exif_from_jpeg(data).map(|s| s.to_vec())
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        exif_from_png(data).map(|s| s.to_vec())
    } else {
        None
    }
}

/// 把 EXIF 写入刚编码好的成品。`fmt` 为 "png" 时写 eXIf 块，其余按 JPEG 处理。
pub fn attach(bytes: Vec<u8>, tiff: &[u8], fmt: &str) -> Vec<u8> {
    attach_with_mode(bytes, tiff, fmt, false)
}

/// 把 EXIF 写入成品，可选剥离 GPS IFD 指针（保留相机/镜头/曝光参数，去除定位隐私）
pub fn attach_with_mode(bytes: Vec<u8>, tiff: &[u8], fmt: &str, strip_gps: bool) -> Vec<u8> {
    if tiff.len() < 8 {
        return bytes;
    }
    let mut tiff = tiff.to_vec();
    fix_orientation(&mut tiff);
    if strip_gps {
        strip_gps_ifd(&mut tiff);
    }
    let mut out = bytes;
    if fmt.eq_ignore_ascii_case("png") {
        insert_png_exif(&mut out, &tiff);
    } else {
        insert_jpeg_exif(&mut out, &tiff);
    }
    out
}

/// 从 IFD0 中移除 GPSInfoIFDPointer (0x8825) 条目，保留其他所有摄影 EXIF
fn strip_gps_ifd(t: &mut [u8]) {
    if t.len() < 8 {
        return;
    }
    let le = match (t[0], t[1]) {
        (b'I', b'I') => true,
        (b'M', b'M') => false,
        _ => return,
    };
    if u16_rd(t, 2, le) != Some(42) {
        return;
    }
    let Some(ifd0) = u32_rd(t, 4, le) else { return };
    let off = ifd0 as usize;
    if off < 8 || off + 2 > t.len() {
        return;
    }
    let n = u16_rd(t, off, le).unwrap_or(0) as usize;
    let mut kept = 0usize;
    for k in 0..n {
        let src = off + 2 + k * 12;
        if src + 12 > t.len() {
            break;
        }
        let tag = u16_rd(t, src, le).unwrap_or(0);
        if tag == 0x8825 {
            continue;
        }
        let dst = off + 2 + kept * 12;
        if dst != src {
            t.copy_within(src..src + 12, dst);
        }
        kept += 1;
    }
    if kept != n {
        // 把 next-IFD 指针往前移到紧随最后一条之后
        let old_next = off + 2 + n * 12;
        let new_next = off + 2 + kept * 12;
        if old_next + 4 <= t.len() && new_next + 4 <= t.len() {
            t.copy_within(old_next..old_next + 4, new_next);
        }
        u16_wr(t, off, kept as u16, le);
    }
}

/// 在 JPEG 里找 APP1 EXIF 段
fn exif_from_jpeg(data: &[u8]) -> Option<&[u8]> {
    let mut i = 2usize;
    while i + 1 < data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let mut m = data[i + 1];
        // 标记前允许填充 0xFF
        while m == 0xFF {
            i += 1;
            if i + 1 >= data.len() {
                return None;
            }
            m = data[i + 1];
        }
        i += 2;
        // 无长度字段的独立标记
        if m == 0x01 || (0xD0..=0xD7).contains(&m) {
            continue;
        }
        // 到 SOS / EOI 仍未找到
        if m == 0xD9 || m == 0xDA {
            return None;
        }
        if i + 2 > data.len() {
            return None;
        }
        let len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if len < 2 || i + len > data.len() {
            return None;
        }
        if m == 0xE1 && len >= 8 && &data[i + 2..i + 8] == b"Exif\0\0" {
            return Some(&data[i + 8..i + len]);
        }
        i += len;
    }
    None
}

/// 在 PNG 里找 eXIf 块
fn exif_from_png(data: &[u8]) -> Option<&[u8]> {
    let mut i = 8usize;
    while i + 8 <= data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let ty = &data[i + 4..i + 8];
        let end = i.checked_add(12 + len)?;
        if end > data.len() {
            return None;
        }
        if ty == b"eXIf" {
            return Some(&data[i + 8..i + 8 + len]);
        }
        i = end;
    }
    None
}

fn insert_jpeg_exif(jpeg: &mut Vec<u8>, tiff: &[u8]) {
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return;
    }
    // 段长 = 长度字段自身 2 + "Exif\0\0" 6 + TIFF
    let seg_len = 8 + tiff.len();
    if seg_len > u16::MAX as usize {
        return;
    }
    let mut seg = Vec::with_capacity(seg_len + 2);
    seg.extend_from_slice(&[0xFF, 0xE1]);
    seg.extend_from_slice(&(seg_len as u16).to_be_bytes());
    seg.extend_from_slice(b"Exif\0\0");
    seg.extend_from_slice(tiff);
    jpeg.splice(2..2, seg);
}

fn insert_png_exif(png: &mut Vec<u8>, tiff: &[u8]) {
    // eXIf 紧跟 IHDR 写入（位于 IDAT 之前，兼容性最好）
    if png.len() < 33 || &png[12..16] != b"IHDR" {
        return;
    }
    let ihdr_len = u32::from_be_bytes([png[8], png[9], png[10], png[11]]) as usize;
    let pos = 8 + 12 + ihdr_len;
    if pos > png.len() {
        return;
    }

    let mut body = Vec::with_capacity(4 + tiff.len());
    body.extend_from_slice(b"eXIf");
    body.extend_from_slice(tiff);

    let mut chunk = Vec::with_capacity(12 + tiff.len());
    chunk.extend_from_slice(&(tiff.len() as u32).to_be_bytes());
    chunk.extend_from_slice(&body);
    chunk.extend_from_slice(&crc32(&body).to_be_bytes());
    png.splice(pos..pos, chunk);
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// 只把 Orientation 置 1（像素已转正）；其余字段（含像素尺寸）原样保留
fn fix_orientation(t: &mut [u8]) {
    if t.len() < 8 {
        return;
    }
    let le = match (t[0], t[1]) {
        (b'I', b'I') => true,
        (b'M', b'M') => false,
        _ => return,
    };
    if u16_rd(t, 2, le) != Some(42) {
        return;
    }
    let Some(ifd0) = u32_rd(t, 4, le) else { return };

    for (tag, ty, cnt, e) in ifd_entries(t, ifd0 as usize, le) {
        if tag == 0x0112 && cnt == 1 {
            match ty {
                3 => u16_wr(t, e + 8, 1, le),
                4 => u32_wr(t, e + 8, 1, le),
                _ => {}
            }
        }
    }
}

/// 读出 IFD 的条目：(tag, type, count, 条目偏移)
fn ifd_entries(t: &[u8], off: usize, le: bool) -> Vec<(u16, u16, u32, usize)> {
    let mut out = Vec::new();
    if off < 8 || off + 2 > t.len() {
        return out;
    }
    let n = u16_rd(t, off, le).unwrap_or(0) as usize;
    for k in 0..n {
        let e = off + 2 + k * 12;
        if e + 12 > t.len() {
            break;
        }
        out.push((
            u16_rd(t, e, le).unwrap_or(0),
            u16_rd(t, e + 2, le).unwrap_or(0),
            u32_rd(t, e + 4, le).unwrap_or(0),
            e,
        ));
    }
    out
}

fn u16_rd(t: &[u8], o: usize, le: bool) -> Option<u16> {
    let b = t.get(o..o + 2)?;
    Some(if le {
        u16::from_le_bytes([b[0], b[1]])
    } else {
        u16::from_be_bytes([b[0], b[1]])
    })
}

fn u32_rd(t: &[u8], o: usize, le: bool) -> Option<u32> {
    let b = t.get(o..o + 4)?;
    Some(if le {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    })
}

fn u16_wr(t: &mut [u8], o: usize, v: u16, le: bool) {
    if let Some(b) = t.get_mut(o..o + 2) {
        b.copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

fn u32_wr(t: &mut [u8], o: usize, v: u32, le: bool) {
    if let Some(b) = t.get_mut(o..o + 4) {
        b.copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 手工构造一个小端 TIFF：IFD0(Make/Model/Orientation/尺寸/ExifIFD/GPSIFD)
    // + ExifIFD(拍摄日期/像素尺寸) + GPSIFD(经纬度)
    const IFD0: usize = 8;
    const EXIF: usize = 98;
    const GPS: usize = 146;
    const DT: usize = 200;
    const LAT: usize = 220;
    const LON: usize = 244;
    const MAKE: usize = 268;

    fn wr16(t: &mut [u8], o: usize, v: u16) {
        t[o..o + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn wr32(t: &mut [u8], o: usize, v: u32) {
        t[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn ent(t: &mut [u8], o: usize, tag: u16, ty: u16, cnt: u32, val: u32) {
        wr16(t, o, tag);
        wr16(t, o + 2, ty);
        wr32(t, o + 4, cnt);
        wr32(t, o + 8, val);
    }
    fn rat(t: &mut [u8], o: usize, n: u32, d: u32) {
        wr32(t, o, n);
        wr32(t, o + 4, d);
    }

    fn sample_tiff() -> Vec<u8> {
        let mut t = vec![0u8; 274];
        t[0..4].copy_from_slice(b"II*\0");
        wr32(&mut t, 4, IFD0 as u32);

        // IFD0：7 条
        wr16(&mut t, IFD0, 7);
        let mut e = IFD0 + 2;
        ent(&mut t, e, 0x0100, 3, 1, 4000); e += 12;
        ent(&mut t, e, 0x0101, 3, 1, 3000); e += 12;
        ent(&mut t, e, 0x010F, 2, 6, MAKE as u32); e += 12;
        // ASCII count ≤ 4 时值内联
        ent(&mut t, e, 0x0110, 2, 3, u32::from_le_bytes([b'Z', b'5', 0, 0])); e += 12;
        ent(&mut t, e, 0x0112, 3, 1, 6); e += 12;
        ent(&mut t, e, 0x8769, 4, 1, EXIF as u32); e += 12;
        ent(&mut t, e, 0x8825, 4, 1, GPS as u32);
        wr32(&mut t, IFD0 + 2 + 7 * 12, 0);

        // Exif IFD：3 条
        wr16(&mut t, EXIF, 3);
        let mut e = EXIF + 2;
        ent(&mut t, e, 0x9003, 2, 20, DT as u32); e += 12;
        ent(&mut t, e, 0xA002, 4, 1, 4000); e += 12;
        ent(&mut t, e, 0xA003, 4, 1, 3000);
        wr32(&mut t, EXIF + 2 + 3 * 12, 0);

        // GPS IFD：4 条
        wr16(&mut t, GPS, 4);
        let mut e = GPS + 2;
        ent(&mut t, e, 0x0001, 2, 2, u32::from_le_bytes([b'N', 0, 0, 0])); e += 12;
        ent(&mut t, e, 0x0002, 5, 3, LAT as u32); e += 12;
        ent(&mut t, e, 0x0003, 2, 2, u32::from_le_bytes([b'E', 0, 0, 0])); e += 12;
        ent(&mut t, e, 0x0004, 5, 3, LON as u32);
        wr32(&mut t, GPS + 2 + 4 * 12, 0);

        t[DT..DT + 20].copy_from_slice(b"2024:05:01 12:34:56\0");
        rat(&mut t, LAT, 28, 1);
        rat(&mut t, LAT + 8, 58, 1);
        rat(&mut t, LAT + 16, 12, 1);
        rat(&mut t, LON, 115, 1);
        rat(&mut t, LON + 8, 50, 1);
        rat(&mut t, LON + 16, 30, 1);
        t[MAKE..MAKE + 6].copy_from_slice(b"NIKON\0");
        t
    }

    fn fake_jpeg() -> Vec<u8> {
        // SOI + APP0(JFIF) + EOI，够插入 APP1 用
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        j.extend_from_slice(b"JFIF\0\x01\x02\0\0\x01\0\x01\0\0");
        j.extend_from_slice(&[0xFF, 0xD9]);
        j
    }

    #[test]
    fn attach_jpeg_keeps_all_fields_and_fixes_orientation() {
        let tiff = sample_tiff();
        let out = attach(fake_jpeg(), &tiff, "jpg");
        assert_eq!(&out[..2], &[0xFF, 0xD8]);
        assert_eq!(&out[2..4], &[0xFF, 0xE1]);

        let raw = exif_from_jpeg(&out).expect("APP1 应存在");
        let exif = exif::Reader::new().read_raw(raw.to_vec()).expect("EXIF 应可解析");

        use exif::{In, Tag};
        let get = |tag: Tag, ifd| {
            exif.get_field(tag, ifd)
                .map(|f| f.value.get_uint(0).unwrap_or(0))
                .unwrap_or(0)
        };
        assert_eq!(get(Tag::Orientation, In::PRIMARY), 1);
        // 像素尺寸保持原图数值，不随成品画布修改
        assert_eq!(get(Tag::ImageWidth, In::PRIMARY), 4000);
        assert_eq!(get(Tag::ImageLength, In::PRIMARY), 3000);
        assert_eq!(get(Tag::PixelXDimension, In::PRIMARY), 4000);
        assert_eq!(get(Tag::PixelYDimension, In::PRIMARY), 3000);
        assert_eq!(exif.get_field(Tag::Make, In::PRIMARY).unwrap().display_value().to_string(), "\"NIKON\"");
        assert_eq!(exif.get_field(Tag::Model, In::PRIMARY).unwrap().display_value().to_string(), "\"Z5\"");
        assert_eq!(
            exif.get_field(Tag::DateTimeOriginal, In::PRIMARY).unwrap().display_value().to_string(),
            "2024-05-01 12:34:56"
        );
        assert!(exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some());
        assert!(exif.get_field(Tag::GPSLongitude, In::PRIMARY).is_some());
    }

    #[test]
    fn fix_orientation_big_endian() {
        // MM 大端：Orientation 故意用 LONG，覆盖两种类型
        let mut t = vec![0u8; 8 + 2 + 3 * 12 + 4];
        t[..4].copy_from_slice(b"MM\0*");
        t[4..8].copy_from_slice(&8u32.to_be_bytes());
        t[8..10].copy_from_slice(&3u16.to_be_bytes());
        let mut e = 10;
        for (tag, ty, val) in [(0x0112u16, 4u16, 6u32), (0x0100, 3, 100), (0x0101, 3, 80)] {
            t[e..e + 2].copy_from_slice(&tag.to_be_bytes());
            t[e + 2..e + 4].copy_from_slice(&ty.to_be_bytes());
            t[e + 4..e + 8].copy_from_slice(&1u32.to_be_bytes());
            if ty == 3 {
                t[e + 8..e + 10].copy_from_slice(&(val as u16).to_be_bytes());
            } else {
                t[e + 8..e + 12].copy_from_slice(&val.to_be_bytes());
            }
            e += 12;
        }
        fix_orientation(&mut t);
        let exif = exif::Reader::new().read_raw(t).unwrap();
        use exif::{In, Tag};
        let get = |tag: Tag| {
            exif.get_field(tag, In::PRIMARY)
                .map(|f| f.value.get_uint(0).unwrap_or(0))
                .unwrap_or(0)
        };
        assert_eq!(get(Tag::Orientation), 1);
        assert_eq!(get(Tag::ImageWidth), 100);
        assert_eq!(get(Tag::ImageLength), 80);
    }

    #[test]
    fn attach_png_writes_exif_chunk() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let mut png = Vec::new();
        {
            use image::ImageEncoder;
            let enc = image::codecs::png::PngEncoder::new(&mut png);
            enc.write_image(&[0u8, 0, 0], 1, 1, image::ExtendedColorType::Rgb8).unwrap();
        }
        let before = png.len();
        let out = attach(png, &sample_tiff(), "png");
        assert!(out.len() > before);
        let raw = exif_from_png(&out).expect("eXIf 块应存在");
        let exif = exif::Reader::new().read_raw(raw.to_vec()).unwrap();
        use exif::{In, Tag};
        assert_eq!(exif.get_field(Tag::Orientation, In::PRIMARY).unwrap().value.get_uint(0), Some(1));
        assert_eq!(exif.get_field(Tag::PixelXDimension, In::PRIMARY).unwrap().value.get_uint(0), Some(4000));
    }

    #[test]
    fn extract_from_original_jpeg_roundtrip() {
        let tiff = sample_tiff();
        let jpeg = attach(fake_jpeg(), &tiff, "jpg");
        let got = extract_exif(&jpeg).expect("应能提取");
        let mut expect = tiff;
        fix_orientation(&mut expect);
        assert_eq!(got, expect, "除方向置 1 外 TIFF 应逐字节一致");
    }
}
