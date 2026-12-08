// 多图拼图工作台（UI 层）：状态 / 左栏版式 / 右栏参数 / 画布 / 胶片条 / 导出
//
// 与单图相框完全解耦：这里只读写 `CollageState`，不触碰 `render::Tpl` 相关的字段。

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use image::{DynamicImage, RgbImage};
use yingkuang_core::collage::{self, CollageAspect, CollageConfig, CollageLayout, CollageSlotState};

use crate::theme::{chip_btn, group, pill, ACCENT, ON_ACCENT, Pal};
use crate::uniq_out;
use crate::App;

/// 顶栏切换的两个工作台
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkspaceMode {
    Frame,
    Collage,
}

impl WorkspaceMode {
    /// 顶栏分段控件文案
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            WorkspaceMode::Frame => "相框",
            WorkspaceMode::Collage => "拼图",
        }
    }
}

/// 拼图工作台的全部状态（放进 `App.collage`，切换工作台时不重置）
pub struct CollageState {
    pub layout_id: String,
    pub slots: Vec<CollageSlotState>,
    pub cfg: CollageConfig,
    /// 参数变化时置 true，画布据此重绘
    pub dirty: bool,
    /// 当前选中的格子（右栏「格子」列表与拖动取景都作用于它）
    pub selected: usize,
    tex: Option<egui::TextureHandle>,
    tex_key: String,
    /// 预览用解码图（长边 ≤1400），key = 文件下标
    cache: std::collections::HashMap<usize, Arc<DynamicImage>>,
    /// 预览合成结果尺寸（状态栏用）
    pub out_size: (u32, u32),
}

impl Default for CollageState {
    fn default() -> Self {
        let cfg = CollageConfig {
            aspect: CollageAspect::Square1x1,
            ..Default::default()
        };
        let id = "c2-lr".to_string();
        let n = collage::layout_by_id(&id).map(|l| l.slots.len()).unwrap_or(2);
        CollageState {
            layout_id: id,
            slots: vec![CollageSlotState::default(); n],
            cfg,
            dirty: true,
            selected: 0,
            tex: None,
            tex_key: String::new(),
            cache: std::collections::HashMap::new(),
            out_size: (0, 0),
        }
    }
}

impl CollageState {
    pub fn layout(&self) -> CollageLayout {
        collage::layout_by_id(&self.layout_id)
            .or_else(|| collage::builtin_layouts().into_iter().next())
            .unwrap_or(CollageLayout {
                id: "c2-lr".into(),
                name: "左右等分".into(),
                group: "2 图".into(),
                slots: vec![],
            })
    }

    /// 版式格子数变化时对齐 `slots`（多出来的图尽量保留到后面的格子）
    pub fn sync_slots(&mut self) {
        // 长图模式的格子数 = 已填照片数，不按版式固定
        if self.cfg.aspect.is_long() {
            // 长图里空格没有意义，直接丢掉；一张都没有时留一个空位
            self.slots.retain(|s| s.photo_idx.is_some());
            if self.slots.is_empty() {
                self.slots.push(CollageSlotState::default());
            }
            self.selected = self.selected.min(self.slots.len() - 1);
            return;
        }
        let want = self.layout().slots.len().max(1);
        if self.slots.len() > want {
            // 被删掉的格子里有图时，把它们顺移到前面的空位
            let orphans: Vec<Option<usize>> =
                self.slots[want..].iter().map(|s| s.photo_idx).collect();
            self.slots.truncate(want);
            for o in orphans.into_iter().flatten() {
                if !self.put_in_empty(o) {
                    break;
                }
            }
        } else {
            while self.slots.len() < want {
                self.slots.push(CollageSlotState::default());
            }
        }
        if self.selected >= self.slots.len() {
            self.selected = 0;
        }
    }

