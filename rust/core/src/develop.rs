//! 专业修图引擎（Develop）：非破坏性 `EditRecipe` + `f32` 线性光并行调色 + 10 套胶片预设 + RGB 直方图。
//!
//! 全链路基于 Rayon 行并行与 LUT 查找表加速：1280px 预览渲染通常 < 15ms，保证拖动滑块绝对流畅。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::RgbImage;
#[cfg(test)]
use image::Rgb;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// 非破坏性修图配方（可保存为照片同级 `.gs.json` 留底，绝不修改原图/NEF；兼容读取旧版 `.yk.json`）
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditRecipe {
    /// 曝光补偿（EV，-3.0..=3.0）
    #[serde(default)]
    pub exposure: f32,
    /// 对比度（-100..=100）
    #[serde(default)]
    pub contrast: f32,
    /// 高光（-100..=100）
    #[serde(default)]
    pub highlights: f32,
    /// 阴影（-100..=100）
    #[serde(default)]
    pub shadows: f32,
    /// 白场（-100..=100）
    #[serde(default)]
    pub whites: f32,
    /// 黑场（-100..=100）
    #[serde(default)]
    pub blacks: f32,
    /// 色温（-100 冷蓝 ..= 100 暖黄）
    #[serde(default)]
    pub temp: f32,
    /// 色调（-100 偏绿 ..= 100 偏洋红）
    #[serde(default)]
    pub tint: f32,
    /// 自然饱和度（保护肤色与已高饱和区域，-100..=100）
    #[serde(default)]
    pub vibrance: f32,
    /// 全局饱和度（-100..=100）
    #[serde(default)]
    pub saturation: f32,
    /// 清晰度 / 微反差（-100..=100）
    #[serde(default)]
    pub clarity: f32,
    /// 色彩降噪（YCbCr 色度边缘保护滤波，0..=100）
    #[serde(default)]
    pub denoise_color: f32,
    /// 亮度降噪（边缘保护双边滤波，0..=100）
    #[serde(default)]
    pub denoise_luma: f32,
    /// 锐化（0..=100）
    #[serde(default)]
    pub sharpen: f32,
    /// 暗角（-100 压暗四角 ..= 100 提亮四角）
    #[serde(default)]
    pub vignette: f32,
    /// 胶片颗粒（0..=100）
    #[serde(default)]
    pub grain: f32,
    /// 胶片褪色 / 抬黑点（0..=100）
    #[serde(default)]
    pub fade: f32,
    /// 阴影色偏（电影青橙/富士负片风格，-100 青绿 ..= 100 暖褐）
    #[serde(default)]
    pub shadow_tint: f32,
    /// 是否转为黑白
    #[serde(default)]
    pub bw: bool,
    /// 非破坏性归一化裁剪框 [x, y, w, h]（0.0..1.0，默认整图 [0, 0, 1, 1]）
    #[serde(default = "def_crop")]
    pub crop: [f32; 4],
    /// 顺时针 90° 旋转步进（0..=3）
    #[serde(default)]
    pub rot90: u8,
    /// 水平镜像翻转
    #[serde(default)]
    pub flip_h: bool,
    /// 垂直翻转
    #[serde(default)]
    pub flip_v: bool,
}

