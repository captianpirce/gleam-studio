//! 成品图尾部索引：两种可恢复模式
//!
//! `kind:"full"` —— 附原图原始字节（字节级无损，体积 +100%）
//! `kind:"crop"` —— 只记裁切参数（约 100 字节，裁掉边框拿回原图，PSNR ≈ 61 dB）
//!
//! 尾部布局（从后往前读）：
//! ```text
//! [成品 JPEG][可选：原图字节][JSON 索引][JSON 长度 u32 LE][魔数 "YKFR1"]
//! ```

use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 5] = b"YKFR1";

/// 裁切索引
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CropIndex {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tpl: String,
    #[serde(default)]
    pub pad: u32,
    #[serde(default)]
    pub bar: u32,
    #[serde(default)]
    pub ox: u32,
    #[serde(default)]
    pub oy: u32,
    #[serde(default)]
    pub ow: u32,
    #[serde(default)]
    pub oh: u32,
    #[serde(default)]
    pub cw: u32,
    #[serde(default)]
    pub ch: u32,
}

/// 内嵌原图模式的尾部索引
#[derive(Serialize, Deserialize)]
struct FullTail {
    v: u32,
    kind: String,
    tpl: String,
    ext: String,
    len: usize,
}

/// 裁切模式的尾部索引
#[derive(Serialize, Deserialize)]
struct CropTail {
    v: u32,
    kind: String,
    #[serde(flatten)]
    idx: CropIndex,
}

pub struct Restored {
    pub original: Vec<u8>,
    pub tpl: String,
    pub ext: String,
}

/// 把 JSON 索引挂到 JPEG 尾部（payload 可选，附在 JSON 之前）
fn write_tail(jpeg: &[u8], payload: &[u8], json: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(jpeg.len() + payload.len() + json.len() + 16);
    out.extend_from_slice(jpeg);
    out.extend_from_slice(payload);
    out.extend_from_slice(json.as_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(MAGIC);
    out
}

/// 内嵌原图模式
pub fn embed(framed_jpeg: &[u8], original: &[u8], tpl: &str, ext: &str) -> Vec<u8> {
    let json = serde_json::to_string(&FullTail {
        v: 1,
        kind: "full".into(),
        tpl: tpl.to_string(),
        ext: ext.trim_start_matches('.').to_string(),
        len: original.len(),
    })
    .unwrap_or_else(|_| r#"{"v":1,"kind":"full"}"#.to_string());
    write_tail(framed_jpeg, original, &json)
}

/// 裁切索引模式（只写参数，不存原图）
pub fn write_crop(framed_jpeg: &[u8], idx: &CropIndex) -> Vec<u8> {
    let json = serde_json::to_string(&CropTail {
        v: 1,
        kind: "crop".into(),
        idx: idx.clone(),
    })
    .unwrap_or_else(|_| r#"{"v":1,"kind":"crop"}"#.to_string());
    write_tail(framed_jpeg, &[], &json)
}

pub fn has_original(data: &[u8]) -> bool {
    data.len() > 9 && &data[data.len() - 5..] == MAGIC
}

/// 取出 JSON 索引与其前面的数据
fn split_tail(data: &[u8]) -> Option<(String, usize)> {
    if !has_original(data) {
        return None;
    }
    let n = data.len();
    let jlen = u32::from_le_bytes([data[n - 9], data[n - 8], data[n - 7], data[n - 6]]) as usize;
    if jlen == 0 || jlen > n - 9 {
        return None;
    }
    let jstart = n - 9 - jlen;
    let json = std::str::from_utf8(&data[jstart..n - 9]).ok()?.to_string();
    Some((json, jstart))
}

/// 内嵌原图模式：取出原图（逐字节）
pub fn restore(data: &[u8]) -> Option<Restored> {
    let (json, jstart) = split_tail(data)?;
    let tail: FullTail = serde_json::from_str(&json).ok()?;
    if tail.kind != "full" {
        return None;
    }
    let ostart = jstart.checked_sub(tail.len)?;
    Some(Restored {
        original: data[ostart..jstart].to_vec(),
        tpl: tail.tpl,
        ext: if tail.ext.is_empty() { "jpg".to_string() } else { tail.ext },
    })
}

/// 裁切索引模式：读参数
/// 返回 (索引, 纯 JPEG 部分的字节数)
pub fn read_crop(data: &[u8]) -> Option<(CropIndex, usize)> {
    let (json, jstart) = split_tail(data)?;
    let tail: CropTail = serde_json::from_str(&json).ok()?;
    if tail.kind != "crop" {
        return None;
    }
    Some((tail.idx, jstart))
}

/// 按索引裁出原图区域
pub fn crop_original(img: &image::RgbImage, idx: &CropIndex) -> image::RgbImage {
    let x = idx.ox.min(img.width().saturating_sub(1));
    let y = idx.oy.min(img.height().saturating_sub(1));
    let w = idx.ow.min(img.width().saturating_sub(x)).max(1);
    let h = idx.oh.min(img.height().saturating_sub(y)).max(1);
    image::imageops::crop_imm(img, x, y, w, h).to_image()
}