    pub fn set_layout(&mut self, id: &str) {
        self.layout_id = id.to_string();
        match id {
            "long-v" => self.cfg.aspect = CollageAspect::LongVertical,
            "long-h" => self.cfg.aspect = CollageAspect::LongHorizontal,
            _ => {
                if self.cfg.aspect.is_long() {
                    self.cfg.aspect = CollageAspect::Square1x1;
                }
            }
        }
        self.sync_slots();
        self.dirty = true;
    }

    /// 选画幅：长图两种会切到对应版式，其余从长图退回 2 图
    pub fn set_aspect(&mut self, a: CollageAspect) {
        self.cfg.aspect = a;
        match a {
            CollageAspect::LongVertical | CollageAspect::LongHorizontal => {
                self.layout_id =
                    if matches!(a, CollageAspect::LongVertical) { "long-v" } else { "long-h" }
                        .to_string();
                if self.slots.is_empty() {
                    self.slots.push(CollageSlotState::default());
                }
            }
            _ => {
                if self.layout_id.starts_with("long-") {
                    self.layout_id = "c2-lr".to_string();
                    self.sync_slots();
                }
            }
        }
        self.dirty = true;
    }

    pub fn filled(&self) -> usize {
        self.slots.iter().filter(|s| s.photo_idx.is_some()).count()
    }

