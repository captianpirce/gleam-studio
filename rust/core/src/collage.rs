//! 多图拼图：版式定义 + 自由文字/地点标注/彩色表情图层 + 纯渲染。
//!
//! 与单图相框（`render.rs`）完全独立：这里处理「若干矩形格子 + 每格一张图 + 自由叠字与地点标注图层」，
//! 输出一张纯图像（`RgbaImage`）以及每层文字的归一化命中包围盒（供 UI 交互使用）。

pub use ab_glyph::FontArc;
use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use fast_image_resize as fr;
use image::{imageops, DynamicImage, Rgba, RgbaImage};
use imageproc::drawing::draw_text_mut;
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
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollageSlotState {
    pub photo_idx: Option<usize>,
    pub pan: (f32, f32),
    pub zoom: f32,
    pub rot: u8,
}

impl Default for CollageSlotState {
    fn default() -> Self {
        CollageSlotState {
            photo_idx: None,
            pan: (0.0, 0.0),
            zoom: 1.0,
            rot: 0,
        }
    }
}

impl CollageSlotState {
    pub fn reset_view(&mut self) {
        self.pan = (0.0, 0.0);
        self.zoom = 1.0;
        self.rot = 0;
    }
}

// ---------------------------------------------------------------- 自由文字图层（花字风格 + 地点标注 + 彩色表情）

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

impl Default for TextAlign {
    fn default() -> Self {
        TextAlign::Center
    }
}

fn def_max_width() -> f32 {
    0.88
}

/// 旅行配文与花字装饰样式
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CollageTextStyle {
    /// 地点图钉标注：左侧自动绘制立体红色图钉 📍 + 清爽白字投影（打卡地标风格）
    LocationPin {
        pin_color: [u8; 4],
        shadow: bool,
    },
    /// 纯净文字 + 柔和阴影（适合长段旅行配文）
    PlainShadow {
        shadow_color: [u8; 4],
        offset: (f32, f32),
    },
    /// 经典封面描边：粗字 + 外描边 + 可选阴影
    Outline {
        stroke_color: [u8; 4],
        stroke_width: f32,
        shadow: bool,
    },
    /// 圆角高亮色块胶囊（黑底白字 / 奶油黄底黑字等）
    PillBox {
        bg_color: [u8; 4],
        pad_x: f32,
        pad_y: f32,
        radius: f32,
    },
    /// 荧光笔半截下划线
    MarkerUnderline {
        bar_color: [u8; 4],
        height: f32,
    },
    /// 复古胶片时间戳（暖橙色微发光）
    FilmStamp,
}

impl CollageTextStyle {
    pub fn kind_name(&self) -> &'static str {
        match self {
            CollageTextStyle::LocationPin { .. } => "地点标注",
            CollageTextStyle::PlainShadow { .. } => "纯净配文",
            CollageTextStyle::Outline { .. } => "描边花字",
            CollageTextStyle::PillBox { .. } => "高亮胶囊",
            CollageTextStyle::MarkerUnderline { .. } => "荧光笔",
            CollageTextStyle::FilmStamp => "胶片印记",
        }
    }
}

/// 单个自由文字图层（所有坐标与字号均为画布归一化比例，保证预览与 4K 导出完全一致）
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollageTextLayer {
    pub id: u64,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub font_name: Option<String>,
    pub font_size: f32,
    pub rotation_deg: f32,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub vertical: bool,
    pub letter_spacing: f32,
    pub line_height: f32,
    /// 横排最大行宽比例（0.30..0.96，超宽自动换行，避免长配文溢出画面）
    #[serde(default = "def_max_width")]
    pub max_width: f32,
    pub color: [u8; 4],
    pub style: CollageTextStyle,
}

impl CollageTextLayer {
    pub fn new_default(id: u64) -> Self {
        let mut t = text_style_presets()
            .into_iter()
            .next()
            .map(|(_, l)| l)
            .unwrap_or(CollageTextLayer {
                id,
                text: "屯溪老街".to_string(),
                x: 0.5,
                y: 0.42,
                font_name: None,
                font_size: 0.056,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.05,
                line_height: 1.32,
                max_width: 0.88,
                color: [255, 255, 255, 255],
                style: CollageTextStyle::LocationPin {
                    pin_color: [236, 56, 48, 255],
                    shadow: true,
                },
            });
        t.id = id;
        t
    }

    pub fn apply_preset_keep_text(&mut self, preset: &CollageTextLayer) {
        self.font_size = preset.font_size;
        self.align = preset.align;
        self.vertical = preset.vertical;
        self.letter_spacing = preset.letter_spacing;
        self.line_height = preset.line_height;
        self.max_width = preset.max_width;
        self.color = preset.color;
        self.style = preset.style.clone();
    }
}

/// 渲染后回传的文字归一化包围盒（供画布点击命中、选中框和拖拽缩放使用）
#[derive(Clone, Copy, Debug)]
pub struct TextHitBox {
    pub id: u64,
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
}

/// 表情贴纸分类
pub const STICKER_GROUPS: &[&str] = &["心情", "手势", "旅行", "美食", "自然", "日常"];

#[derive(Clone, Copy, Debug)]
pub struct StickerDef {
    pub ch: char,
    pub tag: &'static str,
    pub name: &'static str,
    pub group: &'static str,
}

/// 60 个全彩矢量表情贴纸（内置绘制，不依赖系统 Emoji 字体）
pub const STICKERS: &[StickerDef] = &[
    // ---- 心情 (12) ----
    StickerDef { ch: '😂', tag: "😂", name: "笑哭", group: "心情" },
    StickerDef { ch: '😊', tag: "😊", name: "开心", group: "心情" },
    StickerDef { ch: '😍', tag: "😍", name: "爱了", group: "心情" },
    StickerDef { ch: '😋', tag: "😋", name: "好吃", group: "心情" },
    StickerDef { ch: '😎', tag: "😎", name: "酷", group: "心情" },
    StickerDef { ch: '🥳', tag: "🥳", name: "派对", group: "心情" },
    StickerDef { ch: '🥰', tag: "🥰", name: "甜蜜", group: "心情" },
    StickerDef { ch: '😭', tag: "😭", name: "感动哭", group: "心情" },
    StickerDef { ch: '🤔', tag: "🤔", name: "思考", group: "心情" },
    StickerDef { ch: '😴', tag: "😴", name: "困了", group: "心情" },
    StickerDef { ch: '🤯', tag: "🤯", name: "震撼", group: "心情" },
    StickerDef { ch: '🥺', tag: "🥺", name: "委屈", group: "心情" },
    // ---- 手势 (10) ----
    StickerDef { ch: '👍', tag: "👍", name: "赞", group: "手势" },
    StickerDef { ch: '👏', tag: "👏", name: "鼓掌", group: "手势" },
    StickerDef { ch: '👌', tag: "👌", name: "OK", group: "手势" },
    StickerDef { ch: '✌', tag: "✌️", name: "耶", group: "手势" },
    StickerDef { ch: '🙏', tag: "🙏", name: "感谢", group: "手势" },
    StickerDef { ch: '💪', tag: "💪", name: "加油", group: "手势" },
    StickerDef { ch: '❤', tag: "❤️", name: "爱心", group: "手势" },
    StickerDef { ch: '🔥', tag: "🔥", name: "火热", group: "手势" },
    StickerDef { ch: '✨', tag: "✨", name: "闪光", group: "手势" },
    StickerDef { ch: '💯', tag: "💯", name: "满分", group: "手势" },
    // ---- 旅行 (10) ----
    StickerDef { ch: '📍', tag: "📍", name: "地点图钉", group: "旅行" },
    StickerDef { ch: '✈', tag: "✈️", name: "飞机", group: "旅行" },
    StickerDef { ch: '🚆', tag: "🚆", name: "高铁", group: "旅行" },
    StickerDef { ch: '🚗', tag: "🚗", name: "自驾", group: "旅行" },
    StickerDef { ch: '🏖', tag: "🏖️", name: "海滩", group: "旅行" },
    StickerDef { ch: '🏔', tag: "🏔️", name: "雪山", group: "旅行" },
    StickerDef { ch: '⛺', tag: "⛺", name: "露营", group: "旅行" },
    StickerDef { ch: '🏯', tag: "🏯", name: "古建", group: "旅行" },
    StickerDef { ch: '🧭', tag: "🧭", name: "指南针", group: "旅行" },
    StickerDef { ch: '🗺', tag: "🗺️", name: "地图", group: "旅行" },
    // ---- 美食 (10) ----
    StickerDef { ch: '🍜', tag: "🍜", name: "面条", group: "美食" },
    StickerDef { ch: '☕', tag: "☕", name: "咖啡", group: "美食" },
    StickerDef { ch: '🍵', tag: "🍵", name: "茶饮", group: "美食" },
    StickerDef { ch: '🍰', tag: "🍰", name: "蛋糕", group: "美食" },
    StickerDef { ch: '🍣', tag: "🍣", name: "寿司", group: "美食" },
    StickerDef { ch: '🍔', tag: "🍔", name: "汉堡", group: "美食" },
    StickerDef { ch: '🍕', tag: "🍕", name: "披萨", group: "美食" },
    StickerDef { ch: '🍺', tag: "🍺", name: "干杯", group: "美食" },
    StickerDef { ch: '🍉', tag: "🍉", name: "西瓜", group: "美食" },
    StickerDef { ch: '🍡', tag: "🍡", name: "团子", group: "美食" },
    // ---- 自然 (9) ----
    StickerDef { ch: '☀', tag: "☀️", name: "晴天", group: "自然" },
    StickerDef { ch: '🌙', tag: "🌙", name: "月亮", group: "自然" },
    StickerDef { ch: '⭐', tag: "⭐", name: "星星", group: "自然" },
    StickerDef { ch: '🌈', tag: "🌈", name: "彩虹", group: "自然" },
    StickerDef { ch: '☁', tag: "☁️", name: "多云", group: "自然" },
    StickerDef { ch: '🌧', tag: "🌧️", name: "下雨", group: "自然" },
    StickerDef { ch: '❄', tag: "❄️", name: "雪花", group: "自然" },
    StickerDef { ch: '🌸', tag: "🌸", name: "樱花", group: "自然" },
    StickerDef { ch: '🍁', tag: "🍁", name: "红叶", group: "自然" },
    // ---- 日常 (9) ----
    StickerDef { ch: '📷', tag: "📷", name: "相机", group: "日常" },
    StickerDef { ch: '🎞', tag: "🎞️", name: "胶片", group: "日常" },
    StickerDef { ch: '🎬', tag: "🎬", name: "电影", group: "日常" },
    StickerDef { ch: '🎵', tag: "🎵", name: "音乐", group: "日常" },
    StickerDef { ch: '🎉', tag: "🎉", name: "礼花", group: "日常" },
    StickerDef { ch: '🎁', tag: "🎁", name: "礼物", group: "日常" },
    StickerDef { ch: '💐', tag: "💐", name: "花束", group: "日常" },
    StickerDef { ch: '🐱', tag: "🐱", name: "猫咪", group: "日常" },
    StickerDef { ch: '🐶', tag: "🐶", name: "狗狗", group: "日常" },
];