fn def_crop() -> [f32; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

impl Default for EditRecipe {
    fn default() -> Self {
        EditRecipe {
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            temp: 0.0,
            tint: 0.0,
            vibrance: 0.0,
            saturation: 0.0,
            clarity: 0.0,
            denoise_color: 0.0,
            denoise_luma: 0.0,
            sharpen: 0.0,
            vignette: 0.0,
            grain: 0.0,
            fade: 0.0,
            shadow_tint: 0.0,
            bw: false,
            crop: def_crop(),
            rot90: 0,
            flip_h: false,
            flip_v: false,
        }
    }
}

impl EditRecipe {
    pub fn is_identity(&self) -> bool {
        *self == EditRecipe::default()
    }

    pub fn has_crop(&self) -> bool {
        self.crop[0] > 0.001
            || self.crop[1] > 0.001
            || self.crop[2] < 0.999
            || self.crop[3] < 0.999
    }

    pub fn reset_crop(&mut self) {
        self.crop = def_crop();
        self.rot90 = 0;
        self.flip_h = false;
        self.flip_v = false;
    }
}

/// 仅应用旋转与翻转（裁剪编辑态需要看到旋转后的完整画面以便拉框）
pub fn apply_orient(src: &RgbImage, r: &EditRecipe) -> RgbImage {
    let mut img = match r.rot90 % 4 {
        1 => image::imageops::rotate90(src),
        2 => image::imageops::rotate180(src),
        3 => image::imageops::rotate270(src),
        _ => src.clone(),
    };
    if r.flip_h {
        image::imageops::flip_horizontal_in_place(&mut img);
    }
    if r.flip_v {
        image::imageops::flip_vertical_in_place(&mut img);
    }
    img
}

/// 按归一化裁剪框裁出子图
pub fn apply_crop_only(src: &RgbImage, crop: [f32; 4]) -> RgbImage {
    let (w, h) = (src.width(), src.height());
    if w < 2 || h < 2 {
        return src.clone();
    }
    let x = (crop[0].clamp(0.0, 0.98) * w as f32).round() as u32;
    let y = (crop[1].clamp(0.0, 0.98) * h as f32).round() as u32;
    let cw = (crop[2].clamp(0.02, 1.0) * w as f32).round().max(1.0) as u32;
    let ch = (crop[3].clamp(0.02, 1.0) * h as f32).round().max(1.0) as u32;
    let x = x.min(w.saturating_sub(1));
    let y = y.min(h.saturating_sub(1));
    let cw = cw.min(w.saturating_sub(x)).max(1);
    let ch = ch.min(h.saturating_sub(y)).max(1);
    if x == 0 && y == 0 && cw == w && ch == h {
        return src.clone();
    }
    image::imageops::crop_imm(src, x, y, cw, ch).to_image()
}

/// 非破坏性留底配方文件路径（`<photo>.gs.json`，拾光室 · Gleam Studio）
pub fn sidecar_path(photo: &Path) -> PathBuf {
    let mut os = photo.as_os_str().to_os_string();
    os.push(".gs.json");
    PathBuf::from(os)
}

/// 兼容读取旧版 `<photo>.yk.json` 留底配方
fn legacy_sidecar_path(photo: &Path) -> PathBuf {
    let mut os = photo.as_os_str().to_os_string();
    os.push(".yk.json");
    PathBuf::from(os)
}

pub fn load_sidecar(photo: &Path) -> Option<EditRecipe> {
    if let Ok(txt) = std::fs::read_to_string(sidecar_path(photo)) {
        if let Ok(rec) = serde_json::from_str(&txt) {
            return Some(rec);
        }
    }
    let txt = std::fs::read_to_string(legacy_sidecar_path(photo)).ok()?;
    serde_json::from_str(&txt).ok()
}

pub fn save_sidecar(photo: &Path, recipe: &EditRecipe) -> Result<(), String> {
    let dst = sidecar_path(photo);
    let txt = serde_json::to_string_pretty(recipe).map_err(|e| e.to_string())?;
    let tmp = dst.with_extension("json.tmp");
    let bak = dst.with_extension("json.bak");
    std::fs::write(&tmp, txt).map_err(|e| e.to_string())?;
    if dst.exists() {
        let _ = std::fs::copy(&dst, &bak);
        let _ = std::fs::remove_file(&dst);
    }
    if let Err(e) = std::fs::rename(&tmp, &dst) {
        let _ = std::fs::remove_file(&tmp);
        if bak.exists() {
            let _ = std::fs::copy(&bak, &dst);
        }
        return Err(e.to_string());
    }
    Ok(())
}

/// 10 套摄影级内置修图预设
pub fn builtin_presets() -> Vec<(&'static str, &'static str, EditRecipe)> {
    vec![
        ("原图", "全部参数归零", EditRecipe::default()),
        (
            "尼康清透",
            "通透自然，高光保护 + 轻度自然饱和与锐化",
            EditRecipe {
                exposure: 0.15,
                contrast: 8.0,
                highlights: -18.0,
                shadows: 14.0,
                vibrance: 16.0,
                clarity: 10.0,
                sharpen: 18.0,
                ..Default::default()
            },
        ),
        (
            "富士负片 NC",
            "微青绿阴影 + 暖高光 + 胶片褪色与细腻颗粒",
            EditRecipe {
                exposure: 0.10,
                contrast: 16.0,
                highlights: -22.0,
                shadows: -8.0,
                temp: 8.0,
                tint: -6.0,
                saturation: -12.0,
                vibrance: 10.0,
                fade: 14.0,
                grain: 14.0,
                shadow_tint: -24.0,
                ..Default::default()
            },
        ),
        (
            "富士正片 CC",
            "低饱和高级灰调，街拍与建筑质感",
            EditRecipe {
                contrast: 14.0,
                highlights: -16.0,
                shadows: 6.0,
                temp: -6.0,
                saturation: -20.0,
                clarity: 14.0,
                fade: 8.0,
                shadow_tint: -12.0,
                ..Default::default()
            },
        ),
        (
            "柯达 Portra",
            "柔美暖调人像，保护高光与肤色过渡",
            EditRecipe {
                exposure: 0.22,
                contrast: -6.0,
                highlights: -26.0,
                shadows: 20.0,
                temp: 14.0,
                tint: 4.0,
                vibrance: 12.0,
                saturation: -6.0,
                fade: 10.0,
                grain: 10.0,
                ..Default::default()
            },
        ),
        (
            "日系空气感",
            "清透高调 + 微青冷色调 + 低反差",
            EditRecipe {
                exposure: 0.40,
                contrast: -14.0,
                highlights: -20.0,
                shadows: 28.0,
                temp: -12.0,
                tint: -4.0,
                saturation: -10.0,
                fade: 12.0,
                ..Default::default()
            },
        ),
        (
            "电影青橙",
            "暗部冷青、高光暖橙，戏剧映画感",
            EditRecipe {
                contrast: 20.0,
                highlights: -18.0,
                shadows: 10.0,
                temp: 12.0,
                vibrance: 18.0,
                clarity: 16.0,
                vignette: -22.0,
                shadow_tint: -34.0,
                ..Default::default()
            },
        ),
        (
            "暗调街拍",
            "压暗高反差 + 强微反差 + 深邃暗角",
            EditRecipe {
                exposure: -0.35,
                contrast: 26.0,
                highlights: -25.0,
                shadows: -18.0,
                blacks: -16.0,
                saturation: -14.0,
                clarity: 24.0,
                sharpen: 22.0,
                vignette: -32.0,
                ..Default::default()
            },
        ),
        (
            "落日余晖",
            "温暖金色光影，强化夕阳氛围",
            EditRecipe {
                exposure: 0.12,
                contrast: 10.0,
                highlights: -24.0,
                shadows: 16.0,
                temp: 26.0,
                tint: 8.0,
                vibrance: 22.0,
                vignette: -14.0,
                ..Default::default()
            },
        ),
        (
            "徕卡黑白",
            "硬朗高反差经典单色 + 暗角与胶片颗粒",
            EditRecipe {
                exposure: 0.05,
                contrast: 32.0,
                highlights: -14.0,
                shadows: -12.0,
                whites: 14.0,
                blacks: -14.0,
                clarity: 22.0,
                vignette: -24.0,
                grain: 18.0,
                bw: true,
                ..Default::default()
            },
        ),
    ]
}

// ---------------------------------------------------------------- 快速 sRGB <-> Linear LUT

fn srgb_to_lin_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for i in 0..256 {
            let v = i as f32 / 255.0;
            t[i] = if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            };
        }
        t
    })
}

fn lin_to_srgb_lut() -> &'static [u8; 4096] {
    static LUT: OnceLock<[u8; 4096]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 4096];
        for i in 0..4096 {
            let v = i as f32 / 4095.0;
            let s = if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            t[i] = (s * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        t
    })
}

#[inline]
fn to_u8_srgb(lin: f32, lut: &[u8; 4096]) -> u8 {
    let idx = (lin.clamp(0.0, 1.0) * 4095.0).round() as usize;
    lut[idx.min(4095)]
}

#[inline]
fn hash_noise(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    ((h & 0xFFFF) as f32 / 32767.5) - 1.0
}

/// 完整修图渲染（旋转/翻转 → 裁剪 → f32 线性光调色 → 局部清晰度 → 锐化）
pub fn apply_develop(src: &RgbImage, r: &EditRecipe) -> RgbImage {
    let oriented = apply_orient(src, r);
    let cropped = apply_crop_only(&oriented, r.crop);
    apply_develop_color(&cropped, r)
}