    /// 把一张图放进第一个空位；长图模式则追加到末尾
    pub fn put_in_empty(&mut self, file_idx: usize) -> bool {
        if self.cfg.aspect.is_long() {
            // 先补空位，槽位都满了才在末尾追加，避免长图里留出空洞
            if let Some(p) = self.slots.iter().position(|s| s.photo_idx.is_none()) {
                self.slots[p].photo_idx = Some(file_idx);
                self.slots[p].reset_view();
                self.selected = p;
            } else {
                let s = CollageSlotState {
                    photo_idx: Some(file_idx),
                    ..Default::default()
                };
                self.slots.push(s);
                self.selected = self.slots.len() - 1;
            }
            self.dirty = true;
            return true;
        }
        if let Some(p) = self.slots.iter().position(|s| s.photo_idx.is_none()) {
            self.slots[p].photo_idx = Some(file_idx);
            self.slots[p].reset_view();
            self.selected = p;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// 某张照片已落在哪个格子
    pub fn slot_of(&self, file_idx: usize) -> Option<usize> {
        self.slots.iter().position(|s| s.photo_idx == Some(file_idx))
    }

    pub fn clear_slot(&mut self, i: usize) {
        // 长图模式：直接移除这一段（保留至少一格）
        if self.cfg.aspect.is_long() {
            if self.slots.len() > 1 && i < self.slots.len() {
                self.slots.remove(i);
                self.selected = self.selected.min(self.slots.len() - 1);
            } else if let Some(s) = self.slots.get_mut(i) {
                s.photo_idx = None;
                s.reset_view();
            }
            self.dirty = true;
            return;
        }
        if let Some(s) = self.slots.get_mut(i) {
            s.photo_idx = None;
            s.reset_view();
            self.dirty = true;
        }
    }

    pub fn clear_all(&mut self) {
        for s in &mut self.slots {
            s.photo_idx = None;
            s.reset_view();
        }
        self.dirty = true;
    }

    /// 保证某张图已解码（预览档）；返回 Arc 供渲染借用
    fn img_for(&mut self, idx: usize, files: &[PathBuf], limit: u32) -> Option<Arc<DynamicImage>> {
        if let Some(v) = self.cache.get(&idx) {
            return Some(v.clone());
        }
        let p = files.get(idx)?;
        let im = image::open(p).ok()?;
        let im = if im.width().max(im.height()) > limit {
            im.resize(limit, limit, image::imageops::FilterType::Lanczos3)
        } else {
            im
        };
        let arc = Arc::new(im);
        self.cache.insert(idx, arc.clone());
        Some(arc)
    }

    pub fn purge_cache(&mut self) {
        self.cache.clear();
        self.dirty = true;
    }

    /// 预览合成：最长边 `limit`，结果上传成纹理（内容没变则跳过）
    pub fn rebuild(&mut self, ctx: &egui::Context, files: &[PathBuf], limit: u32) {
        let layout = self.layout();
        let key = self.signature();
        if key == self.tex_key && self.tex.is_some() {
            self.dirty = false;
            return;
        }
        // 按 self.slots 取图（长图模式的格子数由照片决定，不受 layout.slots 限制）
        let idxs: Vec<Option<usize>> = self.slots.iter().map(|s| s.photo_idx).collect();
        let mut owned: Vec<Option<Arc<DynamicImage>>> = Vec::with_capacity(idxs.len());
        for idx in idxs {
            owned.push(match idx {
                Some(i) => self.img_for(i, files, 1400),
                None => None,
            });
        }
        let refs: Vec<Option<&DynamicImage>> = owned.iter().map(|o| o.as_deref()).collect();
        let out = collage::render_collage(&layout, &self.cfg, &self.slots, &refs, limit);
        self.out_size = (out.width(), out.height());
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [out.width() as usize, out.height() as usize],
            out.as_raw(),
        );
        match self.tex.as_mut() {
            Some(t) => t.set(color, egui::TextureOptions::LINEAR),
            None => {
                self.tex = Some(ctx.load_texture("collage", color, egui::TextureOptions::LINEAR))
            }
        }
        self.tex_key = key;
        self.dirty = false;
    }

    /// 影响画面的全部参数拼成一个签名，用于判断是否需要重绘
    fn signature(&self) -> String {
        let mut s = format!(
            "{}|{:?}|{:.2}|{:.2}|{:.2}|{:?}",
            self.layout_id,
            self.cfg.aspect,
            self.cfg.outer_pad,
            self.cfg.gutter,
            self.cfg.radius,
            self.cfg.bg_color
        );
        for sl in &self.slots {
            s.push_str(&format!(
                ";{:?},{:.3},{:.3},{:.2},{}",
                sl.photo_idx, sl.pan.0, sl.pan.1, sl.zoom, sl.rot
            ));
        }
        s
    }
}

// ---------------------------------------------------------------- 左栏

impl App {
    pub fn ui_left_collage(&mut self, ctx: &egui::Context, p: Pal) {
        egui::SidePanel::left("collage_tpl")
            .exact_width(222.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(18, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("拼图版式").size(10.0).color(p.mute));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{} 格", self.collage.slots.len()))
                                .size(9.0)
                                .color(p.mute),
                        );
                    });
                });
                ui.add_space(6.0);
                let layouts = collage::builtin_layouts();
                let mut groups: Vec<&str> = Vec::new();
                for l in &layouts {
                    if !groups.contains(&l.group.as_str()) {
                        groups.push(&l.group);
                    }
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for g in groups {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(g).size(9.5).color(p.mute));
                            ui.add_space(2.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for l in layouts.iter().filter(|l| l.group == g) {
                                    let sel = self.collage.layout_id == l.id;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(52.0, 52.0),
                                        egui::Sense::click(),
                                    );
                                    let painter = ui.painter();
                                    painter.rect_filled(
                                        rect,
                                        7.0,
                                        if sel { ACCENT.gamma_multiply(0.22) } else { p.card },
                                    );
                                    if sel {
                                        painter.rect_stroke(
                                            rect,
                                            7.0,
                                            egui::Stroke::new(1.5_f32, ACCENT),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    // 极简线框缩略图：格子越多线越细
                                    let inner = rect.shrink(7.0);
                                    let w = l.slots.len();
                                    let gap = if w > 4 { 1.0 } else { 2.0 };
                                    for s in &l.slots {
                                        let r = egui::Rect::from_min_size(
                                            egui::pos2(
                                                inner.left() + s.x * inner.width(),
                                                inner.top() + s.y * inner.height(),
                                            ),
                                            egui::vec2(
                                                (s.w * inner.width() - gap).max(0.5),
                                                (s.h * inner.height() - gap).max(0.5),
                                            ),
                                        );
                                        painter.rect_filled(
                                            r,
                                            1.5,
                                            if sel { ACCENT.gamma_multiply(0.75) } else { p.dim },
                                        );
                                    }
                                    let resp = resp.on_hover_text(format!(
                                        "{} · {} 格",
                                        l.name,
                                        l.slots.len()
                                    ));
                                    if resp.clicked() {
                                        self.collage.set_layout(&l.id);
                                    }
                                }
                            });
                        }
                        ui.add_space(10.0);
                    });
            });
    }
}

