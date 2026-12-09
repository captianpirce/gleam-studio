//! EXIF 读取：机型 / 镜头 / 参数 / 作者 / 日期 / GPS

use std::fs::File;

use exif::{In, Tag};

#[derive(Default, Debug, Clone)]
pub struct Meta {
    pub make: String,
    pub model: String,
    pub lens: String,
    pub focal: String,
    pub aperture: String,
    pub shutter: String,
    pub iso: String,
    pub artist: String,
    pub date: String,
    pub gps: String,
    /// 手动覆写：None 表示沿用 EXIF（UI 层「文字覆写」写入）
    pub ov_model: Option<String>,
    pub ov_params: Option<String>,
    pub ov_artist: Option<String>,
    pub ov_gps: Option<String>,
}

impl Meta {
    /// 去掉机型里的品牌词：NIKON Z5_2 → Z5 II
    /// 覆写后的机型原文（未做品牌前缀剥离）
    pub fn model_raw(&self) -> &str {
        self.ov_model.as_deref().unwrap_or(&self.model)
    }

    /// 覆写后的作者
    pub fn author_text(&self) -> &str {
        self.ov_artist.as_deref().unwrap_or(&self.artist)
    }

    /// 覆写后的位置
    pub fn gps_text(&self) -> &str {
        self.ov_gps.as_deref().unwrap_or(&self.gps)
    }

    pub fn model_short(&self) -> String {
        // 手动填的机型原样显示，不再剥品牌前缀
        if let Some(s) = &self.ov_model {
            return s.clone();
        }
        let pretty = self.pretty_model();
        let up = pretty.to_uppercase();
        for w in [
            "NIKON", "SONY", "CANON", "FUJIFILM", "LEICA", "PANASONIC", "LUMIX",
            "OLYMPUS", "OM SYSTEM", "HASSELBLAD", "PENTAX", "RICOH", "SIGMA",
            "XIAOMI", "DJI", "APPLE", "VIVO", "OPPO", "HUAWEI", "HONOR", "SAMSUNG",
        ] {
            if up.starts_with(w) {
                // to_uppercase 可能改变字节长度（如 ß→SS），切片必须容错
                let rest = pretty.get(w.len()..)
                    .unwrap_or("")
                    .trim_start_matches([' ', '-', '_']);
                if !rest.is_empty() {
                    return rest.to_string();
                }
            }
        }
        pretty
    }

    pub fn pretty_model(&self) -> String {
        if let Some(s) = &self.ov_model {
            return s.clone();
        }
        let mut s = self.model.replace('_', " ");
        for (a, b) in [
            (" Z5 2", " Z5 II"), (" Z6 2", " Z6 II"), (" Z6 3", " Z6 III"),
            (" Z7 2", " Z7 II"), (" Z7 3", " Z7 III"),
        ] {
            s = s.replace(a, b);
        }
        s.trim().to_string()
    }

    /// 参数行：75mm f/2.8 1/200s ISO 100
    pub fn params(&self) -> String {
        if let Some(s) = &self.ov_params {
            return s.clone();
        }
        let mut out: Vec<String> = Vec::new();
        for p in [&self.focal, &self.aperture, &self.shutter] {
            if !p.is_empty() {
                out.push(p.clone());
            }
        }
        if !self.iso.is_empty() {
            out.push(format!("ISO {}", self.iso));
        }
        out.join("  ")
    }
}

fn by_tag(exif: &exif::Exif, tag: Tag) -> Option<&exif::Field> {
    exif.fields().find(|f| f.tag == tag)
}

fn by_num(exif: &exif::Exif, num: u16) -> Option<&exif::Field> {
    // 注意：GPS 子 IFD 的 tag 号与 TIFF 主 IFD 撞车（例如 0x0001/0x0003 两边都有），
    // 所以数值字段要排除 GPS 上下文，否则会把 GPS 纬度当曝光时间。
    // 但 Exif 子 IFD 不能一起排除：光圈(FNumber)、快门(ExposureTime)、ISO、
    // 焦距(FocalLength)、镜头型号(LensModel) 全都只存在于 Context::Exif 里，
    // 只认 Context::Tiff 会让整条参数行变空。
    exif.fields()
        .find(|f| f.tag.number() == num && f.tag.context() != exif::Context::Gps)
}

fn s_of_field(f: &exif::Field) -> String {
    // 注意：display_value() 对多值 Ascii 会用 ", " 连接（EXIF 的 0 填充会被切成多条），
    // 直接用它会出现 `TAMRON ... A063Z" ,, ,, ,,` 这种尾巴。这里只取第一条并去掉 NUL。
    match &f.value {
        exif::Value::Ascii(v) => v
            .first()
            .map(|b| {
                String::from_utf8_lossy(b)
                    .trim_end_matches('\0')
                    .trim()
                    .to_string()
            })
            .unwrap_or_default(),
        _ => f
            .display_value()
            .to_string()
            .trim_matches('"')
            .trim()
            .to_string(),
    }
}

