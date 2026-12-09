//! 拾光室 渲染核（库）：EXIF + 模板 + 四种版式
pub mod collage;
pub mod develop;
pub mod icc;
pub mod raw;
pub mod embed;
pub mod embedded;
pub mod exif_write;
pub mod meta;
pub mod render;

use exif::{In, Tag};

/// 读 EXIF Orientation（1–8，缺省 1）。竖拍照片的像素通常是横的，必须靠它转正。
pub fn exif_orientation(path: &str) -> u32 {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return 1,
    };
    let mut buf = std::io::BufReader::new(file);
    let exif = match exif::Reader::new().read_from_container(&mut buf) {
        Ok(e) => e,
        Err(_) => return 1,
    };
    exif.get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1)
}