/// 8 套旅行打卡常用花字与地点标注预设
pub fn text_style_presets() -> Vec<(&'static str, CollageTextLayer)> {
    vec![
        (
            "📍 地点标注",
            CollageTextLayer {
                id: 0,
                text: "屯溪老街".into(),
                x: 0.5,
                y: 0.42,
                font_name: None,
                font_size: 0.056,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.06,
                line_height: 1.30,
                max_width: 0.88,
                color: [255, 255, 255, 255],
                style: CollageTextStyle::LocationPin {
                    pin_color: [236, 56, 48, 255],
                    shadow: true,
                },
            },
        ),
        (
            "旅行配文",
            CollageTextLayer {
                id: 0,
                text: "很有特色，人流适中，舒服👍".into(),
                x: 0.5,
                y: 0.52,
                font_name: None,
                font_size: 0.044,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.04,
                line_height: 1.34,
                max_width: 0.90,
                color: [255, 255, 255, 255],
                style: CollageTextStyle::PlainShadow {
                    shadow_color: [0, 0, 0, 175],
                    offset: (0.04, 0.05),
                },
            },
        ),
        (
            "封面描边",
            CollageTextLayer {
                id: 0,
                text: "今日份光影✨".into(),
                x: 0.5,
                y: 0.16,
                font_name: None,
                font_size: 0.070,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.06,
                line_height: 1.25,
                max_width: 0.88,
                color: [255, 255, 255, 255],
                style: CollageTextStyle::Outline {
                    stroke_color: [26, 22, 20, 255],
                    stroke_width: 0.11,
                    shadow: true,
                },
            },
        ),
        (
            "奶油黄胶囊",
            CollageTextLayer {
                id: 0,
                text: "周末扫街记录📷".into(),
                x: 0.5,
                y: 0.85,
                font_name: None,
                font_size: 0.050,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.05,
                line_height: 1.26,
                max_width: 0.86,
                color: [34, 30, 26, 255],
                style: CollageTextStyle::PillBox {
                    bg_color: [255, 232, 124, 245],
                    pad_x: 0.52,
                    pad_y: 0.26,
                    radius: 0.45,
                },
            },
        ),
        (
            "暗黑胶囊",
            CollageTextLayer {
                id: 0,
                text: "📍 TOKYO · 2026".into(),
                x: 0.5,
                y: 0.86,
                font_name: None,
                font_size: 0.045,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.08,
                line_height: 1.26,
                max_width: 0.86,
                color: [255, 255, 255, 255],
                style: CollageTextStyle::PillBox {
                    bg_color: [18, 18, 22, 220],
                    pad_x: 0.55,
                    pad_y: 0.26,
                    radius: 0.45,
                },
            },
        ),
        (
            "荧光笔标注",
            CollageTextLayer {
                id: 0,
                text: "秋日限定色卡🔥".into(),
                x: 0.5,
                y: 0.18,
                font_name: None,
                font_size: 0.062,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: false,
                letter_spacing: 0.06,
                line_height: 1.28,
                max_width: 0.88,
                color: [255, 255, 255, 255],
                style: CollageTextStyle::MarkerUnderline {
                    bar_color: [255, 105, 0, 215],
                    height: 0.44,
                },
            },
        ),
        (
            "文艺竖排",
            CollageTextLayer {
                id: 0,
                text: "人间烟火\n慢煮时光".into(),
                x: 0.86,
                y: 0.30,
                font_name: None,
                font_size: 0.050,
                rotation_deg: 0.0,
                align: TextAlign::Center,
                vertical: true,
                letter_spacing: 0.14,
                line_height: 1.38,
                max_width: 0.88,
                color: [255, 255, 255, 245],
                style: CollageTextStyle::PlainShadow {
                    shadow_color: [0, 0, 0, 150],
                    offset: (0.05, 0.06),
                },
            },
        ),
        (
            "胶片印记",
            CollageTextLayer {
                id: 0,
                text: "'26 12 08".into(),
                x: 0.82,
                y: 0.92,
                font_name: None,
                font_size: 0.044,
                rotation_deg: 0.0,
                align: TextAlign::Right,
                vertical: false,
                letter_spacing: 0.12,
                line_height: 1.2,
                max_width: 0.86,
                color: [255, 122, 47, 240],
                style: CollageTextStyle::FilmStamp,
            },
        ),
    ]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollageConfig {
    pub aspect: CollageAspect,
    pub outer_pad: f32,
    pub gutter: f32,
    pub radius: f32,
    pub bg_color: [u8; 3],
    #[serde(default)]
    pub text_layers: Vec<CollageTextLayer>,
    /// 外部导入的可商用 PNG/WebP 表情贴纸图层（来自 stickers/ 目录）
    #[serde(default)]
    pub sticker_layers: Vec<CollageStickerLayer>,
}

/// 外部导入的 PNG/WebP 贴纸图层（支持拖拽、缩放、旋转）
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollageStickerLayer {
    pub id: u64,
    pub path: String,
    pub x: f32,
    pub y: f32,
    /// 相对画布宽度的贴纸宽度比例（0.04..0.55）
    pub size: f32,
    pub rotation_deg: f32,
}

impl Default for CollageConfig {
    fn default() -> Self {
        CollageConfig {
            aspect: CollageAspect::Square1x1,
            outer_pad: 2.4,
            gutter: 1.6,
            radius: 2.0,
            bg_color: [255, 255, 255],
            text_layers: Vec::new(),
            sticker_layers: Vec::new(),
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

pub fn builtin_layouts() -> Vec<CollageLayout> {
    vec![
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
        lay("c3-cols", "三列均分", "3 图", vec![
            SlotRect::new(0.0, 0.0, 1.0 / 3.0, 1.0),
            SlotRect::new(1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
            SlotRect::new(2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
        ]),
        lay("c3-rows", "电影三联画", "3 图", vec![
            SlotRect::new(0.0, 0.0, 1.0, 1.0 / 3.0),
            SlotRect::new(0.0, 1.0 / 3.0, 1.0, 1.0 / 3.0),
            SlotRect::new(0.0, 2.0 / 3.0, 1.0, 1.0 / 3.0),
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
        lay("c4-t1-b3", "上大下三", "4 图", vec![
            SlotRect::new(0.0, 0.0, 1.0, 0.62),
            SlotRect::new(0.0, 0.62, 1.0 / 3.0, 0.38),
            SlotRect::new(1.0 / 3.0, 0.62, 1.0 / 3.0, 0.38),
            SlotRect::new(2.0 / 3.0, 0.62, 1.0 / 3.0, 0.38),
        ]),
        lay("c5-mag", "1+4 杂志封面", "5 图", vec![
            SlotRect::new(0.0, 0.0, 0.55, 1.0),
            SlotRect::new(0.55, 0.0, 0.45, 0.25),
            SlotRect::new(0.55, 0.25, 0.45, 0.25),
            SlotRect::new(0.55, 0.50, 0.45, 0.25),
            SlotRect::new(0.55, 0.75, 0.45, 0.25),
        ]),
        lay("c5-story", "2+3 叙事组图", "5 图", vec![
            SlotRect::new(0.0, 0.0, 0.5, 0.55),
            SlotRect::new(0.5, 0.0, 0.5, 0.55),
            SlotRect::new(0.0, 0.55, 1.0 / 3.0, 0.45),
            SlotRect::new(1.0 / 3.0, 0.55, 1.0 / 3.0, 0.45),
            SlotRect::new(2.0 / 3.0, 0.55, 1.0 / 3.0, 0.45),
        ]),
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
        lay("long-v", "竖拼长图", "长图", vec![SlotRect::new(0.0, 0.0, 1.0, 1.0)]),
        lay("long-h", "横拼长图", "长图", vec![SlotRect::new(0.0, 0.0, 1.0, 1.0)]),
    ]
}

pub fn layout_by_id(id: &str) -> Option<CollageLayout> {
    builtin_layouts().into_iter().find(|l| l.id == id)
}

// ---------------------------------------------------------------- 缩放与圆角工具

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

fn cover_view(img: &DynamicImage, st: &CollageSlotState, tw: u32, th: u32) -> RgbaImage {
    let rot = rotate_step(img, st.rot);
    let src = rot.to_rgba8();
    let (sw, sh) = (src.width().max(1) as f32, src.height().max(1) as f32);
    let zoom = st.zoom.clamp(1.0, 4.0);
    let base = (tw as f32 / sw).max(th as f32 / sh);
    let scale = base * zoom;
    let rw = ((sw * scale).round() as u32).max(tw);
    let rh = ((sh * scale).round() as u32).max(th);
    let scaled = resize_rgba(&src, rw, rh);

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

fn round_corners(img: &mut RgbaImage, radius_px: f32) {
    let (w, h) = (img.width(), img.height());
    if radius_px < 0.5 || w < 2 || h < 2 {
        return;
    }
    let r = radius_px.min(w as f32 / 2.0).min(h as f32 / 2.0);
    let ri = (r.ceil() as u32 + 1).min(w / 2).min(h / 2);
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

// ---------------------------------------------------------------- 内置彩色表情 & 系统 Emoji 回退

fn fallback_emoji_font() -> Option<&'static FontArc> {
    static FONT: OnceLock<Option<FontArc>> = OnceLock::new();
    FONT.get_or_init(|| {
        for path in [
            r"C:\Windows\Fonts\seguiemj.ttf",
            r"C:\Windows\Fonts\seguisym.ttf",
            "/system/fonts/NotoColorEmoji.ttf",
            "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        ] {
            if let Ok(buf) = std::fs::read(path) {
                if let Ok(fv) = FontVec::try_from_vec_and_index(buf, 0) {
                    return Some(FontArc::from(fv));
                }
            }
        }
        None
    })
    .as_ref()
}

fn blend_px(img: &mut RgbaImage, x: i32, y: i32, c: Rgba<u8>) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 || c[3] == 0 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    let sa = c[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-4 {
        return;
    }
    for i in 0..3 {
        let v = (c[i] as f32 * sa + dst[i] as f32 * da * (1.0 - sa)) / out_a;
        dst[i] = v.round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn draw_disc(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, c: Rgba<u8>) {
    let x0 = (cx - r - 1.0).floor() as i32;
    let x1 = (cx + r + 1.0).ceil() as i32;
    let y0 = (cy - r - 1.0).floor() as i32;
    let y1 = (cy + r + 1.0).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            if a > 0.01 {
                blend_px(img, x, y, Rgba([c[0], c[1], c[2], (c[3] as f32 * a).round() as u8]));
            }
        }
    }
}

fn draw_capsule(img: &mut RgbaImage, ax: f32, ay: f32, bx: f32, by: f32, r: f32, c: Rgba<u8>) {
    let x0 = (ax.min(bx) - r - 1.0).floor() as i32;
    let x1 = (ax.max(bx) + r + 1.0).ceil() as i32;
    let y0 = (ay.min(by) - r - 1.0).floor() as i32;
    let y1 = (ay.max(by) + r + 1.0).ceil() as i32;
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = (dx * dx + dy * dy).max(1e-5);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let t = (((x as f32 - ax) * dx + (y as f32 - ay) * dy) / len2).clamp(0.0, 1.0);
            let px = ax + t * dx;
            let py = ay + t * dy;
            let d = ((x as f32 - px).powi(2) + (y as f32 - py).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            if a > 0.01 {
                blend_px(img, x, y, Rgba([c[0], c[1], c[2], (c[3] as f32 * a).round() as u8]));
            }
        }
    }
}

/// 绘制立体红图钉 📍（支持自定义主色，用于地点标注及内联 📍 表情）
fn draw_pushpin_icon(img: &mut RgbaImage, x: f32, y: f32, size: f32, pin_color: [u8; 4]) {
    let cx = x + size * 0.50;
    let head_cy = y + size * 0.38;
    let head_r = size * 0.28;
    // 金属针尖（带柔和阴影）
    draw_capsule(
        img,
        cx,
        head_cy + head_r * 0.6,
        cx,
        y + size * 0.94,
        (size * 0.042).max(1.2),
        Rgba([195, 202, 212, pin_color[3]]),
    );
    // 球头底阴影
    draw_disc(
        img,
        cx + size * 0.03,
        head_cy + size * 0.05,
        head_r,
        Rgba([0, 0, 0, (pin_color[3] as f32 * 0.32) as u8]),
    );
    // 红色立体球头
    draw_disc(img, cx, head_cy, head_r, Rgba(pin_color));
    // 左上高光点
    draw_disc(
        img,
        cx - head_r * 0.34,
        head_cy - head_r * 0.34,
        head_r * 0.30,
        Rgba([255, 215, 210, (pin_color[3] as f32 * 0.85) as u8]),
    );
}

fn is_builtin_color_emoji(ch: char) -> bool {
    STICKERS.iter().any(|st| st.ch == ch)
}

/// 供 UI 按钮渲染 48×48 全彩矢量贴纸预览（与成品渲染共用同一套代码，所见即所得）
pub fn render_sticker_rgba(ch: char, size: u32) -> Option<RgbaImage> {
    let sz = size.max(16);
    let mut img = RgbaImage::from_pixel(sz, sz, Rgba([0, 0, 0, 0]));
    if draw_builtin_emoji(&mut img, 0.0, 0.0, sz as f32, ch, 255) {
        Some(img)
    } else {
        None
    }
}

fn draw_box(img: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgba<u8>) {
    let (ax, bx) = (x0.min(x1).floor() as i32, x0.max(x1).ceil() as i32);
    let (ay, by) = (y0.min(y1).floor() as i32, y0.max(y1).ceil() as i32);
    for y in ay..=by {
        for x in ax..=bx {
            blend_px(img, x, y, c);
        }
    }
}

fn draw_tri(img: &mut RgbaImage, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), c: Rgba<u8>) {
    let min_x = p0.0.min(p1.0).min(p2.0).floor() as i32;
    let max_x = p0.0.max(p1.0).max(p2.0).ceil() as i32;
    let min_y = p0.1.min(p1.1).min(p2.1).floor() as i32;
    let max_y = p0.1.max(p1.1).max(p2.1).ceil() as i32;
    let edge = |a: (f32, f32), b: (f32, f32), p: (f32, f32)| -> f32 {
        (p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)
    };
    let area = edge(p0, p1, p2);
    if area.abs() < 1e-4 {
        return;
    }
    let sign = if area > 0.0 { 1.0 } else { -1.0 };
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let pt = (x as f32 + 0.5, y as f32 + 0.5);
            if edge(p0, p1, pt) * sign >= 0.0
                && edge(p1, p2, pt) * sign >= 0.0
                && edge(p2, p0, pt) * sign >= 0.0
            {
                blend_px(img, x, y, c);
            }
        }
    }
}

/// 绘制全部 60 个内置全彩表情贴纸（支持任意分辨率矢量渲染）
fn draw_builtin_emoji(img: &mut RgbaImage, x: f32, y: f32, size: f32, ch: char, alpha: u8) -> bool {
    let a = alpha;
    let cx = x + size * 0.5;
    let cy = y + size * 0.52;
    let r = size * 0.40;
    let face_y = Rgba([255, 208, 48, a]);
    let ink = Rgba([88, 52, 22, a]);
    let white = Rgba([255, 255, 255, a]);
    let red = Rgba([238, 52, 66, a]);
    let pink = Rgba([255, 134, 158, a]);
    let blue = Rgba([64, 174, 255, a]);
    let gold = Rgba([255, 198, 52, a]);
    let green = Rgba([72, 194, 112, a]);

    match ch {
        // ==================== 心情 (12) ====================
        '😂' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_capsule(img, cx - r * 0.52, cy + r * 0.02, cx - r * 0.88, cy + r * 0.34, r * 0.16, blue);
            draw_capsule(img, cx + r * 0.52, cy + r * 0.02, cx + r * 0.88, cy + r * 0.34, r * 0.16, blue);
            draw_capsule(img, cx - r * 0.48, cy - r * 0.12, cx - r * 0.20, cy - r * 0.24, r * 0.08, ink);
            draw_capsule(img, cx + r * 0.20, cy - r * 0.24, cx + r * 0.48, cy - r * 0.12, r * 0.08, ink);
            draw_disc(img, cx, cy + r * 0.28, r * 0.32, ink);
            draw_capsule(img, cx - r * 0.28, cy + r * 0.10, cx + r * 0.28, cy + r * 0.10, r * 0.08, white);
            draw_disc(img, cx, cy + r * 0.44, r * 0.18, Rgba([240, 90, 100, a]));
            true
        }
        '😊' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_disc(img, cx - r * 0.52, cy + r * 0.12, r * 0.18, Rgba([255, 128, 120, (a as f32 * 0.65) as u8]));
            draw_disc(img, cx + r * 0.52, cy + r * 0.12, r * 0.18, Rgba([255, 128, 120, (a as f32 * 0.65) as u8]));
            draw_capsule(img, cx - r * 0.44, cy - r * 0.14, cx - r * 0.20, cy - r * 0.22, r * 0.08, ink);
            draw_capsule(img, cx + r * 0.20, cy - r * 0.22, cx + r * 0.44, cy - r * 0.14, r * 0.08, ink);
            draw_capsule(img, cx - r * 0.32, cy + r * 0.24, cx, cy + r * 0.38, r * 0.08, ink);
            draw_capsule(img, cx, cy + r * 0.38, cx + r * 0.32, cy + r * 0.24, r * 0.08, ink);
            true
        }
        '😍' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_disc(img, cx - r * 0.34, cy - r * 0.12, r * 0.22, red);
            draw_disc(img, cx + r * 0.34, cy - r * 0.12, r * 0.22, red);
            draw_capsule(img, cx - r * 0.30, cy + r * 0.30, cx + r * 0.30, cy + r * 0.30, r * 0.10, ink);
            true
        }
        '😋' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_disc(img, cx - r * 0.32, cy - r * 0.12, r * 0.10, ink);
            draw_disc(img, cx + r * 0.32, cy - r * 0.12, r * 0.10, ink);
            draw_capsule(img, cx - r * 0.32, cy + r * 0.22, cx + r * 0.32, cy + r * 0.22, r * 0.08, ink);
            draw_disc(img, cx + r * 0.16, cy + r * 0.38, r * 0.18, pink);
            true
        }
        '😎' => {
            draw_disc(img, cx, cy, r, face_y);
            let glass = Rgba([28, 30, 36, a]);
            draw_capsule(img, cx - r * 0.68, cy - r * 0.14, cx - r * 0.12, cy - r * 0.14, r * 0.18, glass);
            draw_capsule(img, cx + r * 0.12, cy - r * 0.14, cx + r * 0.68, cy - r * 0.14, r * 0.18, glass);
            draw_capsule(img, cx - r * 0.14, cy - r * 0.18, cx + r * 0.14, cy - r * 0.18, r * 0.06, glass);
            draw_capsule(img, cx - r * 0.24, cy + r * 0.32, cx + r * 0.28, cy + r * 0.26, r * 0.08, ink);
            true
        }
        '🥳' => {
            draw_disc(img, cx, cy + r * 0.08, r * 0.92, face_y);
            draw_tri(img, (cx - r * 0.45, cy - r * 0.55), (cx + r * 0.15, cy - r * 0.65), (cx - r * 0.28, cy - r * 1.25), blue);
            draw_disc(img, cx - r * 0.28, cy - r * 1.22, r * 0.14, pink);
            draw_disc(img, cx - r * 0.30, cy - r * 0.06, r * 0.09, ink);
            draw_disc(img, cx + r * 0.30, cy - r * 0.06, r * 0.09, ink);
            draw_capsule(img, cx + r * 0.08, cy + r * 0.32, cx + r * 0.72, cy + r * 0.42, r * 0.11, red);
            true
        }
        '🥰' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_capsule(img, cx - r * 0.42, cy - r * 0.12, cx - r * 0.18, cy - r * 0.20, r * 0.07, ink);
            draw_capsule(img, cx + r * 0.18, cy - r * 0.20, cx + r * 0.42, cy - r * 0.12, r * 0.07, ink);
            draw_capsule(img, cx - r * 0.22, cy + r * 0.26, cx + r * 0.22, cy + r * 0.26, r * 0.08, ink);
            draw_disc(img, cx - r * 0.72, cy - r * 0.55, r * 0.18, red);
            draw_disc(img, cx + r * 0.76, cy - r * 0.45, r * 0.16, pink);
            draw_disc(img, cx + r * 0.65, cy + r * 0.58, r * 0.18, red);
            true
        }
        '😭' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_capsule(img, cx - r * 0.34, cy - r * 0.06, cx - r * 0.34, cy + r * 0.72, r * 0.14, blue);
            draw_capsule(img, cx + r * 0.34, cy - r * 0.06, cx + r * 0.34, cy + r * 0.72, r * 0.14, blue);
            draw_capsule(img, cx - r * 0.48, cy - r * 0.16, cx - r * 0.18, cy - r * 0.16, r * 0.07, ink);
            draw_capsule(img, cx + r * 0.18, cy - r * 0.16, cx + r * 0.48, cy - r * 0.16, r * 0.07, ink);
            draw_disc(img, cx, cy + r * 0.34, r * 0.22, ink);
            true
        }
        '🤔' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_disc(img, cx - r * 0.30, cy - r * 0.14, r * 0.10, ink);
            draw_disc(img, cx + r * 0.30, cy - r * 0.18, r * 0.10, ink);
            draw_capsule(img, cx - r * 0.24, cy + r * 0.22, cx + r * 0.24, cy + r * 0.16, r * 0.07, ink);
            draw_capsule(img, cx - r * 0.35, cy + r * 0.62, cx + r * 0.15, cy + r * 0.52, r * 0.16, Rgba([232, 168, 32, a]));
            true
        }
        '😴' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_capsule(img, cx - r * 0.44, cy - r * 0.06, cx - r * 0.16, cy - r * 0.06, r * 0.07, ink);
            draw_capsule(img, cx + r * 0.16, cy - r * 0.06, cx + r * 0.44, cy - r * 0.06, r * 0.07, ink);
            draw_disc(img, cx, cy + r * 0.30, r * 0.16, ink);
            draw_capsule(img, cx + r * 0.42, cy - r * 0.72, cx + r * 0.80, cy - r * 0.72, r * 0.07, blue);
            draw_capsule(img, cx + r * 0.80, cy - r * 0.72, cx + r * 0.42, cy - r * 0.42, r * 0.07, blue);
            draw_capsule(img, cx + r * 0.42, cy - r * 0.42, cx + r * 0.80, cy - r * 0.42, r * 0.07, blue);
            true
        }
        '🤯' => {
            draw_disc(img, cx, cy + r * 0.12, r * 0.88, face_y);
            draw_disc(img, cx, cy - r * 0.66, r * 0.42, Rgba([255, 118, 42, a]));
            draw_disc(img, cx - r * 0.38, cy - r * 0.62, r * 0.28, Rgba([255, 178, 66, a]));
            draw_disc(img, cx + r * 0.38, cy - r * 0.62, r * 0.28, Rgba([255, 178, 66, a]));
            draw_disc(img, cx - r * 0.28, cy + r * 0.02, r * 0.10, ink);
            draw_disc(img, cx + r * 0.28, cy + r * 0.02, r * 0.10, ink);
            draw_disc(img, cx, cy + r * 0.44, r * 0.22, ink);
            true
        }
        '🥺' => {
            draw_disc(img, cx, cy, r, face_y);
            draw_disc(img, cx - r * 0.32, cy - r * 0.06, r * 0.22, ink);
            draw_disc(img, cx + r * 0.32, cy - r * 0.06, r * 0.22, ink);
            draw_disc(img, cx - r * 0.38, cy - r * 0.12, r * 0.09, white);
            draw_disc(img, cx + r * 0.26, cy - r * 0.12, r * 0.09, white);
            draw_capsule(img, cx - r * 0.20, cy + r * 0.40, cx + r * 0.20, cy + r * 0.40, r * 0.07, ink);
            true
        }
        // ==================== 手势 (10) ====================
        '👍' => {
            let shade = Rgba([226, 158, 28, a]);
            let cuff = Rgba([66, 133, 244, a]);
            draw_capsule(img, x + size * 0.16, y + size * 0.52, x + size * 0.16, y + size * 0.84, size * 0.10, cuff);
            draw_capsule(img, x + size * 0.38, y + size * 0.52, x + size * 0.72, y + size * 0.52, size * 0.14, gold);
            draw_capsule(img, x + size * 0.38, y + size * 0.66, x + size * 0.70, y + size * 0.66, size * 0.13, gold);
            draw_capsule(img, x + size * 0.38, y + size * 0.79, x + size * 0.64, y + size * 0.79, size * 0.11, shade);
            draw_capsule(img, x + size * 0.44, y + size * 0.48, x + size * 0.52, y + size * 0.18, size * 0.11, gold);
            true
        }
        '👏' => {
            draw_capsule(img, x + size * 0.28, y + size * 0.78, x + size * 0.52, y + size * 0.30, size * 0.14, gold);
            draw_capsule(img, x + size * 0.50, y + size * 0.78, x + size * 0.74, y + size * 0.34, size * 0.14, Rgba([238, 172, 34, a]));
            true
        }
        '👌' => {
            draw_disc(img, cx - r * 0.18, cy + r * 0.20, r * 0.46, gold);
            draw_disc(img, cx - r * 0.22, cy + r * 0.20, r * 0.20, Rgba([0, 0, 0, 0]));
            draw_capsule(img, cx + r * 0.05, cy - r * 0.05, cx + r * 0.22, cy - r * 0.78, r * 0.16, gold);
            draw_capsule(img, cx + r * 0.28, cy, cx + r * 0.56, cy - r * 0.62, r * 0.15, gold);
            draw_capsule(img, cx + r * 0.44, cy + r * 0.16, cx + r * 0.78, cy - r * 0.28, r * 0.14, gold);
            true
        }
        '✌' => {
            draw_disc(img, cx, cy + r * 0.34, r * 0.48, gold);
            draw_capsule(img, cx - r * 0.18, cy + r * 0.12, cx - r * 0.48, cy - r * 0.80, r * 0.18, gold);
            draw_capsule(img, cx + r * 0.18, cy + r * 0.12, cx + r * 0.48, cy - r * 0.80, r * 0.18, gold);
            true
        }
        '🙏' => {
            draw_tri(img, (cx, cy - r * 0.85), (cx - r * 0.58, cy + r * 0.78), (cx - r * 0.05, cy + r * 0.78), gold);
            draw_tri(img, (cx, cy - r * 0.85), (cx + r * 0.05, cy + r * 0.78), (cx + r * 0.58, cy + r * 0.78), Rgba([238, 172, 34, a]));
            draw_capsule(img, cx - r * 0.45, cy + r * 0.78, cx + r * 0.45, cy + r * 0.78, r * 0.14, blue);
            true
        }
        '💪' => {
            draw_capsule(img, x + size * 0.22, y + size * 0.72, x + size * 0.66, y + size * 0.72, size * 0.16, gold);
            draw_disc(img, x + size * 0.46, y + size * 0.58, size * 0.18, gold);
            draw_capsule(img, x + size * 0.66, y + size * 0.72, x + size * 0.74, y + size * 0.30, size * 0.13, gold);
            draw_disc(img, x + size * 0.68, y + size * 0.26, size * 0.12, Rgba([236, 168, 30, a]));
            true
        }
        '❤' => {
            let hr = size * 0.22;
            draw_disc(img, cx - hr * 0.85, cy - hr * 0.45, hr, red);
            draw_disc(img, cx + hr * 0.85, cy - hr * 0.45, hr, red);
            draw_tri(img, (cx - hr * 1.65, cy - hr * 0.15), (cx + hr * 1.65, cy - hr * 0.15), (cx, cy + hr * 1.65), red);
            true
        }
        '🔥' => {
            let fr = size * 0.34;
            draw_disc(img, cx, cy + fr * 0.22, fr, Rgba([255, 92, 24, a]));
            draw_capsule(img, cx, cy + fr * 0.15, cx, cy - fr * 0.95, fr * 0.46, Rgba([255, 118, 28, a]));
            draw_disc(img, cx, cy + fr * 0.32, fr * 0.56, Rgba([255, 212, 56, a]));
            true
        }
        '✨' => {
            let sr = size * 0.32;
            draw_capsule(img, cx - sr, cy, cx + sr, cy, size * 0.06, gold);
            draw_capsule(img, cx, cy - sr, cx, cy + sr, size * 0.06, gold);
            draw_disc(img, cx + sr * 0.72, cy - sr * 0.72, size * 0.09, Rgba([255, 240, 150, a]));
            true
        }
        '💯' => {
            draw_capsule(img, x + size * 0.18, cy - size * 0.20, x + size * 0.18, cy + size * 0.20, size * 0.055, red);
            draw_disc(img, x + size * 0.46, cy, size * 0.15, red);
            draw_disc(img, x + size * 0.78, cy, size * 0.15, red);
            draw_capsule(img, x + size * 0.16, y + size * 0.84, x + size * 0.84, y + size * 0.84, size * 0.04, red);
            true
        }
        // ==================== 旅行 (10) ====================
        '📍' => {
            draw_pushpin_icon(img, x, y + size * 0.04, size, [236, 56, 48, a]);
            true
        }
        '✈' => {
            draw_capsule(img, x + size * 0.18, cy + size * 0.18, x + size * 0.82, cy - size * 0.22, size * 0.08, blue);
            draw_capsule(img, x + size * 0.26, cy - size * 0.14, x + size * 0.72, cy + size * 0.24, size * 0.06, blue);
            true
        }
        '🚆' => {
            draw_capsule(img, cx, y + size * 0.28, cx, y + size * 0.72, size * 0.24, Rgba([225, 232, 240, a]));
            draw_box(img, cx - size * 0.18, y + size * 0.30, cx + size * 0.18, y + size * 0.50, blue);
            draw_disc(img, cx - size * 0.12, y + size * 0.68, size * 0.055, gold);
            draw_disc(img, cx + size * 0.12, y + size * 0.68, size * 0.055, gold);
            true
        }
        '🚗' => {
            draw_capsule(img, x + size * 0.20, cy + size * 0.12, x + size * 0.80, cy + size * 0.12, size * 0.14, red);
            draw_capsule(img, x + size * 0.32, cy - size * 0.06, x + size * 0.68, cy - size * 0.06, size * 0.12, red);
            draw_box(img, x + size * 0.34, cy - size * 0.12, x + size * 0.66, cy, Rgba([196, 232, 255, a]));
            draw_disc(img, x + size * 0.28, cy + size * 0.24, size * 0.10, Rgba([40, 42, 46, a]));
            draw_disc(img, x + size * 0.72, cy + size * 0.24, size * 0.10, Rgba([40, 42, 46, a]));
            true
        }
        '🏖' => {
            draw_capsule(img, x + size * 0.14, y + size * 0.78, x + size * 0.86, y + size * 0.78, size * 0.12, Rgba([244, 212, 134, a]));
            draw_capsule(img, cx, y + size * 0.72, cx, y + size * 0.32, size * 0.035, Rgba([150, 100, 56, a]));
            draw_tri(img, (x + size * 0.18, y + size * 0.42), (x + size * 0.82, y + size * 0.42), (cx, y + size * 0.18), red);
            draw_disc(img, x + size * 0.78, y + size * 0.22, size * 0.10, gold);
            true
        }
        '🏔' => {
            draw_tri(img, (x + size * 0.10, y + size * 0.84), (x + size * 0.90, y + size * 0.84), (cx, y + size * 0.18), Rgba([116, 132, 152, a]));
            draw_tri(img, (cx - size * 0.16, y + size * 0.44), (cx + size * 0.16, y + size * 0.44), (cx, y + size * 0.18), white);
            true
        }
        '⛺' => {
            draw_tri(img, (x + size * 0.14, y + size * 0.84), (x + size * 0.86, y + size * 0.84), (cx, y + size * 0.22), Rgba([255, 138, 56, a]));
            draw_tri(img, (cx - size * 0.14, y + size * 0.84), (cx + size * 0.14, y + size * 0.84), (cx, y + size * 0.48), Rgba([56, 44, 40, a]));
            true
        }
        '🏯' => {
            draw_box(img, x + size * 0.26, y + size * 0.54, x + size * 0.74, y + size * 0.84, Rgba([235, 226, 210, a]));
            draw_tri(img, (x + size * 0.14, y + size * 0.56), (x + size * 0.86, y + size * 0.56), (cx, y + size * 0.36), Rgba([58, 72, 92, a]));
            draw_tri(img, (x + size * 0.24, y + size * 0.38), (x + size * 0.76, y + size * 0.38), (cx, y + size * 0.18), red);
            true
        }
        '🧭' => {
            draw_disc(img, cx, cy, r * 0.92, Rgba([218, 178, 96, a]));
            draw_disc(img, cx, cy, r * 0.74, white);
            draw_tri(img, (cx - r * 0.18, cy), (cx + r * 0.18, cy), (cx + r * 0.42, cy - r * 0.48), red);
            draw_tri(img, (cx - r * 0.18, cy), (cx + r * 0.18, cy), (cx - r * 0.42, cy + r * 0.48), blue);
            true
        }
        '🗺' => {
            draw_box(img, x + size * 0.14, y + size * 0.22, x + size * 0.86, y + size * 0.80, Rgba([242, 232, 200, a]));
            draw_capsule(img, x + size * 0.24, y + size * 0.62, x + size * 0.52, y + size * 0.40, size * 0.05, green);
            draw_capsule(img, x + size * 0.52, y + size * 0.40, x + size * 0.76, y + size * 0.56, size * 0.05, blue);
            draw_disc(img, x + size * 0.64, y + size * 0.36, size * 0.08, red);
            true
        }
        // ==================== 美食 (10) ====================
        '🍜' => {
            draw_disc(img, cx, cy + size * 0.10, size * 0.34, Rgba([235, 82, 58, a]));
            draw_capsule(img, x + size * 0.22, cy - size * 0.02, x + size * 0.78, cy - size * 0.02, size * 0.12, Rgba([255, 232, 168, a]));
            draw_capsule(img, x + size * 0.36, y + size * 0.22, x + size * 0.84, y + size * 0.34, size * 0.035, Rgba([130, 82, 42, a]));
            true
        }
        '☕' => {
            draw_capsule(img, cx - size * 0.04, y + size * 0.44, cx - size * 0.04, y + size * 0.72, size * 0.24, white);
            draw_capsule(img, x + size * 0.28, y + size * 0.42, x + size * 0.64, y + size * 0.42, size * 0.08, Rgba([116, 72, 42, a]));
            draw_disc(img, x + size * 0.76, y + size * 0.58, size * 0.10, white);
            true
        }
        '🍵' => {
            draw_disc(img, cx, cy + size * 0.12, size * 0.32, Rgba([235, 238, 228, a]));
            draw_capsule(img, x + size * 0.26, cy, x + size * 0.74, cy, size * 0.10, green);
            true
        }
        '🍰' => {
            draw_tri(img, (x + size * 0.18, y + size * 0.78), (x + size * 0.84, y + size * 0.78), (x + size * 0.78, y + size * 0.36), Rgba([255, 236, 186, a]));
            draw_capsule(img, x + size * 0.22, y + size * 0.62, x + size * 0.80, y + size * 0.62, size * 0.045, pink);
            draw_disc(img, cx + size * 0.06, y + size * 0.34, size * 0.11, red);
            true
        }
        '🍣' => {
            draw_capsule(img, x + size * 0.24, cy + size * 0.12, x + size * 0.76, cy + size * 0.12, size * 0.16, white);
            draw_capsule(img, x + size * 0.20, cy - size * 0.04, x + size * 0.80, cy - size * 0.04, size * 0.12, Rgba([255, 118, 72, a]));
            true
        }
        '🍔' => {
            draw_capsule(img, x + size * 0.22, y + size * 0.38, x + size * 0.78, y + size * 0.38, size * 0.14, Rgba([236, 174, 82, a]));
            draw_capsule(img, x + size * 0.18, y + size * 0.54, x + size * 0.82, y + size * 0.54, size * 0.06, green);
            draw_capsule(img, x + size * 0.20, y + size * 0.64, x + size * 0.80, y + size * 0.64, size * 0.08, Rgba([128, 66, 36, a]));
            draw_capsule(img, x + size * 0.22, y + size * 0.76, x + size * 0.78, y + size * 0.76, size * 0.08, Rgba([236, 174, 82, a]));
            true
        }
        '🍕' => {
            draw_tri(img, (x + size * 0.20, y + size * 0.26), (x + size * 0.82, y + size * 0.34), (x + size * 0.44, y + size * 0.88), gold);
            draw_capsule(img, x + size * 0.20, y + size * 0.26, x + size * 0.82, y + size * 0.34, size * 0.07, Rgba([214, 146, 62, a]));
            draw_disc(img, cx - size * 0.02, cy, size * 0.08, red);
            draw_disc(img, cx + size * 0.12, cy + size * 0.14, size * 0.07, red);
            true
        }
        '🍺' => {
            draw_box(img, x + size * 0.26, y + size * 0.34, x + size * 0.70, y + size * 0.84, gold);
            draw_capsule(img, x + size * 0.26, y + size * 0.32, x + size * 0.70, y + size * 0.32, size * 0.11, white);
            draw_capsule(img, x + size * 0.74, y + size * 0.46, x + size * 0.74, y + size * 0.72, size * 0.06, white);
            true
        }
        '🍉' => {
            draw_tri(img, (x + size * 0.16, y + size * 0.66), (x + size * 0.84, y + size * 0.66), (cx, y + size * 0.20), red);
            draw_capsule(img, x + size * 0.16, y + size * 0.70, x + size * 0.84, y + size * 0.70, size * 0.07, green);
            draw_disc(img, cx - size * 0.08, cy, size * 0.035, ink);
            draw_disc(img, cx + size * 0.08, cy + size * 0.04, size * 0.035, ink);
            true
        }
        '🍡' => {
            draw_capsule(img, x + size * 0.22, y + size * 0.82, x + size * 0.78, y + size * 0.22, size * 0.03, Rgba([160, 120, 74, a]));
            draw_disc(img, x + size * 0.36, y + size * 0.66, size * 0.14, green);
            draw_disc(img, cx, cy, size * 0.14, white);
            draw_disc(img, x + size * 0.64, y + size * 0.34, size * 0.14, pink);
            true
        }
        // ==================== 自然 (9) ====================
        '☀' => {
            let sr = size * 0.22;
            draw_disc(img, cx, cy, sr, gold);
            for k in 0..8 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                draw_capsule(
                    img,
                    cx + ang.cos() * sr * 1.35,
                    cy + ang.sin() * sr * 1.35,
                    cx + ang.cos() * sr * 1.85,
                    cy + ang.sin() * sr * 1.85,
                    (size * 0.04).max(1.0),
                    gold,
                );
            }
            true
        }
        '🌙' => {
            let mr = size * 0.34;
            draw_disc(img, cx, cy, mr, Rgba([255, 216, 78, a]));
            draw_disc(img, cx + mr * 0.42, cy - mr * 0.20, mr * 0.82, Rgba([32, 36, 48, (a as f32 * 0.85) as u8]));
            true
        }
        '⭐' => {
            let sr = size * 0.36;
            for k in 0..5 {
                let a0 = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0;
                let a1 = a0 + std::f32::consts::TAU / 10.0;
                let a2 = a0 - std::f32::consts::TAU / 10.0;
                draw_tri(
                    img,
                    (cx, cy),
                    (cx + a0.cos() * sr, cy + a0.sin() * sr),
                    (cx + a1.cos() * sr * 0.45, cy + a1.sin() * sr * 0.45),
                    gold,
                );
                draw_tri(
                    img,
                    (cx, cy),
                    (cx + a0.cos() * sr, cy + a0.sin() * sr),
                    (cx + a2.cos() * sr * 0.45, cy + a2.sin() * sr * 0.45),
                    gold,
                );
            }
            true
        }
        '🌈' => {
            for (ri, col) in [(0.38f32, red), (0.31, gold), (0.24, green), (0.17, blue)] {
                let rad = size * ri;
                for k in 0..16 {
                    let ang = std::f32::consts::PI + k as f32 * std::f32::consts::PI / 15.0;
                    draw_disc(img, cx + ang.cos() * rad, cy + size * 0.16 + ang.sin() * rad, size * 0.045, col);
                }
            }
            true
        }
        '☁' => {
            let cl = Rgba([232, 238, 246, a]);
            draw_disc(img, cx - size * 0.18, cy + size * 0.06, size * 0.18, cl);
            draw_disc(img, cx, cy - size * 0.04, size * 0.22, cl);
            draw_disc(img, cx + size * 0.20, cy + size * 0.06, size * 0.16, cl);
            draw_capsule(img, cx - size * 0.20, cy + size * 0.14, cx + size * 0.22, cy + size * 0.14, size * 0.10, cl);
            true
        }
        '🌧' => {
            let cl = Rgba([180, 194, 212, a]);
            draw_disc(img, cx - size * 0.16, cy - size * 0.06, size * 0.16, cl);
            draw_disc(img, cx + size * 0.04, cy - size * 0.12, size * 0.20, cl);
            draw_disc(img, cx + size * 0.20, cy - size * 0.04, size * 0.14, cl);
            for dx in [-0.16f32, 0.0, 0.16] {
                draw_capsule(img, cx + dx * size, cy + size * 0.14, cx + (dx - 0.06) * size, cy + size * 0.34, size * 0.035, blue);
            }
            true
        }
        '❄' => {
            let ice = Rgba([138, 216, 255, a]);
            let sr = size * 0.34;
            for k in 0..3 {
                let a0 = k as f32 * std::f32::consts::FRAC_PI_3;
                draw_capsule(img, cx - a0.cos() * sr, cy - a0.sin() * sr, cx + a0.cos() * sr, cy + a0.sin() * sr, size * 0.04, ice);
            }
            draw_disc(img, cx, cy, size * 0.09, white);
            true
        }
        '🌸' => {
            let pr = size * 0.22;
            for k in 0..5 {
                let ang = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0;
                draw_disc(img, cx + ang.cos() * pr * 0.85, cy + ang.sin() * pr * 0.85, pr * 0.65, pink);
            }
            draw_disc(img, cx, cy, size * 0.10, gold);
            true
        }
        '🍁' => {
            let maple = Rgba([226, 74, 34, a]);
            draw_tri(img, (cx - size * 0.28, cy + size * 0.14), (cx + size * 0.28, cy + size * 0.14), (cx, cy - size * 0.34), maple);
            draw_tri(img, (cx, cy + size * 0.18), (cx - size * 0.36, cy - size * 0.04), (cx - size * 0.16, cy - size * 0.20), maple);
            draw_tri(img, (cx, cy + size * 0.18), (cx + size * 0.36, cy - size * 0.04), (cx + size * 0.16, cy - size * 0.20), maple);
            draw_capsule(img, cx, cy + size * 0.14, cx, cy + size * 0.38, size * 0.035, Rgba([132, 62, 28, a]));
            true
        }
        // ==================== 日常 (9) ====================
        '📷' => {
            let body = Rgba([44, 48, 56, a]);
            draw_capsule(img, x + size * 0.22, cy, x + size * 0.78, cy, size * 0.24, body);
            draw_disc(img, cx, cy, size * 0.17, Rgba([210, 220, 232, a]));
            draw_disc(img, cx, cy, size * 0.10, Rgba([38, 120, 210, a]));
            draw_disc(img, x + size * 0.72, cy - size * 0.12, size * 0.045, Rgba([255, 90, 60, a]));
            true
        }
        '🎞' => {
            draw_box(img, x + size * 0.14, y + size * 0.24, x + size * 0.86, y + size * 0.78, Rgba([38, 40, 46, a]));
            draw_box(img, x + size * 0.28, y + size * 0.34, x + size * 0.72, y + size * 0.68, Rgba([255, 198, 92, a]));
            for dx in [0.22f32, 0.42, 0.62, 0.78] {
                draw_disc(img, x + size * dx, y + size * 0.29, size * 0.03, white);
                draw_disc(img, x + size * dx, y + size * 0.73, size * 0.03, white);
            }
            true
        }
        '🎬' => {
            draw_box(img, x + size * 0.18, y + size * 0.38, x + size * 0.82, y + size * 0.82, Rgba([42, 46, 54, a]));
            draw_capsule(img, x + size * 0.18, y + size * 0.34, x + size * 0.82, y + size * 0.24, size * 0.08, white);
            draw_capsule(img, x + size * 0.26, y + size * 0.54, x + size * 0.74, y + size * 0.54, size * 0.03, white);
            true
        }
        '🎵' => {
            let purple = Rgba([162, 92, 255, a]);
            draw_disc(img, x + size * 0.34, y + size * 0.74, size * 0.11, purple);
            draw_disc(img, x + size * 0.68, y + size * 0.68, size * 0.11, purple);
            draw_capsule(img, x + size * 0.42, y + size * 0.72, x + size * 0.42, y + size * 0.28, size * 0.04, purple);
            draw_capsule(img, x + size * 0.76, y + size * 0.66, x + size * 0.76, y + size * 0.22, size * 0.04, purple);
            draw_capsule(img, x + size * 0.42, y + size * 0.28, x + size * 0.76, y + size * 0.22, size * 0.06, purple);
            true
        }
        '🎉' => {
            draw_capsule(img, x + size * 0.22, y + size * 0.82, x + size * 0.62, y + size * 0.38, size * 0.14, Rgba([255, 168, 42, a]));
            draw_disc(img, x + size * 0.76, y + size * 0.22, size * 0.08, red);
            draw_disc(img, x + size * 0.46, y + size * 0.18, size * 0.07, blue);
            draw_disc(img, x + size * 0.82, y + size * 0.48, size * 0.07, green);
            true
        }
        '🎁' => {
            draw_box(img, x + size * 0.20, y + size * 0.38, x + size * 0.80, y + size * 0.84, red);
            draw_capsule(img, cx, y + size * 0.38, cx, y + size * 0.84, size * 0.06, gold);
            draw_capsule(img, x + size * 0.20, y + size * 0.56, x + size * 0.80, y + size * 0.56, size * 0.06, gold);
            draw_disc(img, cx - size * 0.10, y + size * 0.32, size * 0.09, gold);
            draw_disc(img, cx + size * 0.10, y + size * 0.32, size * 0.09, gold);
            true
        }
        '💐' => {
            draw_tri(img, (x + size * 0.30, y + size * 0.52), (x + size * 0.70, y + size * 0.52), (cx, y + size * 0.88), Rgba([238, 212, 174, a]));
            draw_disc(img, cx - size * 0.14, y + size * 0.38, size * 0.13, pink);
            draw_disc(img, cx + size * 0.14, y + size * 0.38, size * 0.13, red);
            draw_disc(img, cx, y + size * 0.28, size * 0.13, gold);
            true
        }
        '🐱' => {
            draw_tri(img, (cx - r * 0.82, cy - r * 0.15), (cx - r * 0.22, cy - r * 0.68), (cx - r * 0.76, cy - r * 0.96), gold);
            draw_tri(img, (cx + r * 0.82, cy - r * 0.15), (cx + r * 0.22, cy - r * 0.68), (cx + r * 0.76, cy - r * 0.96), gold);
            draw_disc(img, cx, cy + r * 0.08, r * 0.84, gold);
            draw_disc(img, cx - r * 0.30, cy - r * 0.02, r * 0.10, ink);
            draw_disc(img, cx + r * 0.30, cy - r * 0.02, r * 0.10, ink);
            draw_disc(img, cx, cy + r * 0.18, r * 0.09, pink);
            true
        }
        '🐶' => {
            let brown = Rgba([168, 112, 66, a]);
            let cream = Rgba([242, 224, 196, a]);
            draw_capsule(img, cx - r * 0.76, cy - r * 0.22, cx - r * 0.82, cy + r * 0.32, r * 0.24, brown);
            draw_capsule(img, cx + r * 0.76, cy - r * 0.22, cx + r * 0.82, cy + r * 0.32, r * 0.24, brown);
            draw_disc(img, cx, cy + r * 0.06, r * 0.80, cream);
            draw_disc(img, cx - r * 0.28, cy - r * 0.06, r * 0.10, ink);
            draw_disc(img, cx + r * 0.28, cy - r * 0.06, r * 0.10, ink);
            draw_disc(img, cx, cy + r * 0.18, r * 0.14, ink);
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------- 文字图层渲染（支持自动换行、地点图钉、表情）

fn measure_char_advance(font: &FontArc, scale: PxScale, ch: char) -> f32 {
    if ch == '\u{FE0F}' || ch == '\u{200D}' {
        return 0.0;
    }
    if is_builtin_color_emoji(ch) {
        return scale.x * 1.02;
    }
    let sf = font.as_scaled(scale);
    let gid = sf.glyph_id(ch);
    if gid.0 == 0 {
        if let Some(ef) = fallback_emoji_font() {
            let esf = ef.as_scaled(scale);
            return esf.h_advance(esf.glyph_id(ch)).max(scale.x * 0.65);
        }
    }
    sf.h_advance(gid).max(scale.x * 0.25)
}

fn measure_line_spaced(font: &FontArc, scale: PxScale, line: &str, spacing: f32) -> f32 {
    let mut w = 0.0f32;
    let visible: Vec<char> = line.chars().filter(|c| *c != '\u{FE0F}' && *c != '\u{200D}').collect();
    for (idx, &ch) in visible.iter().enumerate() {
        w += measure_char_advance(font, scale, ch);
        if idx + 1 < visible.len() {
            w += spacing;
        }
    }
    w.max(scale.x * 0.4)
}

/// 按最大像素宽自动换行（保留用户手动回车）
fn wrap_text_lines(font: &FontArc, scale: PxScale, text: &str, spacing: f32, max_w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_w = 0.0f32;
        for ch in raw_line.chars() {
            if ch == '\u{FE0F}' || ch == '\u{200D}' {
                continue;
            }
            let adv = measure_char_advance(font, scale, ch);
            let add_w = if cur.is_empty() { adv } else { spacing + adv };
            if !cur.is_empty() && cur_w + add_w > max_w {
                out.push(cur);
                cur = ch.to_string();
                cur_w = adv;
            } else {
                cur.push(ch);
                cur_w += add_w;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn draw_line_spaced(
    img: &mut RgbaImage,
    font: &FontArc,
    scale: PxScale,
    x0: f32,
    y0: f32,
    line: &str,
    spacing: f32,
    color: Rgba<u8>,
    is_foreground: bool,
) {
    let mut cx = x0;
    let mut buf = [0u8; 4];
    for ch in line.chars() {
        if ch == '\u{FE0F}' || ch == '\u{200D}' {
            continue;
        }
        if is_builtin_color_emoji(ch) {
            if is_foreground {
                draw_builtin_emoji(img, cx, y0, scale.x, ch, color[3]);
            }
            cx += scale.x * 1.02 + spacing;
            continue;
        }
        let s = ch.encode_utf8(&mut buf);
        let sf = font.as_scaled(scale);
        let use_font = if sf.glyph_id(ch).0 == 0 {
            fallback_emoji_font().unwrap_or(font)
        } else {
            font
        };
        draw_text_mut(img, color, cx.round() as i32, y0.round() as i32, scale, use_font, s);
        cx += measure_char_advance(font, scale, ch) + spacing;
    }
}

fn draw_col_vertical(
    img: &mut RgbaImage,
    font: &FontArc,
    scale: PxScale,
    x_center: f32,
    y0: f32,
    col_str: &str,
    step_y: f32,
    color: Rgba<u8>,
    is_foreground: bool,
) {
    let mut cy = y0;
    let mut buf = [0u8; 4];
    for ch in col_str.chars() {
        if ch == '\u{FE0F}' || ch == '\u{200D}' {
            continue;
        }
        if is_builtin_color_emoji(ch) {
            if is_foreground {
                draw_builtin_emoji(img, x_center - scale.x * 0.5, cy, scale.x, ch, color[3]);
            }
            cy += step_y;
            continue;
        }
        let s = ch.encode_utf8(&mut buf);
        let adv = measure_char_advance(font, scale, ch);
        let dx = x_center - adv * 0.5;
        let sf = font.as_scaled(scale);
        let use_font = if sf.glyph_id(ch).0 == 0 {
            fallback_emoji_font().unwrap_or(font)
        } else {
            font
        };
        draw_text_mut(img, color, dx.round() as i32, cy.round() as i32, scale, use_font, s);
        cy += step_y;
    }
}

fn rotate_rgba_bilinear(src: &RgbaImage, angle_deg: f32) -> RgbaImage {
    let rad = angle_deg.to_radians();
    let (cos_a, sin_a) = (rad.cos(), rad.sin());
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let dw = (sw * cos_a.abs() + sh * sin_a.abs()).ceil().max(1.0) as u32;
    let dh = (sw * sin_a.abs() + sh * cos_a.abs()).ceil().max(1.0) as u32;
    let mut dst = RgbaImage::from_pixel(dw, dh, Rgba([0, 0, 0, 0]));
    let (scx, scy) = (sw * 0.5, sh * 0.5);
    let (dcx, dcy) = (dw as f32 * 0.5, dh as f32 * 0.5);

    for y in 0..dh {
        for x in 0..dw {
            let rx = x as f32 - dcx;
            let ry = y as f32 - dcy;
            let sx = rx * cos_a + ry * sin_a + scx;
            let sy = -rx * sin_a + ry * cos_a + scy;
            if sx < 0.0 || sy < 0.0 || sx >= sw - 1.0 || sy >= sh - 1.0 {
                continue;
            }
            let x0 = sx.floor() as u32;
            let y0 = sy.floor() as u32;
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let p00 = src.get_pixel(x0, y0).0;
            let p10 = src.get_pixel(x0 + 1, y0).0;
            let p01 = src.get_pixel(x0, y0 + 1).0;
            let p11 = src.get_pixel(x0 + 1, y0 + 1).0;
            let mut out = [0u8; 4];
            for c in 0..4 {
                let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
                let bot = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
                out[c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
            if out[3] > 0 {
                dst.put_pixel(x, y, Rgba(out));
            }
        }
    }
    dst
}

fn render_single_text_layer(
    canvas: &mut RgbaImage,
    layer: &CollageTextLayer,
    font: &FontArc,
) -> Option<TextHitBox> {
    if layer.text.trim().is_empty() {
        return None;
    }
    let (cw, ch) = (canvas.width().max(1) as f32, canvas.height().max(1) as f32);
    let font_px = (cw * layer.font_size.clamp(0.015, 0.25)).max(12.0);
    let scale = PxScale::from(font_px);
    let spacing = font_px * layer.letter_spacing.clamp(-0.05, 0.6);
    let line_h = font_px * layer.line_height.clamp(0.9, 2.2);

    let has_leading_pin = matches!(layer.style, CollageTextStyle::LocationPin { .. }) && !layer.vertical;
    let pin_w = if has_leading_pin { font_px * 1.18 } else { 0.0 };

    let lines: Vec<String> = if layer.vertical {
        layer.text.split('\n').map(|s| s.to_string()).collect()
    } else {
        let max_px = (cw * layer.max_width.clamp(0.28, 0.96) - pin_w).max(font_px * 2.5);
        wrap_text_lines(font, scale, &layer.text, spacing, max_px)
    };
    if lines.is_empty() {
        return None;
    }

    let (content_w, content_h, line_widths) = if layer.vertical {
        let col_step = line_h;
        let char_step = font_px * (1.0 + layer.letter_spacing.clamp(-0.05, 0.6));
        let max_chars = lines
            .iter()
            .map(|l| l.chars().filter(|c| *c != '\u{FE0F}').count())
            .max()
            .unwrap_or(1)
            .max(1);
        let w = (lines.len() as f32 - 1.0) * col_step + font_px * 1.1;
        let h = (max_chars as f32 - 1.0) * char_step + font_px * 1.15;
        (w, h, vec![])
    } else {
        let ws: Vec<f32> = lines
            .iter()
            .map(|l| measure_line_spaced(font, scale, l, spacing))
            .collect();
        let max_w = ws.iter().copied().fold(font_px, f32::max);
        let h = (lines.len() as f32 - 1.0) * line_h + font_px * 1.18;
        (max_w + pin_w, h, ws)
    };

    let (pad_x, pad_y) = match &layer.style {
        CollageTextStyle::PillBox { pad_x, pad_y, .. } => {
            (font_px * pad_x.clamp(0.1, 1.5), font_px * pad_y.clamp(0.08, 1.0))
        }
        CollageTextStyle::Outline { stroke_width, .. } => {
            let sw = (font_px * stroke_width.clamp(0.02, 0.28)).max(2.0);
            (sw + font_px * 0.14, sw + font_px * 0.14)
        }
        CollageTextStyle::MarkerUnderline { .. } => (font_px * 0.22, font_px * 0.16),
        CollageTextStyle::LocationPin { .. }
        | CollageTextStyle::PlainShadow { .. }
        | CollageTextStyle::FilmStamp => (font_px * 0.18, font_px * 0.18),
    };

    let pw = (content_w + pad_x * 2.0).ceil().max(4.0) as u32;
    let ph = (content_h + pad_y * 2.0).ceil().max(4.0) as u32;
    let mut patch = RgbaImage::from_pixel(pw, ph, Rgba([0, 0, 0, 0]));

    // 1) 背景装饰层
    match &layer.style {
        CollageTextStyle::PillBox { bg_color, radius, .. } => {
            let r = font_px * radius.clamp(0.0, 1.2);
            fill_round(&mut patch, 0, 0, pw, ph, r, Rgba(*bg_color));
        }
        CollageTextStyle::MarkerUnderline { bar_color, height } => {
            if !layer.vertical {
                let bh = (font_px * height.clamp(0.15, 0.85)).round().max(3.0) as u32;
                let r = (bh as f32 * 0.35).min(12.0);
                for (li, lw) in line_widths.iter().enumerate() {
                    let lx = match layer.align {
                        TextAlign::Left => pad_x,
                        TextAlign::Center => pad_x + (content_w - *lw) * 0.5,
                        TextAlign::Right => pad_x + (content_w - *lw),
                    };
                    let ly = pad_y + li as f32 * line_h + font_px * 0.62;
                    let bw = (*lw + font_px * 0.24).round().max(4.0) as u32;
                    fill_round(
                        &mut patch,
                        (lx - font_px * 0.12).round() as i32,
                        ly.round() as i32,
                        bw,
                        bh,
                        r,
                        Rgba(*bar_color),
                    );
                }
            }
        }
        _ => {}
    }

    let draw_pass = |buf: &mut RgbaImage, ox: f32, oy: f32, col: Rgba<u8>, is_fg: bool| {
        if layer.vertical {
            let col_step = line_h;
            let char_step = font_px * (1.0 + layer.letter_spacing.clamp(-0.05, 0.6));
            let n_cols = lines.len();
            for (ci, col_str) in lines.iter().enumerate() {
                let rev = (n_cols - 1 - ci) as f32;
                let xc = pad_x + font_px * 0.55 + rev * col_step + ox;
                draw_col_vertical(buf, font, scale, xc, pad_y + oy, col_str, char_step, col, is_fg);
            }
        } else {
            for (li, line) in lines.iter().enumerate() {
                let lw = line_widths[li];
                let row_total = lw + if li == 0 { pin_w } else { 0.0 };
                let row_x = match layer.align {
                    TextAlign::Left => pad_x,
                    TextAlign::Center => pad_x + (content_w - row_total) * 0.5,
                    TextAlign::Right => pad_x + (content_w - row_total),
                };
                let ly = pad_y + li as f32 * line_h;
                let text_x = if li == 0 && has_leading_pin {
                    if is_fg {
                        if let CollageTextStyle::LocationPin { pin_color, .. } = layer.style {
                            draw_pushpin_icon(buf, row_x, ly + font_px * 0.04, font_px * 1.05, pin_color);
                        }
                    }
                    row_x + pin_w
                } else {
                    row_x
                };
                draw_line_spaced(buf, font, scale, text_x + ox, ly + oy, line, spacing, col, is_fg);
            }
        }
    };

    // 2) 阴影 / 描边 / 胶片发光层
    match &layer.style {
        CollageTextStyle::LocationPin { shadow, .. } => {
            if *shadow {
                let sh = Rgba([0, 0, 0, 170]);
                draw_pass(&mut patch, font_px * 0.04, font_px * 0.05, sh, false);
            }
        }
        CollageTextStyle::PlainShadow { shadow_color, offset } => {
            draw_pass(&mut patch, offset.0 * font_px, offset.1 * font_px, Rgba(*shadow_color), false);
        }
        CollageTextStyle::Outline { stroke_color, stroke_width, shadow } => {
            let sw = (font_px * stroke_width.clamp(0.02, 0.28)).max(1.5);
            if *shadow {
                let sh = Rgba([0, 0, 0, 110]);
                draw_pass(&mut patch, sw * 0.75, sw * 0.95, sh, false);
            }
            let (pw, ph) = patch.dimensions();
            let mut mask_img = image::RgbaImage::new(pw, ph);
            draw_pass(&mut mask_img, 0.0, 0.0, Rgba([255, 255, 255, 255]), false);

            let rad = sw.ceil() as i32;
            let mut offsets: Vec<(i32, i32, f32)> = Vec::new();
            for dy in -rad..=rad {
                for dx in -rad..=rad {
                    let dist = ((dx * dx + dy * dy) as f32).sqrt();
                    if dist <= sw + 0.5 {
                        let w = (sw + 0.5 - dist).clamp(0.0, 1.0);
                        offsets.push((dx, dy, w));
                    }
                }
            }
            let [sr, sg, sb, sa] = *stroke_color;
            let sa_f = sa as f32 / 255.0;
            for y in 0..ph as i32 {
                for x in 0..pw as i32 {
                    let mut best = 0.0f32;
                    for &(dx, dy, w) in &offsets {
                        let nx = x + dx;
                        let ny = y + dy;
                        if nx >= 0 && ny >= 0 && nx < pw as i32 && ny < ph as i32 {
                            let a = mask_img.get_pixel(nx as u32, ny as u32)[3] as f32 * w;
                            if a > best {
                                best = a;
                                if best >= 254.5 {
                                    break;
                                }
                            }
                        }
                    }
                    let out_a = (best * sa_f).round().clamp(0.0, 255.0) as u8;
                    if out_a > 0 {
                        let dst = patch.get_pixel_mut(x as u32, y as u32);
                        let src_a = out_a as f32 / 255.0;
                        let dst_a = dst[3] as f32 / 255.0;
                        let comp_a = src_a + dst_a * (1.0 - src_a);
                        if comp_a > 0.0 {
                            dst[0] = ((sr as f32 * src_a + dst[0] as f32 * dst_a * (1.0 - src_a)) / comp_a).round() as u8;
                            dst[1] = ((sg as f32 * src_a + dst[1] as f32 * dst_a * (1.0 - src_a)) / comp_a).round() as u8;
                            dst[2] = ((sb as f32 * src_a + dst[2] as f32 * dst_a * (1.0 - src_a)) / comp_a).round() as u8;
                            dst[3] = (comp_a * 255.0).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
        CollageTextStyle::FilmStamp => {
            let glow = Rgba([255, 80, 10, 95]);
            let r = (font_px * 0.05).max(1.2);
            for (dx, dy) in [(-r, 0.0), (r, 0.0), (0.0, -r), (0.0, r)] {
                draw_pass(&mut patch, dx, dy, glow, false);
            }
        }
        _ => {}
    }

    // 3) 正文 + 彩色表情 + 地点图钉层
    draw_pass(&mut patch, 0.0, 0.0, Rgba(layer.color), true);

    // 4) 可选旋转
    let final_patch = if layer.rotation_deg.abs() > 0.25 {
        rotate_rgba_bilinear(&patch, layer.rotation_deg)
    } else {
        patch
    };

    let fw = final_patch.width() as f32;
    let fh = final_patch.height() as f32;
    let cx_px = layer.x.clamp(0.0, 1.0) * cw;
    let cy_px = layer.y.clamp(0.0, 1.0) * ch;
    let ox = (cx_px - fw * 0.5).round() as i64;
    let oy = (cy_px - fh * 0.5).round() as i64;
    imageops::overlay(canvas, &final_patch, ox, oy);

    Some(TextHitBox {
        id: layer.id,
        cx: cx_px / cw,
        cy: cy_px / ch,
        w: fw / cw,
        h: fh / ch,
    })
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

pub fn render_collage_full(
    layout: &CollageLayout,
    config: &CollageConfig,
    slots: &[CollageSlotState],
    images: &[Option<&DynamicImage>],
    target_long_edge: u32,
    font_resolver: &dyn Fn(Option<&str>) -> Option<FontArc>,
) -> (RgbaImage, Vec<TextHitBox>) {
    let mut canvas = if config.aspect.is_long() {
        render_long(config, images, target_long_edge)
    } else {
        render_grid(layout, config, slots, images, target_long_edge)
    };

    let mut hit_boxes = Vec::with_capacity(config.text_layers.len());
    for layer in &config.text_layers {
        if let Some(font) = font_resolver(layer.font_name.as_deref()) {
            if let Some(hb) = render_single_text_layer(&mut canvas, layer, &font) {
                hit_boxes.push(hb);
            }
        }
    }
    static STICKER_MEM: OnceLock<std::sync::Mutex<std::collections::HashMap<String, RgbaImage>>> = OnceLock::new();
    let mem = STICKER_MEM.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    for st in &config.sticker_layers {
        let cached_opt = mem.lock().ok().and_then(|m| m.get(&st.path).cloned());
        let rgba_opt = cached_opt.or_else(|| {
            let im = image::open(&st.path).ok()?.to_rgba8();
            if let Ok(mut m) = mem.lock() {
                if m.len() > 128 {
                    m.clear();
                }
                m.insert(st.path.clone(), im.clone());
            }
            Some(im)
        });
        if let Some(rgba) = rgba_opt {
            let (sw, sh) = (rgba.width().max(1) as f32, rgba.height().max(1) as f32);
            let tw = ((canvas.width() as f32 * st.size.clamp(0.04, 0.55)).round() as u32).max(16);
            let th = ((tw as f32 * (sh / sw)).round() as u32).max(16);
            let resized = resize_rgba(&rgba, tw, th);
            let final_patch = if st.rotation_deg.abs() > 0.25 {
                rotate_rgba_bilinear(&resized, st.rotation_deg)
            } else {
                resized
            };
            let (cw, ch) = (canvas.width().max(1) as f32, canvas.height().max(1) as f32);
            let cx_px = st.x.clamp(0.0, 1.0) * cw;
            let cy_px = st.y.clamp(0.0, 1.0) * ch;
            let ox = (cx_px - final_patch.width() as f32 * 0.5).round() as i64;
            let oy = (cy_px - final_patch.height() as f32 * 0.5).round() as i64;
            imageops::overlay(&mut canvas, &final_patch, ox, oy);
            hit_boxes.push(TextHitBox {
                id: st.id,
                cx: cx_px / cw,
                cy: cy_px / ch,
                w: final_patch.width() as f32 / cw,
                h: final_patch.height() as f32 / ch,
            });
        }
    }
    (canvas, hit_boxes)
}

pub fn render_collage(
    layout: &CollageLayout,
    config: &CollageConfig,
    slots: &[CollageSlotState],
    images: &[Option<&DynamicImage>],
    target_long_edge: u32,
) -> RgbaImage {
    render_collage_full(layout, config, slots, images, target_long_edge, &|_| None).0
}

fn render_grid(
    layout: &CollageLayout,
    config: &CollageConfig,
    slots: &[CollageSlotState],
    images: &[Option<&DynamicImage>],
    target_long_edge: u32,
) -> RgbaImage {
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
                let g = if config.bg_color.iter().all(|v| *v > 200) { 236 } else { 58 };
                fill_round(
                    &mut canvas,
                    x0.round() as i32,
                    y0.round() as i32,
                    cw,
                    ch,
                    radius,
                    Rgba([g, g, g + 3, 255]),
                );
            }
        }
    }
    canvas
}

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
        let mut view = resize_rgba(&src, tw, th);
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
        assert!(ls.len() >= 14, "至少 14 个版式，实际 {}", ls.len());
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
    fn text_presets_and_emojis_valid() {
        let presets = text_style_presets();
        assert_eq!(presets.len(), 8);
        assert!(matches!(presets[0].1.style, CollageTextStyle::LocationPin { .. }));
        let mut img = RgbaImage::from_pixel(128, 128, Rgba([0, 0, 0, 0]));
        assert!(draw_builtin_emoji(&mut img, 16.0, 16.0, 64.0, '📍', 255));
        assert!(draw_builtin_emoji(&mut img, 16.0, 16.0, 64.0, '👍', 255));
        assert!(draw_builtin_emoji(&mut img, 16.0, 16.0, 64.0, '😂', 255));
        assert!(img.as_raw().iter().any(|&v| v > 0));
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
        assert_eq!(out.height(), 1800);
        assert_eq!(*out.get_pixel(10, 10), Rgba([10, 20, 30, 255]));
        assert_eq!(*out.get_pixel(10, 700), Rgba([40, 50, 60, 255]));
        assert_eq!(*out.get_pixel(10, 1300), Rgba([70, 80, 90, 255]));
    }
}
