//! 主题与基础控件：暗房级调色板 Pal、胶囊按钮 pill、细轨滑块 ui_slim_slider、
//! 滑动分段控件 segmented_switch、窗口按钮 win_btn、折叠标题 hdr、分组卡片 group。
#![allow(dead_code)]

use eframe::egui;

pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(236, 94, 0);
pub const BG: egui::Color32 = egui::Color32::from_rgb(17, 17, 19);
pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(24, 24, 27);
pub const CARD: egui::Color32 = egui::Color32::from_rgb(34, 34, 38);
pub const TXT: egui::Color32 = egui::Color32::from_rgb(245, 245, 247);
/// 强调色上的文字（纯白，深暖橙底高对比更锐利）
pub const ON_ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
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

/// 暗房级中性灰（夜间）与暖纸灰阶（日间），避免纯黑/偏蓝灰干扰照片调色判断
pub fn pal(dark: bool) -> Pal {
    if dark {
        Pal {
            bg: egui::Color32::from_rgb(17, 17, 19),
            surface: egui::Color32::from_rgb(24, 24, 27),
            card: egui::Color32::from_rgb(34, 34, 38),
            card_hi: egui::Color32::from_rgb(46, 46, 52),
            txt: egui::Color32::from_rgb(244, 244, 246),
            dim: egui::Color32::from_rgb(176, 180, 188),
            mute: egui::Color32::from_rgb(118, 122, 132),
            line: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            track: egui::Color32::from_rgb(58, 60, 68),
            border: egui::Color32::from_rgb(52, 53, 60),
            border_hi: egui::Color32::from_rgb(96, 100, 110),
            btn: egui::Color32::from_rgb(44, 46, 54),
            btn_hi: egui::Color32::from_rgb(62, 66, 76),
            bar_track: egui::Color32::from_rgb(38, 40, 46),
            hint: egui::Color32::from_rgb(70, 73, 82),
            badge: egui::Color32::from_rgb(54, 57, 66),
        }
    } else {
        Pal {
            bg: egui::Color32::from_rgb(234, 236, 239),
            surface: egui::Color32::from_rgb(247, 248, 250),
            card: egui::Color32::from_rgb(255, 255, 255),
            card_hi: egui::Color32::from_rgb(238, 240, 244),
            txt: egui::Color32::from_rgb(24, 25, 28),
            dim: egui::Color32::from_rgb(78, 82, 90),
            mute: egui::Color32::from_rgb(126, 131, 140),
            line: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            track: egui::Color32::from_rgb(206, 211, 219),
            border: egui::Color32::from_rgb(212, 216, 222),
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
    let fill = if accent {
        egui::Color32::from_rgb((236.0 + 14.0 * hover) as u8, (94.0 + 10.0 * hover) as u8, (12.0 * hover) as u8)
    } else {
        let c = p.card;
        egui::Color32::from_rgb(
            (c.r() as f32 + 12.0 * hover).min(255.0) as u8,
            (c.g() as f32 + 12.0 * hover).min(255.0) as u8,
            (c.b() as f32 + 14.0 * hover).min(255.0) as u8,
        )
    };
    ui.painter().rect_filled(rect, 15.0, fill);
    if !accent {
        ui.painter().rect_stroke(
            rect,
            15.0,
            egui::Stroke::new(1.0_f32, p.line),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.5),
        if accent { ON_ACCENT } else { p.dim },
    );
    resp
}

/// 带平滑滑动高亮底块的双项分段胶囊（用于顶栏「相框 | 拼图」切换）
/// 返回 `Some(0)` 或 `Some(1)` 表示用户点击切换了选项
pub fn segmented_switch(
    ui: &mut egui::Ui,
    p: Pal,
    id_salt: &str,
    left_label: &str,
    right_label: &str,
    active_right: bool,
    width: f32,
    height: f32,
) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let t = ui.ctx().animate_value_with_time(
        ui.id().with(id_salt),
        if active_right { 1.0 } else { 0.0 },
        0.16,
    );
    let painter = ui.painter();
    let rad = height * 0.5;
    painter.rect_filled(rect, rad, p.card);
    painter.rect_stroke(
        rect,
        rad,
        egui::Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );

    let pad = 3.0;
    let half_w = (width - pad * 2.0) * 0.5;
    let thumb_x = rect.left() + pad + t * half_w;
    let thumb = egui::Rect::from_min_size(
        egui::pos2(thumb_x, rect.top() + pad),
        egui::vec2(half_w, height - pad * 2.0),
    );
    painter.rect_filled(thumb, (height - pad * 2.0) * 0.5, ACCENT);

    let left_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + pad, rect.top()),
        egui::vec2(half_w, height),
    );
    let right_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + pad + half_w, rect.top()),
        egui::vec2(half_w, height),
    );
    painter.text(
        left_rect.center(),
        egui::Align2::CENTER_CENTER,
        left_label,
        egui::FontId::proportional(11.5),
        if t < 0.5 { ON_ACCENT } else { p.dim },
    );
    painter.text(
        right_rect.center(),
        egui::Align2::CENTER_CENTER,
        right_label,
        egui::FontId::proportional(11.5),
        if t >= 0.5 { ON_ACCENT } else { p.dim },
    );

    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            return Some(if pos.x < rect.center().x { 0 } else { 1 });
        }
    }
    None
}