/// 裁剪编辑态预览渲染（应用旋转/翻转与调色，但不裁掉外圈以便用户拖动裁剪框）
pub fn apply_develop_uncropped(src: &RgbImage, r: &EditRecipe) -> RgbImage {
    let oriented = apply_orient(src, r);
    apply_develop_color(&oriented, r)
}

fn apply_develop_color(src: &RgbImage, r: &EditRecipe) -> RgbImage {
    let mut color_only = r.clone();
    color_only.reset_crop();
    if color_only.is_identity() {
        return src.clone();
    }
    let (w, h) = (src.width(), src.height());
    let s2l = srgb_to_lin_lut();
    let l2s = lin_to_srgb_lut();

    let exp_mul = 2.0f32.powf(r.exposure.clamp(-3.0, 3.0));
    let wb_r = 1.0 + r.temp * 0.0032 + r.tint * 0.0014;
    let wb_g = 1.0 - r.tint * 0.0024;
    let wb_b = 1.0 - r.temp * 0.0032 + r.tint * 0.0014;
    let hl = r.highlights / 100.0;
    let sh = r.shadows / 100.0;
    let wh = r.whites / 100.0;
    let bl = r.blacks / 100.0;
    let con = 1.0 + r.contrast / 115.0;
    let sat = 1.0 + r.saturation / 100.0;
    let vib = r.vibrance / 100.0;
    let vig = r.vignette / 100.0;
    let grain_amt = (r.grain / 100.0) * 0.065;
    let fade_floor = (r.fade / 100.0) * 0.055;
    let st = r.shadow_tint / 100.0;
    let clar = r.clarity / 100.0;

    let mut out = vec![0u8; (w as usize) * (h as usize) * 3];
    let raw = src.as_raw();
    let row_bytes = (w as usize) * 3;
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;

    out.par_chunks_mut(row_bytes).enumerate().for_each(|(y, dst_row)| {
        let src_row = &raw[y * row_bytes..(y + 1) * row_bytes];
        let ny = (y as f32 * inv_h - 0.5) * 2.0;
        for x in 0..w as usize {
            let p = x * 3;
            let mut cr = s2l[src_row[p] as usize] * exp_mul * wb_r;
            let mut cg = s2l[src_row[p + 1] as usize] * exp_mul * wb_g;
            let mut cb = s2l[src_row[p + 2] as usize] * exp_mul * wb_b;

            // 亮度（线性空间）
            let lum = (0.2126 * cr + 0.7152 * cg + 0.0722 * cb).clamp(0.0, 2.0);
            // 高光 / 阴影 / 白场 / 黑场平滑权重
            let hl_mask = ((lum - 0.35) / 0.65).clamp(0.0, 1.0);
            let sh_mask = (1.0 - (lum / 0.45).clamp(0.0, 1.0)).powi(2);
            let tone_gain = 1.0
                + hl * hl_mask * 0.55
                + sh * sh_mask * 0.95
                + wh * hl_mask * hl_mask * 0.35
                + bl * sh_mask * 0.35;
            let tone_gain = tone_gain.max(0.05);
            cr *= tone_gain;
            cg *= tone_gain;
            cb *= tone_gain;

            // 阴影色偏（青绿/暖褐）
            if st.abs() > 0.001 {
                let sm = sh_mask * st * 0.04;
                cr += sm;
                cg -= sm * 0.25;
                cb -= sm;
            }

            // 对比度（中灰枢轴 0.18；清晰度在下方独立走真正局部反差管线）
            let eff_con = con.max(0.2);
            if (eff_con - 1.0).abs() > 0.001 {
                let pivot = 0.18f32;
                cr = ((cr - pivot) * eff_con + pivot).max(0.0);
                cg = ((cg - pivot) * eff_con + pivot).max(0.0);
                cb = ((cb - pivot) * eff_con + pivot).max(0.0);
            }

            // 柔和滚降防止高光硬裁切
            let roll = |v: f32| if v > 0.85 { 0.85 + (v - 0.85) / (1.0 + (v - 0.85) * 2.2) } else { v };
            cr = roll(cr);
            cg = roll(cg);
            cb = roll(cb);

            // 黑白 / 自然饱和度 / 全局饱和度
            let l2 = (0.2126 * cr + 0.7152 * cg + 0.0722 * cb).max(0.0);
            if r.bw {
                cr = l2;
                cg = l2;
                cb = l2;
            } else {
                let max_c = cr.max(cg).max(cb);
                let min_c = cr.min(cg).min(cb);
                let cur_sat = if max_c > 1e-4 { (max_c - min_c) / max_c } else { 0.0 };
                let eff_sat = (sat + vib * (1.0 - cur_sat)).max(0.0);
                cr = (l2 + (cr - l2) * eff_sat).max(0.0);
                cg = (l2 + (cg - l2) * eff_sat).max(0.0);
                cb = (l2 + (cb - l2) * eff_sat).max(0.0);
            }

            // 暗角 / 亮角
            if vig.abs() > 0.001 {
                let nx = (x as f32 * inv_w - 0.5) * 2.0;
                let d2 = (nx * nx + ny * ny) * 0.5;
                let vf = (1.0 + vig * d2 * 0.72).clamp(0.15, 1.8);
                cr *= vf;
                cg *= vf;
                cb *= vf;
            }

            // 胶片褪色（抬黑点）
            if fade_floor > 0.0001 {
                cr = fade_floor + cr * (1.0 - fade_floor);
                cg = fade_floor + cg * (1.0 - fade_floor);
                cb = fade_floor + cb * (1.0 - fade_floor);
            }

            // 胶片颗粒
            if grain_amt > 0.0001 {
                let n = hash_noise(x as u32, y as u32) * grain_amt;
                cr = (cr + n).max(0.0);
                cg = (cg + n).max(0.0);
                cb = (cb + n).max(0.0);
            }

            dst_row[p] = to_u8_srgb(cr, l2s);
            dst_row[p + 1] = to_u8_srgb(cg, l2s);
            dst_row[p + 2] = to_u8_srgb(cb, l2s);
        }
    });

    let mut img = RgbImage::from_raw(w, h, out).unwrap_or_else(|| src.clone());

    // 降噪放在清晰度与锐化之前，避免把高感彩斑和噪点放大
    if r.denoise_color > 0.5 || r.denoise_luma > 0.5 {
        img = apply_denoise(&img, r.denoise_color, r.denoise_luma);
    }

    // 真正的局部反差清晰度（Clarity）：1/6 降采样高斯模糊提取局部低频，再做中频微反差增强（极速 < 5ms）
    if clar.abs() > 0.01 && w > 12 && h > 12 {
        let sw = (w / 6).max(4);
        let sh = (h / 6).max(4);
        let small = image::imageops::resize(&img, sw, sh, image::imageops::FilterType::Triangle);
        let blurred_s = image::imageops::blur(&small, 2.2);
        let blurred = image::imageops::resize(&blurred_s, w, h, image::imageops::FilterType::Triangle);
        let amt = clar * 0.52;
        let braw = blurred.as_raw();
        let iraw = img.as_raw().clone();
        let mut craw = vec![0u8; iraw.len()];
        craw.par_chunks_mut(row_bytes).enumerate().for_each(|(y, dst_row)| {
            let s0 = y * row_bytes;
            for x in 0..row_bytes {
                let c = iraw[s0 + x] as f32;
                let b = braw[s0 + x] as f32;
                // 保护极暗与极亮端，只增强中间调局部反差
                let mid_weight = (1.0 - ((c / 255.0 - 0.5).abs() * 1.7)).clamp(0.15, 1.0);
                let v = c + (c - b) * amt * mid_weight;
                dst_row[x] = v.round().clamp(0.0, 255.0) as u8;
            }
        });
        if let Some(c_img) = RgbImage::from_raw(w, h, craw) {
            img = c_img;
        }
    }

    // 可选 USM 锐化（轻量 3×3 卷积核，极速无卡顿）
    if r.sharpen > 1.0 && w > 2 && h > 2 {
        let amt = (r.sharpen / 100.0) * 1.1;
        let base = img.clone();
        let braw = base.as_raw();
        let mut sraw = img.as_raw().clone();
        sraw.par_chunks_mut(row_bytes).enumerate().for_each(|(y, dst_row)| {
            if y == 0 || y + 1 >= h as usize {
                return;
            }
            let r_up = &braw[(y - 1) * row_bytes..y * row_bytes];
            let r_mid = &braw[y * row_bytes..(y + 1) * row_bytes];
            let r_dn = &braw[(y + 1) * row_bytes..(y + 2) * row_bytes];
            for x in 1..(w as usize - 1) {
                let p = x * 3;
                for c in 0..3 {
                    let center = r_mid[p + c] as f32;
                    let blur = (r_up[p + c] as f32
                        + r_dn[p + c] as f32
                        + r_mid[p - 3 + c] as f32
                        + r_mid[p + 3 + c] as f32)
                        * 0.25;
                    dst_row[p + c] = (center + (center - blur) * amt).round().clamp(0.0, 255.0) as u8;
                }
            }
        });
        if let Some(sharp_img) = RgbImage::from_raw(w, h, sraw) {
            img = sharp_img;
        }
    }
    img
}