// ---------------------------------------------------------------- 右栏

impl App {
    pub fn ui_right_collage(&mut self, ctx: &egui::Context, p: Pal) {
        egui::SidePanel::right("collage_side")
            .exact_width(268.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(14, 12)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // ---- 画幅 ----
                        group(ui, p, "画幅", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                for a in CollageAspect::all() {
                                    let sel = self.collage.cfg.aspect == a;
                                    if chip_btn(ui, p, a.label(), sel, 10.0, egui::vec2(50.0, 22.0))
                                        .clicked()
                                    {
                                        self.collage.set_aspect(a);
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // ---- 间距 ----
                        group(ui, p, "间距与圆角", |ui| {
                            let mut ch = false;
                            ch |= ui
                                .add(
                                    egui::Slider::new(&mut self.collage.cfg.outer_pad, 0.0..=12.0)
                                        .text("外边距")
                                        .fixed_decimals(1),
                                )
                                .changed();
                            ch |= ui
                                .add(
                                    egui::Slider::new(&mut self.collage.cfg.gutter, 0.0..=8.0)
                                        .text("格间距")
                                        .fixed_decimals(1),
                                )
                                .changed();
                            ch |= ui
                                .add(
                                    egui::Slider::new(&mut self.collage.cfg.radius, 0.0..=25.0)
                                        .text("圆角")
                                        .fixed_decimals(1),
                                )
                                .changed();
                            if ch {
                                self.collage.dirty = true;
                            }
                        });
                        ui.add_space(8.0);

                        // ---- 底色 ----
                        group(ui, p, "底色", |ui| {
                            let presets: [[u8; 3]; 6] = [
                                [255, 255, 255],
                                [244, 244, 246],
                                [20, 20, 22],
                                [250, 246, 238],
                                [232, 240, 248],
                                [243, 236, 244],
                            ];
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for c in presets {
                                    let sel = self.collage.cfg.bg_color == c;
                                    let (rect, resp) = ui
                                        .allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                                    let painter = ui.painter();
                                    painter.rect_filled(
                                        rect,
                                        13.0,
                                        egui::Color32::from_rgb(c[0], c[1], c[2]),
                                    );
                                    painter.circle_stroke(
                                        rect.center(),
                                        13.0,
                                        egui::Stroke::new(
                                            if sel { 2.0_f32 } else { 1.0_f32 },
                                            if sel { ACCENT } else { p.line },
                                        ),
                                    );
                                    if resp.clicked() {
                                        self.collage.cfg.bg_color = c;
                                        self.collage.dirty = true;
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // ---- 格子列表 ----
                        let n = self.collage.slots.len();
                        let filled = self.collage.filled();
                        group(ui, p, &format!("格子  {}/{}", filled, n), |ui| {
                            for i in 0..n {
                                let cur = self.collage.slots.get(i).cloned();
                                let label = match cur.as_ref().and_then(|s| s.photo_idx) {
                                    Some(fi) => self
                                        .files
                                        .get(fi)
                                        .and_then(|q| q.file_name())
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_else(|| format!("#{}", fi)),
                                    None => "空".to_string(),
                                };
                                let sel = self.collage.selected == i;
                                ui.horizontal(|ui| {
                                    if chip_btn(
                                        ui,
                                        p,
                                        &format!("{}", i + 1),
                                        sel,
                                        9.5,
                                        egui::vec2(22.0, 20.0),
                                    )
                                    .clicked()
                                    {
                                        self.collage.selected = i;
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(truncate_str(&label, 14))
                                                .size(9.5)
                                                .color(if sel { p.txt } else { p.dim }),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new("清").size(9.0).color(p.mute),
                                                    )
                                                    .fill(p.card_hi)
                                                    .corner_radius(5.0)
                                                    .min_size(egui::vec2(20.0, 18.0)),
                                                )
                                                .on_hover_text("清空这一格")
                                                .clicked()
                                            {
                                                self.collage.clear_slot(i);
                                            }
                                        },
                                    );
                                });
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("全部清空").size(9.5).color(p.dim),
                                        )
                                        .fill(p.card_hi)
                                        .corner_radius(6.0)
                                        .min_size(egui::vec2(64.0, 20.0)),
                                    )
                                    .clicked()
                                {
                                    self.collage.clear_all();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("整体随机").size(9.5).color(p.dim),
                                        )
                                        .fill(p.card_hi)
                                        .corner_radius(6.0)
                                        .min_size(egui::vec2(64.0, 20.0)),
                                    )
                                    .on_hover_text("把所有照片打乱后依次填满格子")
                                    .clicked()
                                {
                                    let mut idx: Vec<usize> = (0..self.files.len()).collect();
                                    // 简单洗牌（无需随机数依赖）
                                    let seed = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.subsec_nanos() as usize)
                                        .unwrap_or(1);
                                    for i in (1..idx.len()).rev() {
                                        let j = (seed.wrapping_mul(i + 7).wrapping_add(i * 31)) % (i + 1);
                                        idx.swap(i, j);
                                    }
                                    self.collage.clear_all();
                                    for fi in idx {
                                        if !self.collage.put_in_empty(fi) {
                                            break;
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_space(12.0);
                        if pill(ui, p, "导出拼图", true, ui.available_width().max(120.0)).clicked() {
                            self.do_export_collage(ctx);
                        }
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("点击底部胶片条 → 依次填入空位")
                                .size(9.0)
                                .color(p.mute),
                        );
                    });
            });
    }
}

fn truncate_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------- 画布

impl App {
    pub fn ui_canvas_collage(&mut self, ctx: &egui::Context, p: Pal) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                let status_h = 22.0;
                let area = egui::vec2(ui.available_width(), ui.available_height() - status_h);
                if self.collage.dirty || self.collage.tex.is_none() {
                    let files = self.files.clone();
                    self.collage.rebuild(ctx, &files, 1200);
                }
                let (rect, _resp) = ui.allocate_exact_size(area, egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, egui::CornerRadius::ZERO, p.bg);
                if self.files.is_empty() {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "打开文件夹后，点底胶片条把照片放进格子",
                        egui::FontId::proportional(12.0),
                        p.mute,
                    );
                } else if let Some(t) = self.collage.tex.as_ref() {
                    let size = t.size_vec2();
                    let k = (area.x / size.x).min(area.y / size.y).min(1.0);
                    let draw = egui::Rect::from_center_size(rect.center(), size * k);
                    // 相框式细边 + 轻投影，和单图预览观感一致
                    painter.rect_filled(
                        draw.expand(1.0).translate(egui::vec2(0.0, 2.0)),
                        2.0,
                        egui::Color32::from_black_alpha(if self.dark { 70 } else { 18 }),
                    );
                    painter.image(
                        t.id(),
                        draw,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    painter.rect_stroke(
                        draw.expand(0.5),
                        0.0,
                        egui::Stroke::new(1.0_f32, p.line),
                        egui::StrokeKind::Outside,
                    );
                }

                // ---- 状态行 ----
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let lay = self.collage.layout();
                    let (ow, oh) = self.collage.out_size;
                    let txt = format!(
                        "拼图 · {} · {}/{} 格 · 预览 {}×{}",
                        lay.name,
                        self.collage.filled(),
                        self.collage.slots.len(),
                        ow,
                        oh
                    );
                    ui.label(egui::RichText::new(txt).size(9.5).color(p.mute));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Ctrl+1 相框 · Ctrl+2 拼图 · Ctrl+E 导出")
                                .size(9.0)
                                .color(p.mute),
                        );
                    });
                });
            });
    }

    /// 拼图模式底部胶片条：点一下 = 填入下一个空位；已入格的照片右上角标序号
    pub fn ui_bottom_collage(&mut self, ctx: &egui::Context, p: Pal) {
        if self.files.is_empty() {
            return;
        }
        self.ensure_film(ctx);
        egui::TopBottomPanel::bottom("collage_film")
            .exact_height(96.0)
            .frame(
                egui::Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
                            for i in 0..self.files.len() {
                                let size = egui::vec2(96.0, 72.0);
                                let (r, resp) =
                                    ui.allocate_exact_size(size, egui::Sense::click());
                                let painter = ui.painter();
                                painter.rect_filled(r, 6.0, p.card);
                                if let Some(t) = self.film.get(&i) {
                                    painter.image(
                                        t.id(),
                                        r.shrink(2.0),
                                        egui::Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                }
                                // 已入格 → 右上角序号角标
                                if let Some(slot) = self.collage.slot_of(i) {
                                    let c = egui::pos2(r.right() - 11.0, r.top() + 11.0);
                                    painter.circle_filled(c, 8.5, ACCENT);
                                    painter.text(
                                        c,
                                        egui::Align2::CENTER_CENTER,
                                        format!("{}", slot + 1),
                                        egui::FontId::proportional(9.5),
                                        ON_ACCENT,
                                    );
                                    painter.rect_stroke(
                                        r.shrink(1.0),
                                        6.0,
                                        egui::Stroke::new(1.5_f32, ACCENT),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if resp.clicked() {
                                    if !self.collage.put_in_empty(i) {
                                        self.status = "格子已满，先清空一格或换版式".into();
                                    }
                                }
                            }
                        });
                    });
            });
    }
}