/// 自绘暗房细轨滑块（默认标准精度）
pub fn ui_slim_slider(
    ui: &mut egui::Ui,
    p: Pal,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_val: f32,
    decimals: usize,
    suffix: &str,
) -> egui::Response {
    ui_slim_slider_fine(ui, p, label, value, range, default_val, decimals, suffix, false)
}

/// 自绘暗房细轨滑块（支持 0.01% 微调模式：10 倍精细阻尼 + ±0.01 步进按钮 + 滚轮微调）
pub fn ui_slim_slider_fine(
    ui: &mut egui::Ui,
    p: Pal,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_val: f32,
    decimals: usize,
    suffix: &str,
    fine: bool,
) -> egui::Response {
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(1e-5);
    let show_dec = if fine { decimals.max(2) } else { decimals };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.allocate_ui_with_layout(
            egui::vec2(46.0, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new(label).size(10.5).color(p.dim));
            },
        );

        let val_w = if fine { 54.0 } else { 48.0 };
        let step_btns_w = if fine { 40.0 } else { 0.0 };
        let track_w = (ui.available_width() - val_w - step_btns_w - 8.0).max(40.0);
        let (rect, mut resp) =
            ui.allocate_exact_size(egui::vec2(track_w, 22.0), egui::Sense::click_and_drag());

        if resp.double_clicked() {
            *value = default_val.clamp(min, max);
            resp.mark_changed();
        } else if fine && resp.dragged() && rect.width() > 4.0 {
            let d = resp.drag_delta().x;
            if d.abs() > 0.01 {
                // 微调模式：10 倍阻尼精细控制，最小步进 0.01
                let delta_val = (d / (rect.width() * 10.0)) * span;
                let next = ((*value + delta_val) * 100.0).round() / 100.0;
                let clamped = next.clamp(min, max);
                if (clamped - *value).abs() > 1e-5 {
                    *value = clamped;
                    resp.mark_changed();
                }
            }
        } else if (resp.dragged() || resp.clicked()) && rect.width() > 4.0 {
            if let Some(pos) = resp.interact_pointer_pos() {
                let norm = ((pos.x - rect.left() - 6.0) / (rect.width() - 12.0)).clamp(0.0, 1.0);
                let next = min + norm * span;
                let next = if fine { (next * 100.0).round() / 100.0 } else { next };
                if (next - *value).abs() > 1e-5 {
                    *value = next.clamp(min, max);
                    resp.mark_changed();
                }
            }
        }

        // 微调模式下支持悬停滚轮 ±0.01 步进
        if fine && resp.hovered() {
            let sy = ui.input(|i| i.smooth_scroll_delta.y);
            if sy.abs() > 2.0 {
                let step = if sy > 0.0 { 0.01 } else { -0.01 };
                let next = (((*value + step) * 100.0).round() / 100.0).clamp(min, max);
                if (next - *value).abs() > 1e-5 {
                    *value = next;
                    resp.mark_changed();
                }
            }
        }

        let norm = ((*value - min) / span).clamp(0.0, 1.0);
        let hover = ui.ctx().animate_bool(resp.id, resp.hovered() || resp.dragged());
        let cy = rect.center().y;
        let x0 = rect.left() + 6.0;
        let x1 = rect.right() - 6.0;
        let xk = x0 + (x1 - x0) * norm;

        let painter = ui.painter();
        let track_rect = egui::Rect::from_min_max(egui::pos2(x0, cy - 1.5), egui::pos2(x1, cy + 1.5));
        painter.rect_filled(track_rect, 1.5, p.track);
        if xk > x0 + 0.5 {
            let active_rect =
                egui::Rect::from_min_max(egui::pos2(x0, cy - 1.5), egui::pos2(xk, cy + 1.5));
            painter.rect_filled(active_rect, 1.5, ACCENT);
        }
        let r = 5.0 + 1.3 * hover;
        painter.circle_filled(
            egui::pos2(xk, cy + 1.0),
            r + 0.8,
            egui::Color32::from_black_alpha(60),
        );
        painter.circle_filled(egui::pos2(xk, cy), r, egui::Color32::WHITE);
        painter.circle_stroke(egui::pos2(xk, cy), r, egui::Stroke::new(1.2_f32, ACCENT));

        if fine {
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("-").size(9.5).color(p.dim))
                        .fill(p.card_hi)
                        .corner_radius(4.0)
                        .min_size(egui::vec2(16.0, 16.0)),
                )
                .on_hover_text("-0.01")
                .clicked()
            {
                *value = (((*value - 0.01) * 100.0).round() / 100.0).clamp(min, max);
                resp.mark_changed();
            }
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("+").size(9.5).color(p.dim))
                        .fill(p.card_hi)
                        .corner_radius(4.0)
                        .min_size(egui::vec2(16.0, 16.0)),
                )
                .on_hover_text("+0.01")
                .clicked()
            {
                *value = (((*value + 0.01) * 100.0).round() / 100.0).clamp(min, max);
                resp.mark_changed();
            }
        }

        let text = format!("{:.*}{}", show_dec, *value, suffix);
        ui.allocate_ui_with_layout(
            egui::vec2(val_w, 22.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(text)
                        .font(egui::FontId::monospace(9.5))
                        .color(if fine { ACCENT } else { p.mute }),
                );
            },
        );

        resp.on_hover_text(if fine {
            "微调模式（0.01 精度）：慢速拖动 / 滚轮 / ± 按钮 · 双击重置"
        } else {
            "拖动调节 · 双击重置默认"
        })
    })
    .inner
}