/// 纯 Rust 实时降噪：YCbCr 色度边缘保护滤波（去高感彩斑）+ 亮度可分离双边滤波（去颗粒保边缘）。
///
/// 全程基于 `rayon` 行并行与可分离 1D 卷积，1280px 预览下通常 < 12ms，兼顾画质与拖动流畅度。
pub fn apply_denoise(src: &RgbImage, color_amt: f32, luma_amt: f32) -> RgbImage {
    let c_norm = (color_amt / 100.0).clamp(0.0, 1.0);
    let l_norm = (luma_amt / 100.0).clamp(0.0, 1.0);
    let (wf, hf) = (src.width(), src.height());
    if (c_norm <= 0.005 && l_norm <= 0.005) || wf < 4 || hf < 4 {
        return src.clone();
    }
    let (w, h) = (wf as usize, hf as usize);
    let n = w * h;
    let raw = src.as_raw();

    // 1) RGB -> BT.709 YCbCr（Y: 0..255, Cb/Cr: -128..128）
    let mut y_buf = vec![0.0f32; n];
    let mut cb_buf = vec![0.0f32; n];
    let mut cr_buf = vec![0.0f32; n];
    y_buf
        .par_chunks_mut(w)
        .zip(cb_buf.par_chunks_mut(w))
        .zip(cr_buf.par_chunks_mut(w))
        .enumerate()
        .for_each(|(y, ((yr, cbr), crr))| {
            let row = &raw[y * w * 3..(y + 1) * w * 3];
            for x in 0..w {
                let p = x * 3;
                let r = row[p] as f32;
                let g = row[p + 1] as f32;
                let b = row[p + 2] as f32;
                let yv = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                yr[x] = yv;
                cbr[x] = (b - yv) * 0.5389;
                crr[x] = (r - yv) * 0.6350;
            }
        });

    // 2) 色度降噪：可分离 1D 双边滤波（以亮度 Y + 色度差共同引导，抹平彩噪且绝不串色越界）
    if c_norm > 0.005 {
        let rad = 2usize + (c_norm * 4.0).round() as usize; // 2..=6
        let inv_2s_sp = 1.0 / (2.0 * (rad as f32 * 0.65).powi(2));
        let inv_2s_c = 1.0 / (2.0 * (14.0 + c_norm * 42.0).powi(2));
        let inv_2s_yg = 1.0 / (2.0 * 36.0f32.powi(2));
        let blend = 0.35 + 0.65 * c_norm;
        let sp_w: Vec<f32> = (0..=rad)
            .map(|d| (-(d as f32 * d as f32) * inv_2s_sp).exp())
            .collect();

        // 水平方向
        let mut cb_h = vec![0.0f32; n];
        let mut cr_h = vec![0.0f32; n];
        cb_h.par_chunks_mut(w)
            .zip(cr_h.par_chunks_mut(w))
            .enumerate()
            .for_each(|(y, (dst_cb, dst_cr))| {
                let off = y * w;
                let yr = &y_buf[off..off + w];
                let cbr = &cb_buf[off..off + w];
                let crr = &cr_buf[off..off + w];
                for x in 0..w {
                    let y0 = yr[x];
                    let cb0 = cbr[x];
                    let cr0 = crr[x];
                    let x0 = x.saturating_sub(rad);
                    let x1 = (x + rad).min(w - 1);
                    let mut sum_cb = 0.0f32;
                    let mut sum_cr = 0.0f32;
                    let mut sum_w = 0.0f32;
                    for xx in x0..=x1 {
                        let d = xx.abs_diff(x);
                        let dy = yr[xx] - y0;
                        let dcb = cbr[xx] - cb0;
                        let dcr = crr[xx] - cr0;
                        let wt = sp_w[d]
                            * (-(dy * dy) * inv_2s_yg - (dcb * dcb + dcr * dcr) * inv_2s_c).exp();
                        sum_cb += cbr[xx] * wt;
                        sum_cr += crr[xx] * wt;
                        sum_w += wt;
                    }
                    let inv = if sum_w > 1e-6 { 1.0 / sum_w } else { 1.0 };
                    dst_cb[x] = sum_cb * inv;
                    dst_cr[x] = sum_cr * inv;
                }
            });

        // 垂直方向 + 强度混合
        let mut cb_v = vec![0.0f32; n];
        let mut cr_v = vec![0.0f32; n];
        cb_v.par_chunks_mut(w)
            .zip(cr_v.par_chunks_mut(w))
            .enumerate()
            .for_each(|(y, (dst_cb, dst_cr))| {
                let y_min = y.saturating_sub(rad);
                let y_max = (y + rad).min(h - 1);
                let off0 = y * w;
                for x in 0..w {
                    let y0 = y_buf[off0 + x];
                    let cb0 = cb_h[off0 + x];
                    let cr0 = cr_h[off0 + x];
                    let mut sum_cb = 0.0f32;
                    let mut sum_cr = 0.0f32;
                    let mut sum_w = 0.0f32;
                    for yy in y_min..=y_max {
                        let d = yy.abs_diff(y);
                        let idx = yy * w + x;
                        let dy = y_buf[idx] - y0;
                        let dcb = cb_h[idx] - cb0;
                        let dcr = cr_h[idx] - cr0;
                        let wt = sp_w[d]
                            * (-(dy * dy) * inv_2s_yg - (dcb * dcb + dcr * dcr) * inv_2s_c).exp();
                        sum_cb += cb_h[idx] * wt;
                        sum_cr += cr_h[idx] * wt;
                        sum_w += wt;
                    }
                    let inv = if sum_w > 1e-6 { 1.0 / sum_w } else { 1.0 };
                    let fcb = sum_cb * inv;
                    let fcr = sum_cr * inv;
                    dst_cb[x] = cb_buf[off0 + x] * (1.0 - blend) + fcb * blend;
                    dst_cr[x] = cr_buf[off0 + x] * (1.0 - blend) + fcr * blend;
                }
            });
        cb_buf = cb_v;
        cr_buf = cr_v;
    }

    // 3) 亮度降噪：边缘保护可分离双边滤波（平滑平坦区噪点，保护轮廓边缘）
    if l_norm > 0.005 {
        let rad = 1usize + (l_norm * 3.0).round() as usize; // 1..=4
        let inv_2s_sp = 1.0 / (2.0 * (rad as f32 * 0.72).powi(2));
        let inv_2s_r = 1.0 / (2.0 * (8.0 + l_norm * 26.0).powi(2));
        let blend = 0.25 + 0.75 * l_norm;
        let sp_w: Vec<f32> = (0..=rad)
            .map(|d| (-(d as f32 * d as f32) * inv_2s_sp).exp())
            .collect();

        // 水平方向
        let mut y_h = vec![0.0f32; n];
        y_h.par_chunks_mut(w).enumerate().for_each(|(y, dst_y)| {
            let yr = &y_buf[y * w..(y + 1) * w];
            for x in 0..w {
                let y0 = yr[x];
                let x0 = x.saturating_sub(rad);
                let x1 = (x + rad).min(w - 1);
                let mut sum_y = 0.0f32;
                let mut sum_w = 0.0f32;
                for xx in x0..=x1 {
                    let d = xx.abs_diff(x);
                    let dy = yr[xx] - y0;
                    let wt = sp_w[d] * (-(dy * dy) * inv_2s_r).exp();
                    sum_y += yr[xx] * wt;
                    sum_w += wt;
                }
                dst_y[x] = if sum_w > 1e-6 { sum_y / sum_w } else { y0 };
            }
        });

        // 垂直方向 + 强度混合
        let mut y_v = vec![0.0f32; n];
        y_v.par_chunks_mut(w).enumerate().for_each(|(y, dst_y)| {
            let y_min = y.saturating_sub(rad);
            let y_max = (y + rad).min(h - 1);
            let off0 = y * w;
            for x in 0..w {
                let y0 = y_h[off0 + x];
                let mut sum_y = 0.0f32;
                let mut sum_w = 0.0f32;
                for yy in y_min..=y_max {
                    let d = yy.abs_diff(y);
                    let v = y_h[yy * w + x];
                    let dy = v - y0;
                    let wt = sp_w[d] * (-(dy * dy) * inv_2s_r).exp();
                    sum_y += v * wt;
                    sum_w += wt;
                }
                let fy = if sum_w > 1e-6 { sum_y / sum_w } else { y0 };
                dst_y[x] = y_buf[off0 + x] * (1.0 - blend) + fy * blend;
            }
        });
        y_buf = y_v;
    }

    // 4) BT.709 YCbCr -> RGB
    let mut out = vec![0u8; n * 3];
    out.par_chunks_mut(w * 3).enumerate().for_each(|(y, dst_row)| {
        let off = y * w;
        for x in 0..w {
            let yv = y_buf[off + x];
            let cb = cb_buf[off + x];
            let cr = cr_buf[off + x];
            let r = yv + 1.5748 * cr;
            let g = yv - 0.1873 * cb - 0.4681 * cr;
            let b = yv + 1.8556 * cb;
            let p = x * 3;
            dst_row[p] = r.round().clamp(0.0, 255.0) as u8;
            dst_row[p + 1] = g.round().clamp(0.0, 255.0) as u8;
            dst_row[p + 2] = b.round().clamp(0.0, 255.0) as u8;
        }
    });
    RgbImage::from_raw(wf, hf, out).unwrap_or_else(|| src.clone())
}

