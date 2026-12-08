//! 多图拼图：版式定义 + 纯渲染。
//!
//! 与单图相框（`render.rs`）完全独立：这里只处理「若干矩形格子 + 每格一张图」，
//! 不读取 EXIF 文字、不套模板，输出一张纯图像（`RgbaImage`）。

use fast_image_resize as fr;
use image::{imageops, DynamicImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

/// 画幅比例（长图模式没有固定比例，由图片数量与原始比例决定）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollageAspect {
    Square1x1,
    Portrait3x4,
    Portrait4x5,
    Story9x16,
    Landscape16x9,
    /// 自适应等宽竖拼长图（不裁切原图）
    LongVertical,
    /// 自适应等高横拼长图（不裁切原图）
    LongHorizontal,
}

impl CollageAspect {
    /// 宽 / 高；长图模式返回 None
    pub fn ratio(self) -> Option<f32> {
        match self {
            CollageAspect::Square1x1 => Some(1.0),
            CollageAspect::Portrait3x4 => Some(3.0 / 4.0),
            CollageAspect::Portrait4x5 => Some(4.0 / 5.0),
            CollageAspect::Story9x16 => Some(9.0 / 16.0),
            CollageAspect::Landscape16x9 => Some(16.0 / 9.0),
            CollageAspect::LongVertical | CollageAspect::LongHorizontal => None,
        }
    }

    pub fn is_long(self) -> bool {
        matches!(self, CollageAspect::LongVertical | CollageAspect::LongHorizontal)
    }

    pub fn label(self) -> &'static str {
        match self {
            CollageAspect::Square1x1 => "1:1",
            CollageAspect::Portrait3x4 => "3:4",
            CollageAspect::Portrait4x5 => "4:5",
            CollageAspect::Story9x16 => "9:16",
            CollageAspect::Landscape16x9 => "16:9",
            CollageAspect::LongVertical => "竖长图",
            CollageAspect::LongHorizontal => "横长图",
        }
    }

    pub fn all() -> Vec<CollageAspect> {
        vec![
            CollageAspect::Square1x1,
            CollageAspect::Portrait3x4,
            CollageAspect::Portrait4x5,
            CollageAspect::Story9x16,
            CollageAspect::Landscape16x9,
            CollageAspect::LongVertical,
            CollageAspect::LongHorizontal,
        ]
    }
}

/// 归一化格子（0.0..1.0，相对画布内区）
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SlotRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl SlotRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        SlotRect { x, y, w, h }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollageLayout {
    pub id: String,
    pub name: String,
    pub group: String,
    pub slots: Vec<SlotRect>,
}

impl CollageLayout {
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
}

/// 单个格子的取景状态
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollageSlotState {
    /// 该格使用的图片下标（`App::files` 的下标）
    pub photo_idx: Option<usize>,
    /// 取景平移（-1.0..1.0，相对可裁范围）
    pub pan: (f32, f32),
    /// 缩放（1.0..4.0）
    pub zoom: f32,
    /// 旋转步进（0..=3，每级 90°）
    pub rot: u8,
}

impl Default for CollageSlotState {
    fn default() -> Self {
        CollageSlotState { photo_idx: None, pan: (0.0, 0.0), zoom: 1.0, rot: 0 }
    }
}

