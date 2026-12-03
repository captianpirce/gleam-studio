//! 主题与基础控件：调色板 Pal、胶囊按钮 pill、窗口按钮 win_btn、
//! 折叠标题 hdr、分组卡片 group。
#![allow(dead_code)]

use eframe::egui;

pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 105, 0);
pub const BG: egui::Color32 = egui::Color32::from_rgb(0, 0, 0);
pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(11, 11, 13);
pub const CARD: egui::Color32 = egui::Color32::from_rgb(22, 23, 25);
pub const TXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
/// 强调色上的文字（深棕黑，保证橙底可读）
pub const ON_ACCENT: egui::Color32 = egui::Color32::from_rgb(26, 13, 0);
pub const RED: egui::Color32 = egui::Color32::from_rgb(255, 69, 58);

pub const THUMB_W: u32 = 188;
pub const THUMB_H: u32 = 108;
pub const CARD_W: f32 = 204.0;
pub const CARD_H: f32 = 154.0;

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: egui::Color32,
    pub surface: egui::Color32,
    pub card: egui::Color32,
    pub card_hi: egui::Color32,
    pub txt: egui::Color32,
    pub dim: egui::Color32,
    pub mute: egui::Color32,
    pub line: egui::Color32,
    pub track: egui::Color32,
    pub border: egui::Color32,
    pub border_hi: egui::Color32,
    pub btn: egui::Color32,
    pub btn_hi: egui::Color32,
    pub bar_track: egui::Color32,
    pub hint: egui::Color32,
    pub badge: egui::Color32,
}

pub fn pal(dark: bool) -> Pal {
    if dark {
        Pal {
            bg: egui::Color32::from_rgb(0, 0, 0),
            surface: egui::Color32::from_rgb(11, 11, 13),
            card: egui::Color32::from_rgb(22, 23, 25),
            card_hi: egui::Color32::from_rgb(33, 34, 38),
            txt: egui::Color32::WHITE,
            dim: egui::Color32::from_rgb(169, 173, 181),
            mute: egui::Color32::from_rgb(106, 110, 119),
            line: egui::Color32::from_rgb(48, 49, 55),
            track: egui::Color32::from_rgb(58, 61, 69),
            border: egui::Color32::from_rgb(50, 51, 57),
            border_hi: egui::Color32::from_rgb(90, 94, 102),
            btn: egui::Color32::from_rgb(42, 45, 52),
            btn_hi: egui::Color32::from_rgb(62, 66, 74),
            bar_track: egui::Color32::from_rgb(36, 39, 44),
            hint: egui::Color32::from_rgb(58, 61, 68),
            badge: egui::Color32::from_rgb(51, 55, 63),
        }
    } else {
        Pal {
            bg: egui::Color32::from_rgb(246, 247, 249),
            surface: egui::Color32::from_rgb(255, 255, 255),
            card: egui::Color32::from_rgb(240, 241, 244),
            card_hi: egui::Color32::from_rgb(232, 234, 238),
            txt: egui::Color32::from_rgb(24, 25, 28),
            dim: egui::Color32::from_rgb(78, 82, 90),
            mute: egui::Color32::from_rgb(128, 133, 142),
            line: egui::Color32::from_rgb(210, 213, 219),
            track: egui::Color32::from_rgb(206, 211, 219),
            border: egui::Color32::from_rgb(208, 212, 218),
            border_hi: egui::Color32::from_rgb(150, 155, 164),
            btn: egui::Color32::from_rgb(232, 235, 240),
            btn_hi: egui::Color32::from_rgb(215, 219, 226),
            bar_track: egui::Color32::from_rgb(224, 227, 233),
            hint: egui::Color32::from_rgb(120, 125, 134),
            badge: egui::Color32::from_rgb(228, 231, 237),
        }
    }
}

pub fn pill(ui: &mut egui::Ui, p: Pal, label: &str, accent: bool, width: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
    let base = if accent { ACCENT } else { p.card };
    let fill = if accent {
        egui::Color32::from_rgb(255, (105.0 - 20.0 * hover) as u8, (8.0 * hover) as u8)
    } else {
        let c = p.card;
        egui::Color32::from_rgb(
            (c.r() as f32 + 12.0 * hover) as u8,
            (c.g() as f32 + 12.0 * hover) as u8,
            (c.b() as f32 + 14.0 * hover) as u8)
    };
    let _ = base;
    ui.painter().rect_filled(rect, 15.0, fill);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label,
                      egui::FontId::proportional(12.0),
                      if accent { egui::Color32::from_rgb(26, 13, 0) } else { p.dim });
    resp
}

/// 窗口控制按钮（— □ ×）
pub fn win_btn(ui: &mut egui::Ui, p: Pal, kind: u8) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
    let close = kind == 2;
    let bg = if hover > 0.01 {
        if close { RED.gamma_multiply(hover) }
        else { p.card_hi.gamma_multiply(hover) }
    } else {
        egui::Color32::TRANSPARENT
    };
    if bg != egui::Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 8.0, bg);
    }
    let c = if close && hover > 0.5 { egui::Color32::WHITE } else { p.dim };
    let r = 4.5;
    let ctr = rect.center();
    match kind {
        0 => {
            ui.painter().line_segment(
                [egui::pos2(ctr.x - r, ctr.y), egui::pos2(ctr.x + r, ctr.y)],
                egui::Stroke::new(1.2_f32, c));
        }
        1 => {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(ctr, egui::vec2(r * 2.0, r * 2.0)),
                1.0, egui::Stroke::new(1.2_f32, c), egui::StrokeKind::Inside);
        }
        _ => {
            ui.painter().line_segment(
                [egui::pos2(ctr.x - r, ctr.y - r), egui::pos2(ctr.x + r, ctr.y + r)],
                egui::Stroke::new(1.2_f32, c));
            ui.painter().line_segment(
                [egui::pos2(ctr.x + r, ctr.y - r), egui::pos2(ctr.x - r, ctr.y + r)],
                egui::Stroke::new(1.2_f32, c));
        }
    }
    resp
}

/// 右栏分组卡片
/// 折叠组标题：主标题 + 灰色功能提示，让人一眼看出里面有东西
pub fn hdr(title: &str, hint: &str, p: Pal) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(title, 0.0, egui::TextFormat {
        font_id: egui::FontId::proportional(10.5),
        color: p.dim,
        ..Default::default()
    });
    job.append("    ", 0.0, egui::TextFormat::default());
    job.append(hint, 0.0, egui::TextFormat {
        font_id: egui::FontId::proportional(9.0),
        color: p.mute,
        ..Default::default()
    });
    job
}

pub fn group<R>(ui: &mut egui::Ui, p: Pal, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(14.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).size(10.0).color(p.mute));
            ui.add_space(2.0);
            add(ui)
        })
        .inner
}

/// 统一的胶囊选择按钮：选中=橙底深字，未选=卡片底灰字，圆角=高度一半。
pub fn chip_btn(
    ui: &mut egui::Ui,
    p: Pal,
    label: &str,
    selected: bool,
    size: f32,
    size_v: egui::Vec2,
) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(size)
                .color(if selected { ON_ACCENT } else { p.dim }),
        )
        .fill(if selected { ACCENT } else { p.card_hi })
        .corner_radius(size_v.y * 0.5)
        .min_size(size_v),
    )
}