/// 计算 256 级专业 RGB + Rec.709 亮度直方图（采样加速，大图也 < 2ms）
pub fn compute_histogram(img: &RgbImage) -> ([u32; 256], [u32; 256], [u32; 256], [u32; 256]) {
    let mut hr = [0u32; 256];
    let mut hg = [0u32; 256];
    let mut hb = [0u32; 256];
    let mut hl = [0u32; 256];
    let raw = img.as_raw();
    let step = ((raw.len() / 3) / 80_000).max(1) * 3;
    let mut i = 0usize;
    while i + 2 < raw.len() {
        let r = raw[i] as usize;
        let g = raw[i + 1] as usize;
        let b = raw[i + 2] as usize;
        hr[r] += 1;
        hg[g] += 1;
        hb[b] += 1;
        let l = ((54 * r + 183 * g + 19 * b) >> 8).min(255);
        hl[l] += 1;
        i += step;
    }
    (hr, hg, hb, hl)
}

// ═══════════════════ 线性 RAW 显影（14-bit 传感器轨） ═══════════════════

/// 传感器线性光图像：`f32` RGB，值域 0.0..≈16.0。
///
/// 高于 1.0 的部分是 14-bit 传感器的真实高光余量 —— 曝光拉回、高光恢复靠它，
/// 而不是像 8-bit 内嵌预览那样早已被裁平。原色空间为 sRGB primaries，未做 gamma 编码。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinearImage {
    pub width: u32,
    pub height: u32,
    /// 逐像素线性光 RGB
    pub data: Vec<[f32; 3]>,
}