// ---------------------------------------------------------------- 导出

impl App {
    /// 拼图导出：后台线程加载原图 → `render_collage` 出高清 → 存 jpg（不写 embed 索引）
    pub fn do_export_collage(&mut self, ctx: &egui::Context) {
        if self.files.is_empty() {
            self.status = "没有可拼的照片".into();
            return;
        }
        if self.collage.filled() == 0 {
            self.status = "拼图还是空的".into();
            return;
        }
        let layout = self.collage.layout();
        let cfg = self.collage.cfg.clone();
        let slots = self.collage.slots.clone();
        let paths: Vec<Option<PathBuf>> = slots
            .iter()
            .map(|s| s.photo_idx.and_then(|i| self.files.get(i).cloned()))
            .collect();
        let dir = self
            .files
            .first()
            .and_then(|p| p.parent().map(|q| q.to_path_buf()))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let out = uniq_out(&dir, "拼图", "jpg");
        let target = if cfg.aspect.is_long() { 2000 } else { 4096 };

        let slot_state = self.collage_status.clone();
        *slot_state.lock().unwrap() = "正在导出拼图…".to_string();
        self.status = "开始导出拼图".into();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let imgs: Vec<Option<DynamicImage>> = paths
                .iter()
                .map(|p| p.as_ref().and_then(|q| image::open(q).ok()))
                .collect();
            let refs: Vec<Option<&DynamicImage>> = imgs.iter().map(|o| o.as_ref()).collect();
            let out_img = collage::render_collage(&layout, &cfg, &slots, &refs, target);
            let rgb: RgbImage = DynamicImage::ImageRgba8(out_img).to_rgb8();
            let msg = match rgb.save(&out) {
                Ok(_) => format!(
                    "已导出拼图 · {} ({}×{})",
                    out.file_name().unwrap_or_default().to_string_lossy(),
                    rgb.width(),
                    rgb.height()
                ),
                Err(e) => format!("拼图导出失败：{}", e),
            };
            *slot_state.lock().unwrap() = msg;
            ctx2.request_repaint();
        });
    }
}