/// 窗口控制按钮（— □ ×）
pub fn win_btn(ui: &mut egui::Ui, p: Pal, kind: u8) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
    let close = kind == 2;
    let bg = if hover > 0.01 {
        if close {
            RED.gamma_multiply(hover)
        } else {
            p.card_hi.gamma_multiply(hover)
        }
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
                egui::Stroke::new(1.2_f32, c),
            );
        }
        1 => {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(ctr, egui::vec2(r * 2.0, r * 2.0)),
                1.0,
                egui::Stroke::new(1.2_f32, c),
                egui::StrokeKind::Inside,
            );
        }
        _ => {
            ui.painter().line_segment(
                [egui::pos2(ctr.x - r, ctr.y - r), egui::pos2(ctr.x + r, ctr.y + r)],
                egui::Stroke::new(1.2_f32, c),
            );
            ui.painter().line_segment(
                [egui::pos2(ctr.x + r, ctr.y - r), egui::pos2(ctr.x - r, ctr.y + r)],
                egui::Stroke::new(1.2_f32, c),
            );
        }
    }
    resp
}

/// 折叠组标题：主标题 + 灰色功能提示
pub fn hdr(title: &str, hint: &str, p: Pal) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        title,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(10.5),
            color: p.dim,
            ..Default::default()
        },
    );
    job.append("    ", 0.0, egui::TextFormat::default());
    job.append(
        hint,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(9.0),
            color: p.mute,
            ..Default::default()
        },
    );
    job
}

pub fn group<R>(ui: &mut egui::Ui, p: Pal, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(12.0)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).size(10.0).color(p.mute));
            ui.add_space(4.0);
            add(ui)
        })
        .inner
}

/// 无缩进、满宽度的折叠卡片（替代 egui::CollapsingHeader，彻底消除左侧缩进、重复标题与右侧裁切）
pub fn collapsible_group(
    ui: &mut egui::Ui,
    p: Pal,
    id_salt: &str,
    title: &str,
    subtitle: &str,
    default_open: bool,
    add: impl FnOnce(&mut egui::Ui),
) {
    let id = ui.make_persistent_id(id_salt);
    let mut open = ui.ctx().data_mut(|d| *d.get_temp_mut_or(id, default_open));
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(12.0)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 20.0),
                egui::Sense::click(),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                open = !open;
                ui.ctx().data_mut(|d| d.insert_temp(id, open));
            }
            let pt = ui.painter();
            let arrow = if open { "▾" } else { "▸" };
            pt.text(
                egui::pos2(rect.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{} {}", arrow, title),
                egui::FontId::proportional(10.5),
                if open { p.txt } else { p.dim },
            );
            if !subtitle.is_empty() {
                pt.text(
                    egui::pos2(rect.right(), rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    subtitle,
                    egui::FontId::proportional(9.0),
                    p.mute,
                );
            }
            if open {
                ui.add_space(6.0);
                add(ui);
            }
        });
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