impl LinearImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, data: vec![[0.0f32; 3]; (width as usize) * (height as usize)] }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0 || self.data.len() < (self.width as usize * self.height as usize)
    }

    pub fn pixel(&self, x: u32, y: u32) -> [f32; 3] {
        let i = y as usize * self.width as usize + x as usize;
        self.data.get(i).copied().unwrap_or([0.0; 3])
    }

    /// 按 EXIF Orientation（1–8）把像素转正
    pub fn oriented(&self, o: u32) -> Self {
        if o <= 1 || self.is_empty() {
            return self.clone();
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let swap = matches!(o, 5 | 6 | 7 | 8);
        let (ow, oh) = if swap { (h, w) } else { (w, h) };
        let mut out = vec![[0.0f32; 3]; ow * oh];
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = match o {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (h - 1 - y, x),
                    7 => (h - 1 - y, w - 1 - x),
                    8 => (y, w - 1 - x),
                    _ => (x, y),
                };
                out[dy * ow + dx] = self.data[y * w + x];
            }
        }
        Self { width: ow as u32, height: oh as u32, data: out }
    }

    /// 盒式降采样到长边 ≤ `long`：线性光下比 Lanczos 快一个量级，也不会产生负值振铃
    pub fn downscale(&self, long: u32) -> Self {
        if self.is_empty() || long == 0 {
            return self.clone();
        }
        let (w, h) = (self.width, self.height);
        let m = w.max(h);
        if m <= long {
            return self.clone();
        }
        let k = long as f32 / m as f32;
        let nw = ((w as f32 * k).round() as u32).max(1);
        let nh = ((h as f32 * k).round() as u32).max(1);
        let (wf, hf) = (w as f32, h as f32);
        let (sx, sy) = (wf / nw as f32, hf / nh as f32);
        let mut out = vec![[0.0f32; 3]; nw as usize * nh as usize];
        let src = &self.data;
        out.par_chunks_mut(nw as usize).enumerate().for_each(|(y, row)| {
            let y = y as u32;
            let y0 = ((y as f32 * sy) as u32).min(h - 1);
            let y1 = ((((y + 1) as f32 * sy) as u32).max(y0 + 1)).min(h);
            for x in 0..nw {
                let x0 = ((x as f32 * sx) as u32).min(w - 1);
                let x1 = ((((x + 1) as f32 * sx) as u32).max(x0 + 1)).min(w);
                let mut acc = [0.0f32; 3];
                let mut n = 0.0f32;
                for yy in y0..y1 {
                    let row_off = yy as usize * w as usize;
                    for xx in x0..x1 {
                        let p = src[row_off + xx as usize];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        n += 1.0;
                    }
                }
                if n > 0.0 {
                    row[x as usize] = [acc[0] / n, acc[1] / n, acc[2] / n];
                }
            }
        });
        Self { width: nw, height: nh, data: out }
    }

    /// 线性 → sRGB 8-bit（仅曝光，预览直出用）
    pub fn to_srgb(&self, exposure_ev: f32) -> RgbImage {
        let r = EditRecipe { exposure: exposure_ev, ..Default::default() };
        develop_linear(self, &r)
    }
}