impl CollageSlotState {
    pub fn reset_view(&mut self) {
        self.pan = (0.0, 0.0);
        self.zoom = 1.0;
        self.rot = 0;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollageConfig {
    pub aspect: CollageAspect,
    /// 外边距（占画布短边的百分比，0..12）
    pub outer_pad: f32,
    /// 格间距（占画布短边的百分比，0..8）
    pub gutter: f32,
    /// 圆角（占格子短边的百分比，0..25）
    pub radius: f32,
    pub bg_color: [u8; 3],
}

impl Default for CollageConfig {
    fn default() -> Self {
        CollageConfig {
            aspect: CollageAspect::Square1x1,
            outer_pad: 2.4,
            gutter: 1.6,
            radius: 2.0,
            bg_color: [255, 255, 255],
        }
    }
}

// ---------------------------------------------------------------- 内置版式

fn lay(id: &str, name: &str, group: &str, slots: Vec<SlotRect>) -> CollageLayout {
    CollageLayout {
        id: id.to_string(),
        name: name.to_string(),
        group: group.to_string(),
        slots,
    }
}

/// 12 个常用版式：按图数分组，另加两个自适应长图
pub fn builtin_layouts() -> Vec<CollageLayout> {
    vec![
        // ---- 2 图 ----
        lay("c2-lr", "左右等分", "2 图", vec![
            SlotRect::new(0.0, 0.0, 0.5, 1.0),
            SlotRect::new(0.5, 0.0, 0.5, 1.0),
        ]),
        lay("c2-tb", "上下等分", "2 图", vec![
            SlotRect::new(0.0, 0.0, 1.0, 0.5),
            SlotRect::new(0.0, 0.5, 1.0, 0.5),
        ]),
        lay("c2-big-lr", "左大右小 2:1", "2 图", vec![
            SlotRect::new(0.0, 0.0, 2.0 / 3.0, 1.0),
            SlotRect::new(2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
        ]),
        // ---- 3 图 ----
        lay("c3-cols", "三列均分", "3 图", vec![
            SlotRect::new(0.0, 0.0, 1.0 / 3.0, 1.0),
            SlotRect::new(1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
            SlotRect::new(2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
        ]),
        lay("c3-l1-r2", "左一右二", "3 图", vec![
            SlotRect::new(0.0, 0.0, 0.5, 1.0),
            SlotRect::new(0.5, 0.0, 0.5, 0.5),
            SlotRect::new(0.5, 0.5, 0.5, 0.5),
        ]),
        lay("c3-t1-b2", "上一下二", "3 图", vec![
            SlotRect::new(0.0, 0.0, 1.0, 0.5),
            SlotRect::new(0.0, 0.5, 0.5, 0.5),
            SlotRect::new(0.5, 0.5, 0.5, 0.5),
        ]),
        // ---- 4 图 ----
        lay("c4-grid", "2×2 四宫格", "4 图", vec![
            SlotRect::new(0.0, 0.0, 0.5, 0.5),
            SlotRect::new(0.5, 0.0, 0.5, 0.5),
            SlotRect::new(0.0, 0.5, 0.5, 0.5),
            SlotRect::new(0.5, 0.5, 0.5, 0.5),
        ]),
        lay("c4-l1-r3", "左一右三", "4 图", vec![
            SlotRect::new(0.0, 0.0, 0.5, 1.0),
            SlotRect::new(0.5, 0.0, 0.5, 1.0 / 3.0),
            SlotRect::new(0.5, 1.0 / 3.0, 0.5, 1.0 / 3.0),
            SlotRect::new(0.5, 2.0 / 3.0, 0.5, 1.0 / 3.0),
        ]),
        // ---- 6 / 9 图 ----
        lay("c6-grid", "3×2 网格", "6 图", (0..6)
            .map(|i| {
                let (r, c) = (i / 3, i % 3);
                SlotRect::new(c as f32 / 3.0, r as f32 / 2.0, 1.0 / 3.0, 0.5)
            })
            .collect()),
        lay("c9-grid", "3×3 九宫格", "9 图", (0..9)
            .map(|i| {
                let (r, c) = (i / 3, i % 3);
                SlotRect::new(c as f32 / 3.0, r as f32 / 3.0, 1.0 / 3.0, 1.0 / 3.0)
            })
            .collect()),
        // ---- 自适应长图 ----
        lay("long-v", "竖拼长图", "长图", vec![SlotRect::new(0.0, 0.0, 1.0, 1.0)]),
        lay("long-h", "横拼长图", "长图", vec![SlotRect::new(0.0, 0.0, 1.0, 1.0)]),
    ]
}

pub fn layout_by_id(id: &str) -> Option<CollageLayout> {
    builtin_layouts().into_iter().find(|l| l.id == id)
}

// ---------------------------------------------------------------- 缩放工具

fn resize_rgba(src: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (sw, sh) = (src.width(), src.height());
    if sw == w && sh == h {
        return src.clone();
    }
    let fallback = || imageops::resize(src, w.max(1), h.max(1), imageops::FilterType::Lanczos3);
    let src_img = match fr::images::Image::from_vec_u8(sw, sh, src.as_raw().clone(), fr::PixelType::U8x4) {
        Ok(v) => v,
        Err(_) => return fallback(),
    };
    let mut dst = fr::images::Image::new(w.max(1), h.max(1), fr::PixelType::U8x4);
    let opts = fr::ResizeOptions::new()
        .resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3));
    let mut rs = fr::Resizer::new();
    if rs.resize(&src_img, &mut dst, Some(&opts)).is_err() {
        return fallback();
    }
    match RgbaImage::from_raw(w.max(1), h.max(1), dst.into_vec()) {
        Some(v) => v,
        None => fallback(),
    }
}

fn rotate_step(img: &DynamicImage, rot: u8) -> DynamicImage {
    match rot % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img.clone(),
    }
}

/// Cover 取景：旋转 → 按 zoom 放大到刚好覆盖目标 → 按 pan 平移 → 裁到目标尺寸
fn cover_view(img: &DynamicImage, st: &CollageSlotState, tw: u32, th: u32) -> RgbaImage {
    let rot = rotate_step(img, st.rot);
    let src = rot.to_rgba8();
    let (sw, sh) = (src.width().max(1) as f32, src.height().max(1) as f32);
    let zoom = st.zoom.clamp(1.0, 4.0);
    // 覆盖目标所需比例，再乘 zoom
    let base = (tw as f32 / sw).max(th as f32 / sh);
    let scale = base * zoom;
    let rw = ((sw * scale).round() as u32).max(tw);
    let rh = ((sh * scale).round() as u32).max(th);
    let scaled = resize_rgba(&src, rw, rh);

    // 可裁范围（缩放后比目标多出来的部分）
    let slack_x = (rw.saturating_sub(tw)) as f32;
    let slack_y = (rh.saturating_sub(th)) as f32;
    let px = (st.pan.0.clamp(-1.0, 1.0) * slack_x * 0.5).round() as i64;
    let py = (st.pan.1.clamp(-1.0, 1.0) * slack_y * 0.5).round() as i64;
    let ox = (slack_x * 0.5).round() as i64 + px;
    let oy = (slack_y * 0.5).round() as i64 + py;
    let ox = ox.clamp(0, rw.saturating_sub(tw) as i64) as u32;
    let oy = oy.clamp(0, rh.saturating_sub(th) as i64) as u32;
    imageops::crop_imm(&scaled, ox, oy, tw, th).to_image()
}

/// 圆角：只处理四角，内部像素不动
fn round_corners(img: &mut RgbaImage, radius_px: f32) {
    let (w, h) = (img.width(), img.height());
    if radius_px < 0.5 || w < 2 || h < 2 {
        return;
    }
    let r = radius_px.min(w as f32 / 2.0).min(h as f32 / 2.0);
    let ri = r.ceil() as u32;
    for y in 0..ri {
        for x in 0..ri {
            let (cx, cy) = (r - 0.5, r - 0.5);
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            if a >= 1.0 {
                continue;
            }
            let pts = [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)];
            for (px, py) in pts {
                if px >= w || py >= h {
                    continue;
                }
                let p = img.get_pixel_mut(px, py);
                p[3] = (p[3] as f32 * a).round() as u8;
            }
        }
    }
}

fn fill_round(canvas: &mut RgbaImage, x: i32, y: i32, w: u32, h: u32, radius: f32, c: Rgba<u8>) {
    let mut patch = RgbaImage::from_pixel(w.max(1), h.max(1), c);
    round_corners(&mut patch, radius);
    imageops::overlay(canvas, &patch, x as i64, y as i64);
}

// ---------------------------------------------------------------- 渲染

fn target_size(aspect: CollageAspect, long_edge: u32) -> (u32, u32) {
    let le = long_edge.max(64);
    match aspect.ratio() {
        Some(r) if r >= 1.0 => (le, ((le as f32 / r).round() as u32).max(1)),
        Some(r) => (((le as f32 * r).round() as u32).max(1), le),
        None => (le, le),
    }
}

/// 拼图主渲染。
///
/// `slots[i]` 与 `images[i]` 一一对应（`images[i]` 为 None 表示该格空着）。
pub fn render_collage(
    layout: &CollageLayout,
    config: &CollageConfig,
    slots: &[CollageSlotState],
    images: &[Option<&DynamicImage>],
    target_long_edge: u32,
) -> RgbaImage {
    if config.aspect.is_long() {
        return render_long(config, images, target_long_edge);
    }

    let (w, h) = target_size(config.aspect, target_long_edge);
    let bg = Rgba([config.bg_color[0], config.bg_color[1], config.bg_color[2], 255]);
    let mut canvas = RgbaImage::from_pixel(w, h, bg);

    let short = w.min(h) as f32;
    let pad = (short * config.outer_pad.clamp(0.0, 12.0) / 100.0).round();
    let gut = (short * config.gutter.clamp(0.0, 8.0) / 100.0).round();
    let iw = (w as f32 - pad * 2.0).max(1.0);
    let ih = (h as f32 - pad * 2.0).max(1.0);

    for (i, s) in layout.slots.iter().enumerate() {
        let half = gut / 2.0;
        let x0 = pad + s.x * iw + half;
        let y0 = pad + s.y * ih + half;
        let cw = (s.w * iw - gut).max(1.0).round() as u32;
        let ch = (s.h * ih - gut).max(1.0).round() as u32;
        let radius = (cw.min(ch) as f32 * config.radius.clamp(0.0, 25.0) / 100.0).round();

        match images.get(i).and_then(|o| o.as_ref()) {
            Some(img) => {
                let mut view = cover_view(img, slots.get(i).unwrap_or(&CollageSlotState::default()), cw, ch);
                round_corners(&mut view, radius);
                imageops::overlay(&mut canvas, &view, x0.round() as i64, y0.round() as i64);
            }
            None => {
                // 空位：浅灰占位
                let g = if config.bg_color.iter().all(|v| *v > 200) { 236 } else { 70 };
                fill_round(
                    &mut canvas,
                    x0.round() as i32,
                    y0.round() as i32,
                    cw,
                    ch,
                    radius,
                    Rgba([g, g, g + 2, 255]),
                );
            }
        }
    }
    canvas
}

/// 自适应长图：按填入顺序拼接，宽（或高）统一为长边，等比不裁切
fn render_long(config: &CollageConfig, images: &[Option<&DynamicImage>], long_edge: u32) -> RgbaImage {
    let le = long_edge.max(64);
    let bg = Rgba([config.bg_color[0], config.bg_color[1], config.bg_color[2], 255]);
    let pad = (le as f32 * config.outer_pad.clamp(0.0, 12.0) / 100.0).round() as u32;
    let gut = (le as f32 * config.gutter.clamp(0.0, 8.0) / 100.0).round() as u32;
    let pics: Vec<&DynamicImage> = images.iter().filter_map(|o| o.as_ref().copied()).collect();
    if pics.is_empty() {
        return RgbaImage::from_pixel(le, le, bg);
    }
    let vertical = matches!(config.aspect, CollageAspect::LongVertical);
    let inner = le.saturating_sub(pad * 2).max(32);

    // 每张的显示尺寸（等比缩放到统一宽度 / 高度）
    let mut sizes: Vec<(u32, u32)> = Vec::with_capacity(pics.len());
    for img in &pics {
        let (sw, sh) = (img.width().max(1), img.height().max(1));
        if vertical {
            let w = inner;
            let h = ((inner as f64 * sh as f64 / sw as f64).round() as u32).max(1);
            sizes.push((w, h));
        } else {
            let h = inner;
            let w = ((inner as f64 * sw as f64 / sh as f64).round() as u32).max(1);
            sizes.push((w, h));
        }
    }

    let total_main: u32 = if vertical {
        sizes.iter().map(|s| s.1).sum::<u32>() + gut * (pics.len() as u32 - 1)
    } else {
        sizes.iter().map(|s| s.0).sum::<u32>() + gut * (pics.len() as u32 - 1)
    };

    let (cw, ch) = if vertical {
        (inner + pad * 2, total_main.max(1) + pad * 2)
    } else {
        (total_main.max(1) + pad * 2, inner + pad * 2)
    };
    let mut canvas = RgbaImage::from_pixel(cw, ch, bg);

    let radius_pct = config.radius.clamp(0.0, 25.0) / 100.0;
    let mut cursor = pad as i32;
    for (i, img) in pics.iter().enumerate() {
        let (tw, th) = sizes[i];
        let src = img.to_rgba8();
        let scaled = resize_rgba(&src, tw, th);
        let mut view = scaled;
        let radius = (tw.min(th) as f32 * radius_pct).round();
        round_corners(&mut view, radius);
        let (x, y) = if vertical {
            (((cw - tw) / 2) as i32, cursor)
        } else {
            (cursor, ((ch - th) / 2) as i32)
        };
        imageops::overlay(&mut canvas, &view, x as i64, y as i64);
        cursor += if vertical { th as i32 + gut as i32 } else { tw as i32 + gut as i32 };
    }
    canvas
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, Rgba([c[0], c[1], c[2], 255])))
    }

    #[test]
    fn layouts_have_valid_slots() {
        let ls = builtin_layouts();
        assert!(ls.len() >= 10, "至少 10 个版式，实际 {}", ls.len());
        for l in &ls {
            assert!(!l.slots.is_empty(), "{} 没有格子", l.id);
            for s in &l.slots {
                assert!(s.w > 0.0 && s.h > 0.0, "{} 格子尺寸非法", l.id);
                assert!(s.x >= -0.001 && s.y >= -0.001, "{} 格子越界", l.id);
                assert!(s.x + s.w <= 1.001 && s.y + s.h <= 1.001, "{} 格子越界", l.id);
            }
        }
    }

    #[test]
    fn render_grid_2x2() {
        let layout = layout_by_id("c4-grid").unwrap();
        let cfg = CollageConfig::default();
        let slots = vec![CollageSlotState::default(); 4];
        let a = solid(400, 300, [200, 40, 40]);
        let b = solid(400, 300, [40, 160, 60]);
        let c = solid(400, 300, [40, 60, 200]);
        let d = solid(400, 300, [220, 200, 40]);
        let images = vec![Some(&a), Some(&b), Some(&c), Some(&d)];

        let out = render_collage(&layout, &cfg, &slots, &images, 800);
        assert_eq!(out.width(), 800);
        assert_eq!(out.height(), 800);
        // 四个角的像素应该各自不同（四张不同颜色的图被贴进四个格子）
        let corners = [
            *out.get_pixel(60, 60),
            *out.get_pixel(740, 60),
            *out.get_pixel(60, 740),
            *out.get_pixel(740, 740),
        ];
        assert_eq!(corners[0][0], 200);
        assert_eq!(corners[1][1], 160);
        assert_eq!(corners[2][2], 200);
        assert!(corners[3][0] > 150 && corners[3][1] > 150);
        assert!(out.as_raw().iter().any(|v| *v != 255), "图像应有内容");
    }

    #[test]
    fn render_long_vertical() {
        let layout = layout_by_id("long-v").unwrap();
        let cfg = CollageConfig {
            aspect: CollageAspect::LongVertical,
            outer_pad: 0.0,
            gutter: 0.0,
            radius: 0.0,
            ..Default::default()
        };
        let slots = vec![CollageSlotState::default(); 3];
        let a = solid(300, 200, [10, 20, 30]);
        let b = solid(300, 200, [40, 50, 60]);
        let c = solid(300, 200, [70, 80, 90]);
        let images = vec![Some(&a), Some(&b), Some(&c)];

        let out = render_collage(&layout, &cfg, &slots, &images, 900);
        assert_eq!(out.width(), 900);
        // 每张 900x600，三张 = 1800
        assert_eq!(out.height(), 1800);
        assert_eq!(*out.get_pixel(10, 10), Rgba([10, 20, 30, 255]));
        assert_eq!(*out.get_pixel(10, 700), Rgba([40, 50, 60, 255]));
        assert_eq!(*out.get_pixel(10, 1300), Rgba([70, 80, 90, 255]));
    }

    #[test]
    fn render_empty_slots_use_placeholder() {
        let layout = layout_by_id("c2-lr").unwrap();
        let cfg = CollageConfig::default();
        let slots = vec![CollageSlotState::default(); 2];
        let images: Vec<Option<&DynamicImage>> = vec![None, None];
        let out = render_collage(&layout, &cfg, &slots, &images, 600);
        assert_eq!((out.width(), out.height()), (600, 600));
        // 左格中央应是占位灰
        let p = *out.get_pixel(150, 300);
        assert!(p[0] > 200 && p[0] < 250, "占位色 {:?}", p);
    }
}
