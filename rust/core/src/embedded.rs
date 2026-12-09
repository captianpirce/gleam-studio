//! 编译期内嵌的素材：让 exe 在没有 assets 目录时也能画出品牌标识与模板占位图

/// (文件名, 字节)；文件名与 assets/logo_png 下保持一致
pub static LOGOS: &[(&str, &[u8])] = &[
    ("canon-b.png", include_bytes!("../../../assets/logo_png/canon-b.png")),
    ("canon-badge.png", include_bytes!("../../../assets/logo_png/canon-badge.png")),
    ("canon-w.png", include_bytes!("../../../assets/logo_png/canon-w.png")),
    ("dji-b.png", include_bytes!("../../../assets/logo_png/dji-b.png")),
    ("dji-badge.png", include_bytes!("../../../assets/logo_png/dji-badge.png")),
    ("dji-w.png", include_bytes!("../../../assets/logo_png/dji-w.png")),
    ("fujifilm-b.png", include_bytes!("../../../assets/logo_png/fujifilm-b.png")),
    ("fujifilm-badge.png", include_bytes!("../../../assets/logo_png/fujifilm-badge.png")),
    ("fujifilm-w.png", include_bytes!("../../../assets/logo_png/fujifilm-w.png")),
    ("hasselblad-b.png", include_bytes!("../../../assets/logo_png/hasselblad-b.png")),
    ("hasselblad-badge.png", include_bytes!("../../../assets/logo_png/hasselblad-badge.png")),
    ("hasselblad-w.png", include_bytes!("../../../assets/logo_png/hasselblad-w.png")),
    ("leica-b.png", include_bytes!("../../../assets/logo_png/leica-b.png")),
    ("leica-badge.png", include_bytes!("../../../assets/logo_png/leica-badge.png")),
    ("leica-w.png", include_bytes!("../../../assets/logo_png/leica-w.png")),
    ("nikon-b.png", include_bytes!("../../../assets/logo_png/nikon-b.png")),
    ("nikon-badge.png", include_bytes!("../../../assets/logo_png/nikon-badge.png")),
    ("nikon-w.png", include_bytes!("../../../assets/logo_png/nikon-w.png")),
    ("olympus-b.png", include_bytes!("../../../assets/logo_png/olympus-b.png")),
    ("olympus-badge.png", include_bytes!("../../../assets/logo_png/olympus-badge.png")),
    ("olympus-w.png", include_bytes!("../../../assets/logo_png/olympus-w.png")),
    ("panasonic-b.png", include_bytes!("../../../assets/logo_png/panasonic-b.png")),
    ("panasonic-badge.png", include_bytes!("../../../assets/logo_png/panasonic-badge.png")),
    ("panasonic-w.png", include_bytes!("../../../assets/logo_png/panasonic-w.png")),
    ("pentax-b.png", include_bytes!("../../../assets/logo_png/pentax-b.png")),
    ("pentax-badge.png", include_bytes!("../../../assets/logo_png/pentax-badge.png")),
    ("pentax-w.png", include_bytes!("../../../assets/logo_png/pentax-w.png")),
    ("ricoh-b.png", include_bytes!("../../../assets/logo_png/ricoh-b.png")),
    ("ricoh-badge.png", include_bytes!("../../../assets/logo_png/ricoh-badge.png")),
    ("ricoh-w.png", include_bytes!("../../../assets/logo_png/ricoh-w.png")),
    ("sigma-b.png", include_bytes!("../../../assets/logo_png/sigma-b.png")),
    ("sigma-badge.png", include_bytes!("../../../assets/logo_png/sigma-badge.png")),
    ("sigma-w.png", include_bytes!("../../../assets/logo_png/sigma-w.png")),
    ("songdian-b.png", include_bytes!("../../../assets/logo_png/songdian-b.png")),
    ("songdian-badge.png", include_bytes!("../../../assets/logo_png/songdian-badge.png")),
    ("songdian-w.png", include_bytes!("../../../assets/logo_png/songdian-w.png")),
    ("sony-b.png", include_bytes!("../../../assets/logo_png/sony-b.png")),
    ("sony-badge.png", include_bytes!("../../../assets/logo_png/sony-badge.png")),
    ("sony-w.png", include_bytes!("../../../assets/logo_png/sony-w.png")),
    ("xiaomi-official.png", include_bytes!("../../../assets/logo_png/xiaomi-official.png")),
];

/// 模板卡片的占位样片
pub static SAMPLE: &[u8] = include_bytes!("../../../assets/sample.jpg");

/// 按文件名取内嵌 logo
pub fn logo(name: &str) -> Option<&'static [u8]> {
    LOGOS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}