/// 矢量日夜切换按钮：夜间模式画太阳（点击切日间），日间模式画弯月+星点（点击切夜间）
pub fn theme_toggle_btn(ui: &mut egui::Ui, p: Pal, dark: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 28.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
    let bg = if hover > 0.05 { p.card_hi } else { p.card };
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, bg);
    painter.rect_stroke(
        rect,
        8.0,
        egui::Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    if dark {
        // 太阳：暖金圆心 + 8 条射线
        let col = egui::Color32::from_rgb(255, 192, 72);
        painter.circle_filled(c, 4.0, col);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let p0 = egui::pos2(c.x + a.cos() * 6.0, c.y + a.sin() * 6.0);
            let p1 = egui::pos2(c.x + a.cos() * 8.4, c.y + a.sin() * 8.4);
            painter.line_segment([p0, p1], egui::Stroke::new(1.4_f32, col));
        }
    } else {
        // 弯月：深靛蓝满圆 + 右上遮罩圆 + 一颗小星点
        let col = egui::Color32::from_rgb(76, 92, 132);
        painter.circle_filled(c, 6.2, col);
        painter.circle_filled(egui::pos2(c.x + 3.2, c.y - 2.2), 5.2, bg);
        painter.circle_filled(egui::pos2(c.x + 5.8, c.y - 4.8), 1.3, col);
    }
    resp.on_hover_text(if dark {
        "切换到日间模式（暖纸白）"
    } else {
        "切换到夜间模式（暗房灰）"
    })
}

/// 矢量设置齿轮按钮（顶栏入口）
pub fn settings_btn(ui: &mut egui::Ui, p: Pal, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 28.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
    let bg = if active {
        ACCENT.gamma_multiply(0.22)
    } else if hover > 0.05 {
        p.card_hi
    } else {
        p.card
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, bg);
    painter.rect_stroke(
        rect,
        8.0,
        egui::Stroke::new(1.0_f32, if active { ACCENT } else { p.line }),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let col = if active { ACCENT } else { p.dim };
    // 8 个齿轮齿
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        let p0 = egui::pos2(c.x + a.cos() * 4.8, c.y + a.sin() * 4.8);
        let p1 = egui::pos2(c.x + a.cos() * 7.6, c.y + a.sin() * 7.6);
        painter.line_segment([p0, p1], egui::Stroke::new(2.0_f32, col));
    }
    painter.circle_stroke(c, 5.2, egui::Stroke::new(1.8_f32, col));
    painter.circle_filled(c, 2.3, bg);
    resp.on_hover_text("设置（隐私元数据 · 默认导出目录 · 性能与并发）")
}

/// 三项滑动分段胶囊（用于顶栏「相框 | 拼图 | 修图」三大工作台切换）
pub fn segmented_switch_3(
    ui: &mut egui::Ui,
    p: Pal,
    id_salt: &str,
    labels: [&str; 3],
    active: usize,
    width: f32,
    height: f32,
) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let target = (active.min(2)) as f32;
    let t = ui.ctx().animate_value_with_time(ui.id().with(id_salt), target, 0.16);
    let painter = ui.painter();
    let rad = height * 0.5;
    painter.rect_filled(rect, rad, p.card);
    painter.rect_stroke(rect, rad, egui::Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);

    let pad = 3.0;
    let seg_w = (width - pad * 2.0) / 3.0;
    let thumb = egui::Rect::from_min_size(
        egui::pos2(rect.left() + pad + t * seg_w, rect.top() + pad),
        egui::vec2(seg_w, height - pad * 2.0),
    );
    painter.rect_filled(thumb, (height - pad * 2.0) * 0.5, ACCENT);

    for (i, lbl) in labels.iter().enumerate() {
        let r = egui::Rect::from_min_size(
            egui::pos2(rect.left() + pad + i as f32 * seg_w, rect.top()),
            egui::vec2(seg_w, height),
        );
        let is_on = (t - i as f32).abs() < 0.5;
        painter.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            *lbl,
            egui::FontId::proportional(11.5),
            if is_on { ON_ACCENT } else { p.dim },
        );
    }

    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let rel = ((pos.x - rect.left() - pad) / seg_w).floor() as isize;
            return Some(rel.clamp(0, 2) as usize);
        }
    }
    None
}