fn s_of(exif: &exif::Exif, num: u16) -> String {
    by_num(exif, num).map(s_of_field).unwrap_or_default()
}

fn num_of(exif: &exif::Exif, num: u16) -> Option<f64> {
    match by_num(exif, num).map(|f| &f.value) {
        Some(exif::Value::Rational(v)) => v.first().map(|r| r.to_f64()),
        Some(exif::Value::SRational(v)) => v.first().map(|r| r.to_f64()),
        Some(exif::Value::Double(v)) => v.first().copied(),
        Some(exif::Value::Float(v)) => v.first().map(|x| *x as f64),
        Some(exif::Value::Short(v)) => v.first().map(|x| *x as f64),
        Some(exif::Value::Long(v)) => v.first().map(|x| *x as f64),
        _ => None,
    }
}

fn dms_of(f: &exif::Field) -> Option<f64> {
    if let exif::Value::Rational(v) = &f.value {
        if v.len() >= 3 {
            return Some(v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0);
        }
    }
    None
}

fn gps_of(exif: &exif::Exif) -> String {
    let lat = by_tag(exif, Tag::GPSLatitude).and_then(dms_of);
    let lon = by_tag(exif, Tag::GPSLongitude).and_then(dms_of);
    let (lat, lon) = match (lat, lon) {
        (Some(a), Some(b)) => (a, b),
        _ => return String::new(),
    };
    let lat_ref = by_tag(exif, Tag::GPSLatitudeRef).map(s_of_field).unwrap_or_default();
    let lon_ref = by_tag(exif, Tag::GPSLongitudeRef).map(s_of_field).unwrap_or_default();
    let ns = if lat_ref.starts_with('S') { "S" } else { "N" };
    let ew = if lon_ref.starts_with('W') { "W" } else { "E" };
    format!("{:.4}°{} {:.4}°{}", lat.abs(), ns, lon.abs(), ew)
}

pub fn read(path: &str) -> Meta {
    let mut m = Meta::default();
    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return m,
    };
    let mut buf = std::io::BufReader::new(file);
    let exif = match exif::Reader::new().read_from_container(&mut buf) {
        Ok(e) => e,
        Err(_) => return m,
    };

    const MAKE: u16 = 0x010F;
    const MODEL: u16 = 0x0110;
    const ARTIST: u16 = 0x013B;
    const DATETIME: u16 = 0x0132;
    const DATETIME_ORIG: u16 = 0x9003;
    const LENS_MODEL: u16 = 0xA434;
    const F_NUMBER: u16 = 0x829D;
    const EXPOSURE: u16 = 0x829A;
    const FOCAL: u16 = 0x920A;
    const ISO_MAIN: u16 = 0x8827;
    const ISO_ALT: u16 = 0x8833;

    m.make = s_of(&exif, MAKE);
    m.model = s_of(&exif, MODEL);
    m.lens = s_of(&exif, LENS_MODEL);
    m.artist = s_of(&exif, ARTIST);

    let raw_date = {
        let d = s_of(&exif, DATETIME_ORIG);
        if d.is_empty() { s_of(&exif, DATETIME) } else { d }
    };
    // 用 get 而非 [..10]：EXIF 里可能塞了非 UTF-8 边界或损坏日期
    m.date = match raw_date.get(..10) {
        Some(d) => d.replace(':', "."),
        None => raw_date,
    };

    if let Some(v) = num_of(&exif, F_NUMBER) {
        m.aperture = format!("f/{:.1}", v);
    }
    if let Some(v) = num_of(&exif, EXPOSURE) {
        m.shutter = if v >= 1.0 {
            // 长曝光：整数秒写 `2s`，非整数（1.3 / 2.5 / 8.0 之外的）保留一位小数
            if (v - v.round()).abs() >= 0.05 {
                format!("{:.1}s", v)
            } else {
                format!("{:.0}s", v)
            }
        } else if v > 0.0 {
            format!("1/{:.0}s", (1.0 / v).round())
        } else {
            String::new()
        };
    }
    if let Some(v) = num_of(&exif, FOCAL) {
        m.focal = format!("{:.0}mm", v);
    }
    let iso = s_of(&exif, ISO_MAIN);
    m.iso = if iso.is_empty() { s_of(&exif, ISO_ALT) } else { iso };

    m.gps = gps_of(&exif);
    let _ = In::PRIMARY;
    m
}