/// sRGB 传递函数编码（线性 → 显示）
#[inline]
pub fn srgb_encode(v: f32) -> u8 {
    let x = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let s = if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// 线性显影主流程（完整版：曝光 → 白平衡 → 14-bit 高光恢复 → 阴影/白场/黑场 → 对比 → 色彩 → 暗角/褪色/颗粒 → 清晰度/锐化 → 旋转裁剪）。
///
/// 与 8-bit 的 [`apply_develop`] 并行存在：RAW 走这条，JPG/PNG 走那条。
pub fn develop_linear(lin: &LinearImage, r: &EditRecipe) -> RgbImage {
    let base = develop_linear_color(lin, r);
    let oriented = apply_orient(&base, r);
    apply_crop_only(&oriented, r.crop)
}

/// 线性显影裁剪编辑态（应用旋转/翻转与全部线性调色，保留外圈供拉框）
pub fn develop_linear_uncropped(lin: &LinearImage, r: &EditRecipe) -> RgbImage {
    let base = develop_linear_color(lin, r);
    apply_orient(&base, r)
}

fn develop_linear_color(lin: &LinearImage, r: &EditRecipe) -> RgbImage {
    if lin.is_empty() {
        return RgbImage::new(1, 1);
    }
    let (wf, hf) = (lin.width, lin.height);
    let (w, h) = (wf as usize, hf as usize);
    let l2s = lin_to_srgb_lut();
    let gain = 2.0f32.powf(r.exposure.clamp(-6.0, 6.0));
    let wb_r = 1.0 + r.temp * 0.0032 + r.tint * 0.0014;
    let wb_g = 1.0 - r.tint * 0.0024;
    let wb_b = 1.0 - r.temp * 0.0032 + r.tint * 0.0014;
    let hi = (r.highlights / 100.0).clamp(-1.0, 1.0);
    let sh = (r.shadows / 100.0).clamp(-1.0, 1.0);
    let wh = (r.whites / 100.0).clamp(-1.0, 1.0);
    let bl = (r.blacks / 100.0).clamp(-1.0, 1.0);
    let con = (1.0 + r.contrast / 115.0).max(0.2);
    let sat = (1.0 + r.saturation / 100.0).max(0.0);
    let vib = r.vibrance / 100.0;
    let vig = r.vignette / 100.0;
    let grain_amt = (r.grain / 100.0) * 0.065;
    let fade_floor = (r.fade / 100.0).clamp(0.0, 1.0) * 0.055;
    let st = r.shadow_tint / 100.0;
    let clar = r.clarity / 100.0;
    let bw = r.bw;

    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let row_bytes = w * 3;
    let mut out = vec![0u8; w * h * 3];

    out.par_chunks_mut(row_bytes).enumerate().for_each(|(y, row)| {
        let ny = (y as f32 * inv_h - 0.5) * 2.0;
        let y_off = y * w;
        for x in 0..w {
            let s = lin.data[y_off + x];
            let mut cr = (if s[0].is_finite() { s[0].max(0.0) } else { 0.0 }) * gain * wb_r;
            let mut cg = (if s[1].is_finite() { s[1].max(0.0) } else { 0.0 }) * gain * wb_g;
            let mut cb = (if s[2].is_finite() { s[2].max(0.0) } else { 0.0 }) * gain * wb_b;

            let lum = (0.2126 * cr + 0.7152 * cg + 0.0722 * cb).max(0.0);

            // 真正的 14-bit 高光恢复（highlights < 0 把 >1.0 的传感器余量平滑压缩回可见区间）
            if hi < -0.001 && lum > 0.35 {
                let pull = -hi;
                let excess = lum - 0.35;
                let compressed = 0.35 + excess / (1.0 + excess * pull * 1.85);
                let scale = compressed / lum.max(1e-5);
                cr *= scale;
                cg *= scale;
                cb *= scale;
            } else if hi > 0.001 && lum > 0.35 {
                let hl_m = ((lum - 0.35) / 0.65).clamp(0.0, 1.0);
                let scale = 1.0 + hi * hl_m * 0.45;
                cr *= scale;
                cg *= scale;
                cb *= scale;
            }

            let lum2 = (0.2126 * cr + 0.7152 * cg + 0.0722 * cb).max(0.0);
            let hl_mask = ((lum2 - 0.35) / 0.65).clamp(0.0, 1.0);
            let sh_mask = (1.0 - (lum2 / 0.45).clamp(0.0, 1.0)).powi(2);
            let tone_gain = (1.0
                + sh * sh_mask * 0.95
                + wh * hl_mask * hl_mask * 0.35
                + bl * sh_mask * 0.35)
                .max(0.05);
            cr *= tone_gain;
            cg *= tone_gain;
            cb *= tone_gain;

            if st.abs() > 0.001 {
                let sm = sh_mask * st * 0.04;
                cr = (cr + sm).max(0.0);
                cg = (cg - sm * 0.25).max(0.0);
                cb = (cb - sm).max(0.0);
            }

            if (con - 1.0).abs() > 0.001 {
                let pivot = 0.18f32;
                cr = ((cr - pivot) * con + pivot).max(0.0);
                cg = ((cg - pivot) * con + pivot).max(0.0);
                cb = ((cb - pivot) * con + pivot).max(0.0);
            }

            // 柔和滚降防止高光硬裁切（保留 14-bit 阶调过渡）
            let roll = |v: f32| if v > 0.85 { 0.85 + (v - 0.85) / (1.0 + (v - 0.85) * 2.2) } else { v };
            cr = roll(cr);
            cg = roll(cg);
            cb = roll(cb);

            let l2 = (0.2126 * cr + 0.7152 * cg + 0.0722 * cb).max(0.0);
            if bw {
                cr = l2;
                cg = l2;
                cb = l2;
            } else {
                let max_c = cr.max(cg).max(cb);
                let min_c = cr.min(cg).min(cb);
                let cur_sat = if max_c > 1e-4 { (max_c - min_c) / max_c } else { 0.0 };
                let eff_sat = (sat + vib * (1.0 - cur_sat)).max(0.0);
                cr = (l2 + (cr - l2) * eff_sat).max(0.0);
                cg = (l2 + (cg - l2) * eff_sat).max(0.0);
                cb = (l2 + (cb - l2) * eff_sat).max(0.0);
            }

            if vig.abs() > 0.001 {
                let nx = (x as f32 * inv_w - 0.5) * 2.0;
                let d2 = (nx * nx + ny * ny) * 0.5;
                let vf = (1.0 + vig * d2 * 0.72).clamp(0.15, 1.8);
                cr *= vf;
                cg *= vf;
                cb *= vf;
            }

            if fade_floor > 0.0001 {
                cr = fade_floor + cr * (1.0 - fade_floor);
                cg = fade_floor + cg * (1.0 - fade_floor);
                cb = fade_floor + cb * (1.0 - fade_floor);
            }

            if grain_amt > 0.0001 {
                let n = hash_noise(x as u32, y as u32) * grain_amt;
                cr = (cr + n).max(0.0);
                cg = (cg + n).max(0.0);
                cb = (cb + n).max(0.0);
            }

            row[x * 3] = to_u8_srgb(cr, l2s);
            row[x * 3 + 1] = to_u8_srgb(cg, l2s);
            row[x * 3 + 2] = to_u8_srgb(cb, l2s);
        }
    });

    let mut img = RgbImage::from_raw(wf.max(1), hf.max(1), out)
        .unwrap_or_else(|| RgbImage::new(wf.max(1), hf.max(1)));

    // 降噪放在清晰度与锐化之前，避免把高感彩斑和噪点放大
    if r.denoise_color > 0.5 || r.denoise_luma > 0.5 {
        img = apply_denoise(&img, r.denoise_color, r.denoise_luma);
    }

    // 清晰度（局部微反差）
    if clar.abs() > 0.01 && wf > 12 && hf > 12 {
        let sw = (wf / 6).max(4);
        let sh_px = (hf / 6).max(4);
        let small = image::imageops::resize(&img, sw, sh_px, image::imageops::FilterType::Triangle);
        let blurred_s = image::imageops::blur(&small, 2.2);
        let blurred = image::imageops::resize(&blurred_s, wf, hf, image::imageops::FilterType::Triangle);
        let amt = clar * 0.52;
        let braw = blurred.as_raw();
        let iraw = img.as_raw().clone();
        let mut craw = vec![0u8; iraw.len()];
        craw.par_chunks_mut(row_bytes).enumerate().for_each(|(y, dst_row)| {
            let s0 = y * row_bytes;
            for x in 0..row_bytes {
                let c = iraw[s0 + x] as f32;
                let b = braw[s0 + x] as f32;
                let mid_weight = (1.0 - ((c / 255.0 - 0.5).abs() * 1.7)).clamp(0.15, 1.0);
                let v = c + (c - b) * amt * mid_weight;
                dst_row[x] = v.round().clamp(0.0, 255.0) as u8;
            }
        });
        if let Some(c_img) = RgbImage::from_raw(wf, hf, craw) {
            img = c_img;
        }
    }

    // 轻量 3×3 USM 锐化
    if r.sharpen > 1.0 && wf > 2 && hf > 2 {
        let amt = (r.sharpen / 100.0) * 1.1;
        let base = img.clone();
        let braw = base.as_raw();
        let mut sraw = img.as_raw().clone();
        sraw.par_chunks_mut(row_bytes).enumerate().for_each(|(y, dst_row)| {
            if y == 0 || y + 1 >= h {
                return;
            }
            let r_up = &braw[(y - 1) * row_bytes..y * row_bytes];
            let r_mid = &braw[y * row_bytes..(y + 1) * row_bytes];
            let r_dn = &braw[(y + 1) * row_bytes..(y + 2) * row_bytes];
            for x in 1..(w - 1) {
                let p = x * 3;
                for c in 0..3 {
                    let center = r_mid[p + c] as f32;
                    let blur = (r_up[p + c] as f32
                        + r_dn[p + c] as f32
                        + r_mid[p - 3 + c] as f32
                        + r_mid[p + 3 + c] as f32)
                        * 0.25;
                    dst_row[p + c] = (center + (center - blur) * amt).round().clamp(0.0, 255.0) as u8;
                }
            }
        });
        if let Some(sharp_img) = RgbImage::from_raw(wf, hf, sraw) {
            img = sharp_img;
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_preserves_pixels() {
        let im = RgbImage::from_pixel(32, 32, Rgb([120, 80, 200]));
        let out = apply_develop(&im, &EditRecipe::default());
        assert_eq!(out.get_pixel(10, 10), &Rgb([120, 80, 200]));
    }

    #[test]
    fn exposure_brightens_image() {
        let im = RgbImage::from_pixel(32, 32, Rgb([80, 80, 80]));
        let r = EditRecipe { exposure: 1.0, ..Default::default() };
        let out = apply_develop(&im, &r);
        assert!(out.get_pixel(10, 10)[0] > 100);
    }

    #[test]
    fn bw_makes_channels_equal() {
        let im = RgbImage::from_pixel(16, 16, Rgb([200, 60, 40]));
        let r = EditRecipe { bw: true, ..Default::default() };
        let out = apply_develop(&im, &r);
        let p = out.get_pixel(4, 4);
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
    }

    #[test]
    fn linear_oriented_rotates_correctly() {
        let mut lin = LinearImage::new(2, 1);
        lin.data[0] = [1.0, 0.0, 0.0];
        lin.data[1] = [0.0, 1.0, 0.0];
        let o = lin.oriented(6); // 顺时针 90°：2×1 → 1×2
        assert_eq!((o.width, o.height), (1, 2));
        assert_eq!(o.pixel(0, 0), [1.0, 0.0, 0.0]);
        assert_eq!(o.pixel(0, 1), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn develop_linear_exposure_brightens() {
        let mut lin = LinearImage::new(4, 1);
        for px in lin.data.iter_mut() {
            *px = [0.05, 0.05, 0.05];
        }
        let a = develop_linear(&lin, &EditRecipe::default());
        let b = develop_linear(&lin, &EditRecipe { exposure: 1.0, ..Default::default() });
        assert!(b.get_pixel(0, 0)[0] > a.get_pixel(0, 0)[0], "曝光 +1EV 应当更亮");
    }

    #[test]
    fn linear_highlights_pull_back() {
        let mut lin = LinearImage::new(2, 1);
        lin.data[0] = [4.0, 4.0, 4.0]; // 远超 1.0 的高光余量
        lin.data[1] = [0.02, 0.02, 0.02];
        let r = EditRecipe { highlights: -100.0, ..Default::default() };
        let im = develop_linear(&lin, &r);
        assert!(im.get_pixel(0, 0)[0] > 100, "高光压回后仍应明显亮于中灰");
        assert!(im.get_pixel(1, 0)[0] < 40, "暗部不该被高光操作一起抬亮");
    }

    #[test]
    fn linear_downscale_keeps_ratio() {
        let lin = LinearImage::new(1000, 500);
        let d = lin.downscale(200);
        assert_eq!((d.width, d.height), (200, 100));
    }

    #[test]
    fn denoise_zero_is_identity() {
        let im = RgbImage::from_pixel(16, 16, Rgb([110, 95, 140]));
        let out = apply_denoise(&im, 0.0, 0.0);
        assert_eq!(out.as_raw(), im.as_raw());
    }

    #[test]
    fn denoise_reduces_chroma_speckle_and_keeps_edge() {
        let mut im = RgbImage::from_pixel(24, 24, Rgb([120, 120, 120]));
        // 左侧置暗形成强亮度边界，右侧中间放一个高感彩斑像素
        for y in 0..24 {
            for x in 0..10 {
                im.put_pixel(x, y, Rgb([20, 20, 20]));
            }
        }
        im.put_pixel(16, 12, Rgb([180, 90, 160]));
        let out = apply_denoise(&im, 80.0, 40.0);
        let p = out.get_pixel(16, 12);
        let chroma_before = (180i32 - 90).abs();
        let chroma_after = (p[0] as i32 - p[1] as i32).abs();
        assert!(chroma_after < chroma_before / 2, "色彩降噪应显著压低彩斑");
        // 强边缘两侧保持清晰
        assert!(out.get_pixel(4, 12)[0] < 35);
        assert!(out.get_pixel(20, 12)[0] > 105);
    }
}
