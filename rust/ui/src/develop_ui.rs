// 修图工作台（第三独立工作台）：方案 B 独立照片列表 / 非破坏性 .gs.json 配方 /
// 实时 RGB 直方图 / A/B 分屏对比 / 10 套胶片预设 / 批量复制参数与并发导出 / 发往相框与拼图

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use image::RgbImage;
use gleam_core::develop::{self, EditRecipe};
use gleam_core::{exif_write, icc};

use crate::theme::{chip_btn, group, segmented_switch, ui_slim_slider_fine, ACCENT, ON_ACCENT, Pal};
use crate::util::{fit_max, load_rgb};
use crate::{reserve_unique_out, write_reserved_atomic, App, WorkspaceMode};

#[derive(Clone, PartialEq)]
struct DevSnap {
    recipe: EditRecipe,
}

pub struct DevelopState {
    /// 独立照片列表（支持 JPG/PNG/WebP/TIFF 以及尼康 NEF/DNG/ARW/CR2/RAF）
    pub files: Vec<PathBuf>,
    pub file_idx: usize,
    pub files_generation: u64,
    pub film: HashMap<usize, egui::TextureHandle>,
    film_failed: std::collections::HashSet<usize>,
    film_rx: Option<std::sync::mpsc::Receiver<(u64, usize, Option<egui::ColorImage>)>>,
    film_started_gen: u64,
    src_failed: Option<(u64, usize)>,
    /// 每张照片独立的非破坏性修图配方
    pub recipes: HashMap<PathBuf, EditRecipe>,
    /// 当前编辑中的配方
    pub recipe: EditRecipe,
    /// 复制的参数（用于批量粘贴到其他照片）
    pub copied_recipe: Option<EditRecipe>,
    pub dirty: bool,
    /// A/B 分屏对比开关与分割线位置（0.05..0.95）
    pub split_compare: bool,
    pub split_pos: f32,
    /// 是否处于交互式裁剪模式（显示外圈暗罩 + 三分法网格 + 四角拖拽点）
    pub crop_mode: bool,
    /// 裁剪锁定比例（None = 自由比例，Some(w/h) = 固定比例）
    pub crop_aspect: Option<f32>,
    pub zoom: f32,
    pub pan: egui::Vec2,
    /// 当前加载的原图预览底图（按 preview_max_side 缩放，避免拖动滑块时重复解码）
    src_for: Option<(u64, usize, u32)>,
    src_rgb: Option<RgbImage>,
    src_fast: Option<RgbImage>,
    /// 14-bit 线性光 RAW 显影轨（后台 rawler 解码完成后无缝升级，保留 >1.0 高光余量）
    src_lin: Option<develop::LinearImage>,
    src_lin_fast: Option<develop::LinearImage>,
    lin_rx: Option<std::sync::mpsc::Receiver<((u64, usize, u32), Option<(develop::LinearImage, develop::LinearImage)>)>>,
    lin_loading: bool,
    orig_tex: Option<egui::TextureHandle>,
    edit_tex: Option<egui::TextureHandle>,
    hist: ([u32; 256], [u32; 256], [u32; 256], [u32; 256]),
    pub out_size: (u32, u32),
    pub last_render_ms: f32,
    /// 拖动期 25ms 节流与松手高清补渲
    last_drag_rebuild: std::time::Instant,
    need_hi_res: bool,
    /// 独立事务型撤销栈
    undo_stack: Vec<DevSnap>,
    redo_stack: Vec<DevSnap>,
    pending_undo: Option<DevSnap>,
    /// 导出设置
    pub out_format: String,
    pub quality: u8,
    pub max_side: u32,
    pub export_running: Arc<std::sync::atomic::AtomicBool>,
    pub export_cancel: Arc<std::sync::atomic::AtomicBool>,
    pub export_status: Arc<std::sync::Mutex<String>>,
    pub export_errors: Arc<std::sync::Mutex<String>>,
    /// 右栏子标签：0 = 调色，1 = 裁剪与细节
    pub right_tab: u8,
    /// 底栏「按住看原图」按钮按压状态
    pub hold_orig_btn: bool,
}

impl Default for DevelopState {
    fn default() -> Self {
        DevelopState {
            files: Vec::new(),
            file_idx: 0,
            files_generation: 1,
            film: HashMap::new(),
            film_failed: std::collections::HashSet::new(),
            film_rx: None,
            film_started_gen: 0,
            src_failed: None,
            recipes: HashMap::new(),
            recipe: EditRecipe::default(),
            copied_recipe: None,
            dirty: true,
            split_compare: false,
            split_pos: 0.5,
            crop_mode: false,
            crop_aspect: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            src_for: None,
            src_rgb: None,
            src_fast: None,
            src_lin: None,
            src_lin_fast: None,
            lin_rx: None,
            lin_loading: false,
            orig_tex: None,
            edit_tex: None,
            hist: ([0; 256], [0; 256], [0; 256], [0; 256]),
            out_size: (0, 0),
            last_render_ms: 0.0,
            last_drag_rebuild: std::time::Instant::now(),
            need_hi_res: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_undo: None,
            out_format: "jpg".to_string(),
            quality: 95,
            max_side: 0,
            export_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            export_cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            export_status: Arc::new(std::sync::Mutex::new(String::new())),
            export_errors: Arc::new(std::sync::Mutex::new(String::new())),
            right_tab: 0,
            hold_orig_btn: false,
        }
    }
}

impl DevelopState {
    pub fn has_linear_raw(&self) -> bool {
        self.src_lin.is_some()
    }

    pub fn cur_path(&self) -> Option<&PathBuf> {
        self.files.get(self.file_idx)
    }

    pub fn set_files(&mut self, files: Vec<PathBuf>) {
        self.save_cur_recipe_mem();
        self.files = files;
        self.file_idx = 0;
        self.files_generation = self.files_generation.wrapping_add(1);
        self.film.clear();
        self.film_failed.clear();
        self.film_rx = None;
        self.film_started_gen = 0;
        self.src_failed = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_undo = None;
        self.src_for = None;
        self.src_rgb = None;
        self.src_fast = None;
        self.src_lin = None;
        self.src_lin_fast = None;
        self.lin_rx = None;
        self.lin_loading = false;
        self.orig_tex = None;
        self.edit_tex = None;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        self.load_cur_recipe();
        self.dirty = true;
    }

    pub fn select_idx(&mut self, idx: usize) {
        if idx >= self.files.len() || idx == self.file_idx {
            return;
        }
        self.save_cur_recipe_mem();
        self.file_idx = idx;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_undo = None;
        self.load_cur_recipe();
        self.dirty = true;
    }

    fn save_cur_recipe_mem(&mut self) {
        if let Some(p) = self.files.get(self.file_idx).cloned() {
            self.recipes.insert(p, self.recipe.clone());
        }
    }

    fn load_cur_recipe(&mut self) {
        if let Some(p) = self.files.get(self.file_idx).cloned() {
            if let Some(r) = self.recipes.get(&p).cloned() {
                self.recipe = r;
            } else if let Some(r) = develop::load_sidecar(&p) {
                self.recipes.insert(p, r.clone());
                self.recipe = r;
            } else {
                self.recipe = EditRecipe::default();
            }
        } else {
            self.recipe = EditRecipe::default();
        }
    }

    pub fn push_undo(&mut self) {
        let snap = DevSnap { recipe: self.recipe.clone() };
        if self.undo_stack.last() == Some(&snap) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn begin_tx(&mut self) {
        if self.pending_undo.is_none() {
            self.pending_undo = Some(DevSnap { recipe: self.recipe.clone() });
        }
    }

    pub fn commit_tx(&mut self) {
        if let Some(before) = self.pending_undo.take() {
            let after = DevSnap { recipe: self.recipe.clone() };
            if before != after {
                if self.undo_stack.last() != Some(&before) {
                    self.undo_stack.push(before);
                    if self.undo_stack.len() > 40 {
                        self.undo_stack.remove(0);
                    }
                }
                self.redo_stack.clear();
                self.save_cur_recipe_mem();
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(DevSnap { recipe: self.recipe.clone() });
            self.recipe = prev.recipe;
            self.save_cur_recipe_mem();
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(DevSnap { recipe: self.recipe.clone() });
            self.recipe = next.recipe;
            self.save_cur_recipe_mem();
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// 后台线程解码修图胶片条缩略图（不阻塞主线程，坏图记录失败不再重解）
    pub fn ensure_film(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.film_rx.as_ref() {
            let mut uploaded = 0usize;
            while uploaded < 6 {
                match rx.try_recv() {
                    Ok((gen_id, i, Some(ci))) => {
                        if gen_id == self.files_generation {
                            let th = ctx.load_texture(
                                format!("dfilm_{}_{}", gen_id, i),
                                ci,
                                egui::TextureOptions::LINEAR,
                            );
                            self.film.insert(i, th);
                            uploaded += 1;
                        }
                    }
                    Ok((gen_id, i, None)) => {
                        if gen_id == self.files_generation {
                            self.film_failed.insert(i);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint();
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.film_rx = None;
                        break;
                    }
                }
            }
        }
        if self.film_started_gen == self.files_generation || self.files.is_empty() {
            return;
        }
        self.film_started_gen = self.files_generation;
        let gen_id = self.files_generation;
        let list: Vec<(usize, PathBuf)> = self
            .files
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.film.contains_key(i) && !self.film_failed.contains(i))
            .map(|(i, p)| (i, p.clone()))
            .collect();
        if list.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.film_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            for (i, path) in list {
                let ci = load_rgb(&path).map(|rgb| {
                    let small = fit_max(&rgb, 144);
                    egui::ColorImage::from_rgb(
                        [small.width() as usize, small.height() as usize],
                        small.as_raw(),
                    )
                });
                if tx.send((gen_id, i, ci)).is_err() {
                    break;
                }
                ctx2.request_repaint();
            }
        });
    }

    fn poll_linear(&mut self, ctx: &egui::Context, key: (u64, usize, u32)) {
        if let Some(rx) = self.lin_rx.as_ref() {
            match rx.try_recv() {
                Ok((k, Some((hi_lin, fast_lin)))) => {
                    self.lin_rx = None;
                    self.lin_loading = false;
                    if k == key {
                        self.src_lin = Some(hi_lin);
                        self.src_lin_fast = Some(fast_lin);
                        self.dirty = true;
                        ctx.request_repaint();
                    }
                }
                Ok((_, None)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.lin_rx = None;
                    self.lin_loading = false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
            }
        }
    }

    fn ensure_src(&mut self, ctx: &egui::Context, max_side: u32) -> bool {
        let key = (self.files_generation, self.file_idx, max_side);
        self.poll_linear(ctx, key);
        if self.src_for == Some(key) && self.src_rgb.is_some() {
            return true;
        }
        if self.src_failed == Some((self.files_generation, self.file_idx)) {
            return false;
        }
        self.src_lin = None;
        self.src_lin_fast = None;
        self.lin_rx = None;
        self.lin_loading = false;
        let Some(path) = self.files.get(self.file_idx).cloned() else {
            self.src_rgb = None;
            self.src_fast = None;
            self.orig_tex = None;
            self.edit_tex = None;
            self.src_failed = None;
            return false;
        };
        let Some(full) = load_rgb(&path) else {
            // 解码失败立即清空旧纹理并标记失败，绝不显示上一张照片或每帧死循环重解
            self.src_rgb = None;
            self.src_fast = None;
            self.orig_tex = None;
            self.edit_tex = None;
            self.src_for = None;
            self.src_failed = Some((self.files_generation, self.file_idx));
            return false;
        };
        self.src_failed = None;
        let hi_limit = max_side.max(720);
        let hi = fit_max(&full, hi_limit);
        let fast = fit_max(&hi, 720);
        let ci = egui::ColorImage::from_rgb([hi.width() as usize, hi.height() as usize], hi.as_raw());
        match self.orig_tex.as_mut() {
            Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
            None => self.orig_tex = Some(ctx.load_texture("dev_orig", ci, egui::TextureOptions::LINEAR)),
        }
        self.out_size = (full.width(), full.height());
        self.src_rgb = Some(hi);
        self.src_fast = Some(fast);
        self.src_for = Some(key);
        self.dirty = true;

        // RAW 双轨：先用内嵌预览秒开，同时后台用 rawler 解出 14-bit 线性光数据无缝升级
        if gleam_core::raw::can_develop(&path) {
            let (tx, rx) = std::sync::mpsc::channel();
            self.lin_rx = Some(rx);
            self.lin_loading = true;
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let res = gleam_core::raw::decode_linear(&path).map(|lin| {
                    let hi_l = lin.downscale(hi_limit);
                    let fast_l = hi_l.downscale(720);
                    (hi_l, fast_l)
                });
                let _ = tx.send((key, res));
                ctx2.request_repaint();
            });
        }
        true
    }

    fn rebuild(&mut self, ctx: &egui::Context, fast_mode: bool) {
        let t0 = std::time::Instant::now();
        let lin_src = if fast_mode {
            self.src_lin_fast.as_ref().or(self.src_lin.as_ref())
        } else {
            self.src_lin.as_ref()
        };
        let out = if let Some(lin) = lin_src {
            if self.crop_mode {
                develop::develop_linear_uncropped(lin, &self.recipe)
            } else {
                develop::develop_linear(lin, &self.recipe)
            }
        } else {
            let src = if fast_mode {
                self.src_fast.as_ref().or(self.src_rgb.as_ref())
            } else {
                self.src_rgb.as_ref()
            };
            let Some(img) = src else { return };
            if self.crop_mode {
                develop::apply_develop_uncropped(img, &self.recipe)
            } else {
                develop::apply_develop(img, &self.recipe)
            }
        };
        self.hist = develop::compute_histogram(&out);
        self.last_render_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let ci = egui::ColorImage::from_rgb([out.width() as usize, out.height() as usize], out.as_raw());
        match self.edit_tex.as_mut() {
            Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
            None => self.edit_tex = Some(ctx.load_texture("dev_edit", ci, egui::TextureOptions::LINEAR)),
        }
        self.dirty = false;
    }
}

// ---------------------------------------------------------------- 左栏：胶片预设与批量配方

impl App {
    pub fn ui_left_develop(&mut self, ctx: &egui::Context, p: Pal) {
        egui::SidePanel::left("dev_presets")
            .exact_width(232.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(14, 12)))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("胶片与风格预设").size(10.5).color(p.dim));
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (name, desc, preset) in develop::builtin_presets() {
                            let is_cur = self.develop.recipe == preset;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 44.0),
                                egui::Sense::click(),
                            );
                            let hov = ctx.animate_bool(resp.id, resp.hovered());
                            let pt = ui.painter();
                            pt.rect_filled(
                                rect,
                                9.0,
                                if is_cur {
                                    ACCENT.gamma_multiply(0.18)
                                } else if hov > 0.05 {
                                    p.card_hi
                                } else {
                                    p.card
                                },
                            );
                            pt.rect_stroke(
                                rect,
                                9.0,
                                egui::Stroke::new(
                                    if is_cur { 1.4_f32 } else { 1.0_f32 },
                                    if is_cur { ACCENT } else { p.line },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            pt.text(
                                rect.min + egui::vec2(10.0, 9.0),
                                egui::Align2::LEFT_TOP,
                                name,
                                egui::FontId::proportional(11.5),
                                if is_cur { ACCENT } else { p.txt },
                            );
                            pt.text(
                                rect.min + egui::vec2(10.0, 25.0),
                                egui::Align2::LEFT_TOP,
                                desc,
                                egui::FontId::proportional(9.0),
                                p.mute,
                            );
                            if resp.clicked() {
                                self.develop.push_undo();
                                self.develop.recipe = preset;
                                self.develop.save_cur_recipe_mem();
                                self.develop.dirty = true;
                            }
                            ui.add_space(4.0);
                        }

                        ui.add_space(8.0);
                        group(ui, p, "配方与批量同步", |ui| {
                            if chip_btn(ui, p, "保存留底配方 (.gs.json)", true, 9.5, egui::vec2(ui.available_width(), 24.0))
                                .on_hover_text("无损保存当前调色参数到原图同目录，下次打开自动恢复")
                                .clicked()
                            {
                                if let Some(path) = self.develop.cur_path().cloned() {
                                    match develop::save_sidecar(&path, &self.develop.recipe) {
                                        Ok(_) => self.show_toast("已保存非破坏性配方 .gs.json"),
                                        Err(e) => self.show_toast(format!("保存配方失败：{}", e)),
                                    }
                                }
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if chip_btn(ui, p, "复制参数", false, 9.5, egui::vec2(82.0, 22.0)).clicked() {
                                    self.develop.copied_recipe = Some(self.develop.recipe.clone());
                                    self.show_toast("已复制当前修图参数");
                                }
                                if ui
                                    .add_enabled(
                                        self.develop.copied_recipe.is_some(),
                                        egui::Button::new(egui::RichText::new("粘贴本图").size(9.5).color(p.dim))
                                            .fill(p.card_hi)
                                            .corner_radius(11.0)
                                            .min_size(egui::vec2(82.0, 22.0)),
                                    )
                                    .clicked()
                                {
                                    if let Some(c) = self.develop.copied_recipe.clone() {
                                        self.develop.push_undo();
                                        self.develop.recipe = c;
                                        self.develop.save_cur_recipe_mem();
                                        self.develop.dirty = true;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            if chip_btn(ui, p, "套用当前参数到全部照片", false, 9.5, egui::vec2(ui.available_width(), 22.0))
                                .on_hover_text("批量修图：将当前调色配方同步到本工作台所有照片")
                                .clicked()
                            {
                                let r = self.develop.recipe.clone();
                                let n = self.develop.files.len();
                                for f in self.develop.files.clone() {
                                    self.develop.recipes.insert(f, r.clone());
                                }
                                self.show_toast(format!("已将调色参数批量套用到 {} 张照片（内存中，可按需批量保存）", n));
                            }
                            ui.add_space(4.0);
                            if chip_btn(ui, p, "批量保存全部 .gs.json", false, 9.5, egui::vec2(ui.available_width(), 22.0))
                                .on_hover_text("将本工作台所有已调色照片的配方写入原图同级 .gs.json")
                                .clicked()
                            {
                                self.develop.save_cur_recipe_mem();
                                let mut saved = 0usize;
                                for (fp, rc) in self.develop.recipes.clone() {
                                    if !rc.is_identity() && develop::save_sidecar(&fp, &rc).is_ok() {
                                        saved += 1;
                                    }
                                }
                                self.show_toast(format!("已批量保存 {} 份 .gs.json 留底配方", saved));
                            }
                            ui.add_space(4.0);
                            if chip_btn(ui, p, "重置本图参数", false, 9.5, egui::vec2(ui.available_width(), 22.0)).clicked() {
                                self.develop.push_undo();
                                self.develop.recipe = EditRecipe::default();
                                self.develop.save_cur_recipe_mem();
                                self.develop.dirty = true;
                            }
                        });
                    });
            });
    }
}

// ---------------------------------------------------------------- 右栏：直方图 + 调色滑块 + 导出

impl App {
    pub fn ui_right_develop(&mut self, ctx: &egui::Context, p: Pal) {
        egui::SidePanel::right("dev_side")
            .exact_width(296.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(12, 10)))
            .show(ctx, |ui| {
                // 顶部双子标签（调色 | 裁剪与细节）
                if let Some(tab) = segmented_switch(
                    ui,
                    p,
                    "dev_rtab",
                    "调色",
                    "裁剪与细节",
                    self.develop.right_tab == 1,
                    ui.available_width(),
                    28.0,
                ) {
                    self.develop.right_tab = tab as u8;
                }
                ui.add_space(6.0);

                let fine = self.fine_tune;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("调色精度").size(9.5).color(p.mute));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chip_btn(
                            ui,
                            p,
                            if fine { "微调 0.01% · 开" } else { "微调 0.01%" },
                            fine,
                            9.5,
                            egui::vec2(88.0, 20.0),
                        )
                        .clicked()
                        {
                            self.fine_tune = !self.fine_tune;
                        }
                    });
                });
                ui.add_space(6.0);

                let footer_h = 46.0;
                let scroll_h = (ui.available_height() - footer_h).max(120.0);

                egui::ScrollArea::vertical()
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let ch = std::cell::Cell::new(false);
                        let started = std::cell::Cell::new(false);
                        let stopped = std::cell::Cell::new(false);

                        let sl = |ui: &mut egui::Ui, lbl: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, def: f32, dec: usize, sfx: &str| {
                            let r = ui_slim_slider_fine(ui, p, lbl, v, range, def, dec, sfx, fine);
                            if r.drag_started() { started.set(true); }
                            if r.changed() { ch.set(true); }
                            if r.drag_stopped() { stopped.set(true); }
                        };

                        if self.develop.right_tab == 0 {
                            // ---- Tab 0：调色（直方图 + 光影 + 色彩与白平衡）----
                            group(ui, p, "RGB 直方图", |ui| {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 76.0),
                                    egui::Sense::hover(),
                                );
                                let pt = ui.painter();
                                let dark = self.dark;
                                let well_bg = if dark {
                                    egui::Color32::from_rgb(15, 16, 19)
                                } else {
                                    egui::Color32::from_rgb(240, 241, 244)
                                };
                                pt.rect_filled(rect, 6.0, well_bg);
                                pt.rect_stroke(
                                    rect,
                                    6.0,
                                    egui::Stroke::new(1.0_f32, if dark { p.line } else { p.border }),
                                    egui::StrokeKind::Inside,
                                );

                                // 专业 5 区参考竖线（黑场 | 阴影 | 曝光 | 高光 | 白场）+ 中线
                                let grid_col = if dark {
                                    egui::Color32::from_white_alpha(15)
                                } else {
                                    egui::Color32::from_black_alpha(16)
                                };
                                for k in 1..=4 {
                                    let gx = rect.left() + rect.width() * (k as f32 * 0.2);
                                    pt.line_segment(
                                        [egui::pos2(gx, rect.top() + 2.0), egui::pos2(gx, rect.bottom() - 2.0)],
                                        egui::Stroke::new(1.0_f32, grid_col),
                                    );
                                }
                                let mid_y = rect.center().y;
                                pt.line_segment(
                                    [egui::pos2(rect.left() + 2.0, mid_y), egui::pos2(rect.right() - 2.0, mid_y)],
                                    egui::Stroke::new(1.0_f32, grid_col),
                                );

                                let (hr, hg, hb, hl) = &self.develop.hist;
                                // 3 点轻度平滑（保留首尾 0/255 原始值用于溢出检测），消除毛刺锯齿
                                let smooth = |src: &[u32; 256]| -> [f32; 256] {
                                    let mut out = [0.0f32; 256];
                                    out[0] = src[0] as f32;
                                    out[255] = src[255] as f32;
                                    for i in 1..255 {
                                        out[i] = src[i - 1] as f32 * 0.25 + src[i] as f32 * 0.5 + src[i + 1] as f32 * 0.25;
                                    }
                                    out
                                };
                                let sr = smooth(hr);
                                let sg = smooth(hg);
                                let sb = smooth(hb);
                                let sl_arr = smooth(hl);

                                // 优先用中间 3..253 档位确定归一化峰值，防止极端黑/白溢出尖峰压扁整条曲线
                                let mut max_v = 0.0f32;
                                for i in 3..253 {
                                    max_v = max_v.max(sr[i]).max(sg[i]).max(sb[i]);
                                }
                                if max_v < 1.0 {
                                    for i in 0..256 {
                                        max_v = max_v.max(sr[i]).max(sg[i]).max(sb[i]);
                                    }
                                }
                                let max_v = max_v.max(1.0);

                                // Lightroom / Photoshop 标准加色叠层色板（按日/夜间自适应对比度）
                                let c_rgb = if dark { egui::Color32::from_rgb(176, 180, 188) } else { egui::Color32::from_rgb(112, 117, 126) };
                                let c_r   = if dark { egui::Color32::from_rgb(226, 66, 66) }   else { egui::Color32::from_rgb(218, 56, 56) };
                                let c_g   = if dark { egui::Color32::from_rgb(56, 190, 92) }   else { egui::Color32::from_rgb(42, 168, 78) };
                                let c_b   = if dark { egui::Color32::from_rgb(64, 134, 240) }  else { egui::Color32::from_rgb(50, 118, 224) };
                                let c_rg  = if dark { egui::Color32::from_rgb(218, 188, 50) }  else { egui::Color32::from_rgb(212, 164, 26) };
                                let c_gb  = if dark { egui::Color32::from_rgb(44, 184, 198) }  else { egui::Color32::from_rgb(30, 162, 178) };
                                let c_rb  = if dark { egui::Color32::from_rgb(198, 76, 186) }  else { egui::Color32::from_rgb(184, 70, 174) };

                                let inner = rect.shrink2(egui::vec2(2.0, 2.0));
                                let bw = inner.width() / 256.0;
                                let max_h = inner.height() - 2.0;
                                let mut luma_pts: Vec<egui::Pos2> = Vec::with_capacity(256);

                                for i in 0..256 {
                                    let norm = |v: f32| -> f32 {
                                        (v / max_v).clamp(0.0, 1.0).powf(0.75) * max_h
                                    };
                                    let h_r = norm(sr[i]);
                                    let h_g = norm(sg[i]);
                                    let h_b = norm(sb[i]);
                                    let h_l = norm(sl_arr[i]);

                                    let x0 = inner.left() + i as f32 * bw;
                                    let x1 = (x0 + bw).max(x0 + 0.9);
                                    luma_pts.push(egui::pos2((x0 + x1) * 0.5, inner.bottom() - h_l));

                                    // 逐列按高度排序，分三段绘制真实光学重叠（R+G+B 灰白 / 双通道黄青品 / 单通道红绿蓝）
                                    let mut chs = [(h_r, 0u8), (h_g, 1u8), (h_b, 2u8)];
                                    if chs[0].0 > chs[1].0 { chs.swap(0, 1); }
                                    if chs[1].0 > chs[2].0 { chs.swap(1, 2); }
                                    if chs[0].0 > chs[1].0 { chs.swap(0, 1); }

                                    let (h0, _) = chs[0];
                                    let (h1, id1) = chs[1];
                                    let (h2, id2) = chs[2];

                                    if h0 > 0.4 {
                                        pt.rect_filled(
                                            egui::Rect::from_min_max(
                                                egui::pos2(x0, inner.bottom() - h0),
                                                egui::pos2(x1, inner.bottom()),
                                            ),
                                            0.0,
                                            c_rgb,
                                        );
                                    }
                                    if h1 - h0 > 0.3 {
                                        let pair_col = match (id1.min(id2), id1.max(id2)) {
                                            (0, 1) => c_rg,
                                            (1, 2) => c_gb,
                                            _ => c_rb,
                                        };
                                        pt.rect_filled(
                                            egui::Rect::from_min_max(
                                                egui::pos2(x0, inner.bottom() - h1),
                                                egui::pos2(x1, inner.bottom() - h0),
                                            ),
                                            0.0,
                                            pair_col,
                                        );
                                    }
                                    if h2 - h1 > 0.3 {
                                        let top_col = match id2 {
                                            0 => c_r,
                                            1 => c_g,
                                            _ => c_b,
                                        };
                                        pt.rect_filled(
                                            egui::Rect::from_min_max(
                                                egui::pos2(x0, inner.bottom() - h2),
                                                egui::pos2(x1, inner.bottom() - h1),
                                            ),
                                            0.0,
                                            top_col,
                                        );
                                    }
                                }

                                // 1px 亮度轮廓线（便于一眼判断整体曝光重心）
                                if luma_pts.len() >= 2 {
                                    let luma_stroke = if dark {
                                        egui::Color32::from_white_alpha(135)
                                    } else {
                                        egui::Color32::from_black_alpha(110)
                                    };
                                    pt.add(egui::Shape::line(luma_pts, egui::Stroke::new(1.0_f32, luma_stroke)));
                                }

                                // 左右上角暗部/高光溢出三角指示灯（参考 Lightroom）
                                let total_px: u32 = hl.iter().sum::<u32>().max(1);
                                let clip_thresh = (total_px as f32 * 0.003).max(4.0) as u32;
                                let shadow_clip = hr[0].max(hg[0]).max(hb[0]) >= clip_thresh;
                                let hi_clip = hr[255].max(hg[255]).max(hb[255]) >= clip_thresh;
                                let s_col = if shadow_clip {
                                    egui::Color32::from_rgb(76, 152, 255)
                                } else if dark {
                                    egui::Color32::from_white_alpha(28)
                                } else {
                                    egui::Color32::from_black_alpha(26)
                                };
                                let h_col = if hi_clip {
                                    egui::Color32::from_rgb(245, 76, 68)
                                } else if dark {
                                    egui::Color32::from_white_alpha(28)
                                } else {
                                    egui::Color32::from_black_alpha(26)
                                };
                                pt.add(egui::Shape::convex_polygon(
                                    vec![
                                        egui::pos2(rect.left() + 5.0, rect.top() + 5.0),
                                        egui::pos2(rect.left() + 12.0, rect.top() + 5.0),
                                        egui::pos2(rect.left() + 5.0, rect.top() + 12.0),
                                    ],
                                    s_col,
                                    egui::Stroke::NONE,
                                ));
                                pt.add(egui::Shape::convex_polygon(
                                    vec![
                                        egui::pos2(rect.right() - 5.0, rect.top() + 5.0),
                                        egui::pos2(rect.right() - 12.0, rect.top() + 5.0),
                                        egui::pos2(rect.right() - 5.0, rect.top() + 12.0),
                                    ],
                                    h_col,
                                    egui::Stroke::NONE,
                                ));

                                resp.on_hover_text(format!(
                                    "黑场 · 阴影 · 曝光 · 高光 · 白场
暗部死黑：{}  |  高光溢出：{}",
                                    if shadow_clip { "有裁切" } else { "正常" },
                                    if hi_clip { "有裁切" } else { "正常" }
                                ));
                            });
                            ui.add_space(6.0);

                            group(ui, p, "光影（线性曝光）", |ui| {
                                sl(ui, "曝光", &mut self.develop.recipe.exposure, -3.0..=3.0, 0.0, 2, "EV");
                                sl(ui, "对比度", &mut self.develop.recipe.contrast, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "高光", &mut self.develop.recipe.highlights, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "阴影", &mut self.develop.recipe.shadows, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "白场", &mut self.develop.recipe.whites, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "黑场", &mut self.develop.recipe.blacks, -100.0..=100.0, 0.0, 1, "");
                            });
                            ui.add_space(6.0);

                            group(ui, p, "色彩与白平衡", |ui| {
                                sl(ui, "色温", &mut self.develop.recipe.temp, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "色调", &mut self.develop.recipe.tint, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "自然饱和", &mut self.develop.recipe.vibrance, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "饱和度", &mut self.develop.recipe.saturation, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "阴影偏色", &mut self.develop.recipe.shadow_tint, -100.0..=100.0, 0.0, 1, "");
                                let mut bw_val = self.develop.recipe.bw;
                                if ui
                                    .checkbox(
                                        &mut bw_val,
                                        egui::RichText::new("黑白单色模式").size(10.0).color(p.dim),
                                    )
                                    .changed()
                                {
                                    self.develop.push_undo();
                                    self.develop.recipe.bw = bw_val;
                                    ch.set(true);
                                }
                            });
                        } else {
                            // ---- Tab 1：裁剪与细节（裁剪旋转 + 降噪/质感 + 导出参数）----
                            group(ui, p, "裁剪与旋转", |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    if chip_btn(
                                        ui,
                                        p,
                                        if self.develop.crop_mode { "完成裁剪 ✓" } else { "进入裁剪" },
                                        self.develop.crop_mode,
                                        9.5,
                                        egui::vec2(78.0, 24.0),
                                    )
                                    .on_hover_text("在画布上自由拖动四角或移动裁剪框（三分法网格）")
                                    .clicked()
                                    {
                                        self.develop.crop_mode = !self.develop.crop_mode;
                                        if self.develop.crop_mode {
                                            self.develop.split_compare = false;
                                            self.develop.zoom = 1.0;
                                            self.develop.pan = egui::Vec2::ZERO;
                                        }
                                        self.develop.dirty = true;
                                    }
                                    if chip_btn(ui, p, "转90°", false, 9.5, egui::vec2(46.0, 24.0)).clicked() {
                                        self.develop.push_undo();
                                        self.develop.recipe.rot90 = (self.develop.recipe.rot90 + 1) % 4;
                                        self.develop.save_cur_recipe_mem();
                                        self.develop.dirty = true;
                                    }
                                    if chip_btn(ui, p, "水平", self.develop.recipe.flip_h, 9.5, egui::vec2(38.0, 24.0))
                                        .on_hover_text("水平镜像翻转")
                                        .clicked()
                                    {
                                        self.develop.push_undo();
                                        self.develop.recipe.flip_h = !self.develop.recipe.flip_h;
                                        self.develop.save_cur_recipe_mem();
                                        self.develop.dirty = true;
                                    }
                                    if chip_btn(ui, p, "垂直", self.develop.recipe.flip_v, 9.5, egui::vec2(38.0, 24.0))
                                        .on_hover_text("垂直翻转")
                                        .clicked()
                                    {
                                        self.develop.push_undo();
                                        self.develop.recipe.flip_v = !self.develop.recipe.flip_v;
                                        self.develop.save_cur_recipe_mem();
                                        self.develop.dirty = true;
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    let img_ratio = self
                                        .develop
                                        .src_rgb
                                        .as_ref()
                                        .map(|im| {
                                            if self.develop.recipe.rot90 % 2 == 1 {
                                                im.height() as f32 / im.width().max(1) as f32
                                            } else {
                                                im.width() as f32 / im.height().max(1) as f32
                                            }
                                        })
                                        .unwrap_or(1.5);
                                    for (lbl, ar) in [
                                        ("自由", None),
                                        ("1:1", Some(1.0f32)),
                                        ("3:2", Some(1.5)),
                                        ("4:3", Some(4.0 / 3.0)),
                                        ("4:5", Some(0.8)),
                                        ("16:9", Some(16.0 / 9.0)),
                                        ("9:16", Some(9.0 / 16.0)),
                                    ] {
                                        let sel = self
                                            .develop
                                            .crop_aspect
                                            .map(|a| ar.map(|b| (a - b).abs() < 0.01).unwrap_or(false))
                                            .unwrap_or(ar.is_none());
                                        if chip_btn(ui, p, lbl, sel, 9.5, egui::vec2(42.0, 20.0)).clicked() {
                                            self.develop.push_undo();
                                            self.develop.crop_aspect = ar;
                                            self.develop.crop_mode = true;
                                            self.develop.split_compare = false;
                                            if let Some(target_r) = ar {
                                                let (nw, nh) = if target_r >= img_ratio {
                                                    (1.0f32, (img_ratio / target_r).clamp(0.1, 1.0))
                                                } else {
                                                    ((target_r / img_ratio).clamp(0.1, 1.0), 1.0f32)
                                                };
                                                self.develop.recipe.crop = [
                                                    (1.0 - nw) * 0.5,
                                                    (1.0 - nh) * 0.5,
                                                    nw,
                                                    nh,
                                                ];
                                            }
                                            self.develop.save_cur_recipe_mem();
                                            self.develop.dirty = true;
                                        }
                                    }
                                    if self.develop.recipe.has_crop()
                                        || self.develop.recipe.rot90 != 0
                                        || self.develop.recipe.flip_h
                                        || self.develop.recipe.flip_v
                                    {
                                        if chip_btn(ui, p, "重置裁剪", false, 9.5, egui::vec2(58.0, 20.0)).clicked() {
                                            self.develop.push_undo();
                                            self.develop.recipe.reset_crop();
                                            self.develop.crop_aspect = None;
                                            self.develop.save_cur_recipe_mem();
                                            self.develop.dirty = true;
                                        }
                                    }
                                });
                            });
                            ui.add_space(6.0);

                            group(ui, p, "细节与胶片氛围", |ui| {
                                sl(ui, "色彩降噪", &mut self.develop.recipe.denoise_color, 0.0..=100.0, 0.0, 0, "");
                                sl(ui, "亮度降噪", &mut self.develop.recipe.denoise_luma, 0.0..=100.0, 0.0, 0, "");
                                sl(ui, "清晰度", &mut self.develop.recipe.clarity, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "锐化", &mut self.develop.recipe.sharpen, 0.0..=100.0, 0.0, 1, "");
                                sl(ui, "暗角", &mut self.develop.recipe.vignette, -100.0..=100.0, 0.0, 1, "");
                                sl(ui, "颗粒", &mut self.develop.recipe.grain, 0.0..=100.0, 0.0, 1, "");
                                sl(ui, "褪色", &mut self.develop.recipe.fade, 0.0..=100.0, 0.0, 1, "");
                            });
                            ui.add_space(6.0);

                            group(ui, p, "导出参数（支持 ICC 透传）", |ui| {
                                ui.horizontal(|ui| {
                                    for (v, lbl) in [("jpg", "JPG"), ("png", "PNG")] {
                                        if chip_btn(ui, p, lbl, self.develop.out_format == v, 10.0, egui::vec2(52.0, 22.0)).clicked() {
                                            self.develop.out_format = v.to_string();
                                        }
                                    }
                                });
                                if self.develop.out_format == "jpg" {
                                    let mut q = self.develop.quality as f32;
                                    if ui_slim_slider_fine(ui, p, "画质", &mut q, 60.0..=100.0, 95.0, 0, "", false).changed() {
                                        self.develop.quality = q.round().clamp(60.0, 100.0) as u8;
                                    }
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    for (v, lbl) in [(0u32, "原始"), (4096, "4096"), (2560, "2560"), (1920, "1920")] {
                                        if chip_btn(ui, p, lbl, self.develop.max_side == v, 9.5, egui::vec2(48.0, 22.0)).clicked() {
                                            self.develop.max_side = v;
                                        }
                                    }
                                });
                            });
                        }

                        if started.get() {
                            self.develop.begin_tx();
                        }
                        if ch.get() {
                            self.develop.dirty = true;
                            self.develop.save_cur_recipe_mem();
                        }
                        if stopped.get() {
                            self.develop.commit_tx();
                        }
                    });

                // ---- 底部固定导出栏（切换标签或滚动始终可见）----
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let bw = ((ui.available_width() - 8.0) * 0.5).max(80.0);
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("导出当前").size(11.5).color(p.txt))
                                .fill(p.card_hi)
                                .corner_radius(12.0)
                                .min_size(egui::vec2(bw, 36.0)),
                        )
                        .clicked()
                    {
                        self.do_export_develop(ctx, true);
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("批量导出").size(11.5).strong().color(ON_ACCENT))
                                .fill(ACCENT)
                                .corner_radius(12.0)
                                .min_size(egui::vec2(bw, 36.0)),
                        )
                        .clicked()
                    {
                        self.do_export_develop(ctx, false);
                    }
                });
            });
    }
}

// ---------------------------------------------------------------- 中间画布：A/B 分屏对比 + 缩放平移

impl App {
    pub fn ui_canvas_develop(&mut self, ctx: &egui::Context, p: Pal) {
        let pending = {
            let mut m = self.develop.export_status.lock().unwrap();
            if !m.is_empty() {
                let s = m.clone();
                m.clear();
                Some(s)
            } else {
                None
            }
        };
        if let Some(msg) = pending {
            let errs = {
                let mut e = self.develop.export_errors.lock().unwrap();
                let out = e.clone();
                e.clear();
                out
            };
            self.last_export_errors = errs;
            self.show_toast(msg);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                let bottom_h = 32.0;
                let area = egui::vec2(ui.available_width(), (ui.available_height() - bottom_h).max(120.0));
                let has_src = self.develop.ensure_src(ctx, self.preview_max_side);
                let dragging = ctx.input(|i| i.pointer.primary_down());

                if has_src {
                    if dragging {
                        if self.develop.dirty || self.develop.edit_tex.is_none() {
                            if self.develop.last_drag_rebuild.elapsed().as_millis() >= 25
                                || self.develop.edit_tex.is_none()
                            {
                                self.develop.rebuild(ctx, true);
                                self.develop.last_drag_rebuild = std::time::Instant::now();
                                self.develop.need_hi_res = true;
                            } else {
                                ctx.request_repaint();
                            }
                        }
                    } else if self.develop.dirty || self.develop.need_hi_res || self.develop.edit_tex.is_none() {
                        self.develop.rebuild(ctx, false);
                        self.develop.need_hi_res = false;
                    }
                }

                let (rect, resp) = ui.allocate_exact_size(area, egui::Sense::click_and_drag());
                let painter = ui.painter().clone();
                painter.rect_filled(rect, egui::CornerRadius::ZERO, p.bg);

                if self.develop.files.is_empty() {
                    let box_r = egui::Rect::from_center_size(rect.center(), egui::vec2(380.0, 150.0));
                    painter.rect_filled(box_r, 14.0, p.surface);
                    painter.rect_stroke(box_r, 14.0, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                    painter.text(
                        box_r.center() - egui::vec2(0.0, 14.0),
                        egui::Align2::CENTER_CENTER,
                        "拖入照片或尼康 NEF / RAW，或点击左上角「打开文件夹」",
                        egui::FontId::proportional(11.5),
                        p.dim,
                    );
                    painter.text(
                        box_r.center() + egui::vec2(0.0, 14.0),
                        egui::Align2::CENTER_CENTER,
                        "f32 线性光非破坏修图 · 支持 A/B 分屏对比 · 导出自动透传 ICC",
                        egui::FontId::proportional(10.0),
                        p.mute,
                    );
                } else if self.develop.src_failed == Some((self.develop.files_generation, self.develop.file_idx)) {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "该照片解码失败（文件可能损坏或压缩格式暂不支持）",
                        egui::FontId::proportional(12.0),
                        crate::theme::RED,
                    );
                } else if let Some(edit_t) = self.develop.edit_tex.as_ref() {
                    // 滚轮缩放 + 拖动平移 + 双击复位
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll.abs() > 0.5 && rect.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or_default())) {
                        self.develop.zoom = (self.develop.zoom * (1.0 + scroll * 0.0015)).clamp(0.25, 4.0);
                    }
                    if resp.double_clicked() {
                        self.develop.zoom = 1.0;
                        self.develop.pan = egui::Vec2::ZERO;
                    }

                    let sz = edit_t.size_vec2();
                    let k = ((area.x - 24.0) / sz.x).min((area.y - 24.0) / sz.y).min(1.0) * self.develop.zoom;
                    let draw = egui::Rect::from_center_size(rect.center(), sz * k).translate(self.develop.pan);

                    let clip_p = painter.with_clip_rect(rect);
                    clip_p.rect_filled(
                        draw.expand(4.0).translate(egui::vec2(0.0, 5.0)),
                        4.0,
                        egui::Color32::from_black_alpha(if self.dark { 75 } else { 22 }),
                    );

                    if self.show_raw || self.develop.hold_orig_btn {
                        if let Some(ot) = self.develop.orig_tex.as_ref() {
                            clip_p.image(ot.id(), draw, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                        }
                        let tag = egui::Rect::from_min_size(draw.min + egui::vec2(10.0, 10.0), egui::vec2(56.0, 20.0));
                        clip_p.rect_filled(tag, 10.0, egui::Color32::from_black_alpha(165));
                        clip_p.text(tag.center(), egui::Align2::CENTER_CENTER, "原图", egui::FontId::proportional(10.5), egui::Color32::WHITE);
                    } else if self.develop.split_compare {
                        // A/B 分屏对比：左原图，右修后，中间竖线可拖动
                        let split_x = draw.left() + draw.width() * self.develop.split_pos.clamp(0.05, 0.95);
                        if let Some(ot) = self.develop.orig_tex.as_ref() {
                            let left_r = egui::Rect::from_min_max(draw.min, egui::pos2(split_x, draw.max.y));
                            let uv_l = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(self.develop.split_pos, 1.0));
                            clip_p.image(ot.id(), left_r, uv_l, egui::Color32::WHITE);
                        }
                        let right_r = egui::Rect::from_min_max(egui::pos2(split_x, draw.min.y), draw.max);
                        let uv_r = egui::Rect::from_min_max(egui::pos2(self.develop.split_pos, 0.0), egui::pos2(1.0, 1.0));
                        clip_p.image(edit_t.id(), right_r, uv_r, egui::Color32::WHITE);
                        clip_p.line_segment(
                            [egui::pos2(split_x, draw.top()), egui::pos2(split_x, draw.bottom())],
                            egui::Stroke::new(2.0_f32, ACCENT),
                        );
                        let handle = egui::Rect::from_center_size(egui::pos2(split_x, draw.center().y), egui::vec2(22.0, 36.0));
                        let hresp = ui.interact(handle, ui.id().with("dev_split_handle"), egui::Sense::drag());
                        if hresp.hovered() || hresp.dragged() {
                            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }
                        if hresp.dragged() {
                            if let Some(ptr) = hresp.interact_pointer_pos() {
                                self.develop.split_pos = ((ptr.x - draw.left()) / draw.width().max(1.0)).clamp(0.05, 0.95);
                            }
                        }
                        clip_p.rect_filled(handle, 11.0, ACCENT);
                        clip_p.text(handle.center(), egui::Align2::CENTER_CENTER, "↔", egui::FontId::proportional(11.0), ON_ACCENT);
                    } else if self.develop.crop_mode {
                        clip_p.image(edit_t.id(), draw, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                        let c = self.develop.recipe.crop;
                        let cr = egui::Rect::from_min_size(
                            egui::pos2(draw.left() + c[0] * draw.width(), draw.top() + c[1] * draw.height()),
                            egui::vec2(c[2] * draw.width(), c[3] * draw.height()),
                        );
                        // 外圈半透明暗罩（4 块拼接）
                        let shade = egui::Color32::from_black_alpha(150);
                        clip_p.rect_filled(egui::Rect::from_min_max(draw.min, egui::pos2(draw.right(), cr.top())), 0.0, shade);
                        clip_p.rect_filled(egui::Rect::from_min_max(egui::pos2(draw.left(), cr.bottom()), draw.max), 0.0, shade);
                        clip_p.rect_filled(egui::Rect::from_min_max(egui::pos2(draw.left(), cr.top()), egui::pos2(cr.left(), cr.bottom())), 0.0, shade);
                        clip_p.rect_filled(egui::Rect::from_min_max(egui::pos2(cr.right(), cr.top()), egui::pos2(draw.right(), cr.bottom())), 0.0, shade);

                        // 三分法九宫格参考线 + 外边框
                        let grid_c = egui::Color32::from_white_alpha(115);
                        for k in [1.0f32 / 3.0, 2.0 / 3.0] {
                            let gx = cr.left() + cr.width() * k;
                            let gy = cr.top() + cr.height() * k;
                            clip_p.line_segment([egui::pos2(gx, cr.top()), egui::pos2(gx, cr.bottom())], egui::Stroke::new(1.0_f32, grid_c));
                            clip_p.line_segment([egui::pos2(cr.left(), gy), egui::pos2(cr.right(), gy)], egui::Stroke::new(1.0_f32, grid_c));
                        }
                        clip_p.rect_stroke(cr, 0.0, egui::Stroke::new(1.8_f32, ACCENT), egui::StrokeKind::Outside);

                        // 四角拖拽把手（0=TL, 1=TR, 2=BL, 3=BR）
                        let corners = [
                            (0u8, cr.left_top()),
                            (1u8, cr.right_top()),
                            (2u8, cr.left_bottom()),
                            (3u8, cr.right_bottom()),
                        ];
                        let mut corner_hit = false;
                        for (cid, pt) in corners {
                            let hr = egui::Rect::from_center_size(pt, egui::vec2(20.0, 20.0));
                            let hresp = ui.interact(hr, ui.id().with(("dev_crop_c", cid)), egui::Sense::drag());
                            clip_p.circle_filled(pt, 6.0, egui::Color32::WHITE);
                            clip_p.circle_stroke(pt, 6.0, egui::Stroke::new(1.8_f32, ACCENT));
                            if hresp.hovered() || hresp.dragged() {
                                ctx.set_cursor_icon(if cid == 0 || cid == 3 {
                                    egui::CursorIcon::ResizeNwSe
                                } else {
                                    egui::CursorIcon::ResizeNeSw
                                });
                            }
                            if hresp.drag_started() {
                                self.develop.begin_tx();
                            }
                            if hresp.dragged() {
                                corner_hit = true;
                                let d = hresp.drag_delta();
                                let dx = d.x / draw.width().max(1.0);
                                let dy = d.y / draw.height().max(1.0);
                                let mut x0 = self.develop.recipe.crop[0];
                                let mut y0 = self.develop.recipe.crop[1];
                                let mut x1 = x0 + self.develop.recipe.crop[2];
                                let mut y1 = y0 + self.develop.recipe.crop[3];
                                let min_sz = 0.08f32;
                                match cid {
                                    0 => { x0 = (x0 + dx).clamp(0.0, x1 - min_sz); y0 = (y0 + dy).clamp(0.0, y1 - min_sz); }
                                    1 => { x1 = (x1 + dx).clamp(x0 + min_sz, 1.0); y0 = (y0 + dy).clamp(0.0, y1 - min_sz); }
                                    2 => { x0 = (x0 + dx).clamp(0.0, x1 - min_sz); y1 = (y1 + dy).clamp(y0 + min_sz, 1.0); }
                                    _ => { x1 = (x1 + dx).clamp(x0 + min_sz, 1.0); y1 = (y1 + dy).clamp(y0 + min_sz, 1.0); }
                                }
                                self.develop.recipe.crop = [x0, y0, (x1 - x0).max(min_sz), (y1 - y0).max(min_sz)];
                                self.develop.save_cur_recipe_mem();
                            }
                            if hresp.drag_stopped() {
                                self.develop.commit_tx();
                            }
                        }
                        // 拖动裁剪框内部整体平移
                        if !corner_hit {
                            let body_resp = ui.interact(cr.shrink(10.0), ui.id().with("dev_crop_body"), egui::Sense::drag());
                            if body_resp.hovered() || body_resp.dragged() {
                                ctx.set_cursor_icon(egui::CursorIcon::Move);
                            }
                            if body_resp.drag_started() {
                                self.develop.begin_tx();
                            }
                            if body_resp.dragged() {
                                let d = body_resp.drag_delta();
                                let dx = d.x / draw.width().max(1.0);
                                let dy = d.y / draw.height().max(1.0);
                                let cw = self.develop.recipe.crop[2];
                                let ch = self.develop.recipe.crop[3];
                                self.develop.recipe.crop[0] = (self.develop.recipe.crop[0] + dx).clamp(0.0, 1.0 - cw);
                                self.develop.recipe.crop[1] = (self.develop.recipe.crop[1] + dy).clamp(0.0, 1.0 - ch);
                                self.develop.save_cur_recipe_mem();
                            }
                            if body_resp.drag_stopped() {
                                self.develop.commit_tx();
                            }
                        }
                    } else {
                        clip_p.image(edit_t.id(), draw, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                        if resp.dragged() {
                            self.develop.pan += resp.drag_delta();
                        }
                    }
                }

                // 底部快捷条
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let fname = self
                        .develop
                        .cur_path()
                        .and_then(|q| q.file_name())
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "未载入照片".into());
                    let raw_tag = self
                        .develop
                        .cur_path()
                        .map(|q| {
                            if !gleam_core::raw::is_raw_path(q) {
                                ""
                            } else if self.develop.src_lin.is_some() {
                                " · RAW 14-bit"
                            } else if self.develop.lin_loading {
                                " · RAW 显影中…"
                            } else {
                                " · RAW 预览"
                            }
                        })
                        .unwrap_or("");
                    let (ow, oh) = self.develop.out_size;
                    ui.label(
                        egui::RichText::new(format!(
                            "修图 · {}{} · {}×{} · {:.0}ms",
                            fname, raw_tag, ow, oh, self.develop.last_render_ms
                        ))
                        .size(9.5)
                        .color(p.mute),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.develop.export_running.load(std::sync::atomic::Ordering::Relaxed) {
                            if chip_btn(ui, p, "取消导出", false, 9.5, egui::vec2(64.0, 22.0)).clicked() {
                                self.develop.export_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                                self.show_toast("正在取消修图导出…");
                            }
                        }
                        if chip_btn(ui, p, "发往相框", true, 9.5, egui::vec2(64.0, 22.0)).clicked() {
                            self.send_develop_to_frame();
                        }
                        if chip_btn(ui, p, "发往拼图", false, 9.5, egui::vec2(64.0, 22.0)).clicked() {
                            self.send_develop_to_collage();
                        }
                        if chip_btn(ui, p, if self.develop.crop_mode { "完成裁剪" } else { "裁剪" }, self.develop.crop_mode, 9.5, egui::vec2(58.0, 22.0)).clicked() {
                            self.develop.crop_mode = !self.develop.crop_mode;
                            if self.develop.crop_mode {
                                self.develop.split_compare = false;
                                self.develop.zoom = 1.0;
                                self.develop.pan = egui::Vec2::ZERO;
                            }
                            self.develop.dirty = true;
                        }
                        if chip_btn(ui, p, "分屏对比", self.develop.split_compare, 9.5, egui::vec2(64.0, 22.0)).clicked() {
                            self.develop.split_compare = !self.develop.split_compare;
                        }
                        let hold_resp = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("按住看原图")
                                        .size(9.5)
                                        .color(if self.develop.hold_orig_btn { ON_ACCENT } else { p.dim }),
                                )
                                .fill(if self.develop.hold_orig_btn { ACCENT } else { p.card_hi })
                                .corner_radius(11.0)
                                .min_size(egui::vec2(70.0, 22.0))
                                .sense(egui::Sense::click_and_drag()),
                            )
                            .on_hover_text("鼠标按住实时对比原图（或按住键盘 Space 键）");
                        self.develop.hold_orig_btn = hold_resp.is_pointer_button_down_on();
                        let zoom_pct = (self.develop.zoom * 100.0).round() as i32;
                        let zoomed = (self.develop.zoom - 1.0).abs() > 0.01 || self.develop.pan.length_sq() > 1.0;
                        if chip_btn(ui, p, &format!("{}%", zoom_pct), zoomed, 9.5, egui::vec2(46.0, 22.0))
                            .on_hover_text("点击重置为 100% 适配视图")
                            .clicked()
                        {
                            self.develop.zoom = 1.0;
                            self.develop.pan = egui::Vec2::ZERO;
                        }
                        if !self.files.is_empty() {
                            if chip_btn(ui, p, "同步相框图", false, 9.5, egui::vec2(72.0, 22.0)).clicked() {
                                let copied = self.files.clone();
                                let n = copied.len();
                                self.develop.set_files(copied);
                                self.show_toast(format!("已同步 {} 张照片到修图工作台", n));
                            }
                        }
                        if ui
                            .add_enabled(
                                self.develop.can_redo(),
                                egui::Button::new(egui::RichText::new("重做").size(9.5).color(p.dim))
                                    .fill(p.card)
                                    .corner_radius(11.0)
                                    .min_size(egui::vec2(42.0, 22.0)),
                            )
                            .clicked()
                        {
                            self.develop.redo();
                        }
                        if ui
                            .add_enabled(
                                self.develop.can_undo(),
                                egui::Button::new(egui::RichText::new("撤销").size(9.5).color(p.dim))
                                    .fill(p.card)
                                    .corner_radius(11.0)
                                    .min_size(egui::vec2(42.0, 22.0)),
                            )
                            .clicked()
                        {
                            self.develop.undo();
                        }
                    });
                });
            });
    }

    pub fn ui_bottom_develop(&mut self, ctx: &egui::Context, p: Pal) {
        if self.develop.files.is_empty() {
            return;
        }
        self.develop.ensure_film(ctx);
        egui::TopBottomPanel::bottom("dev_film")
            .exact_height(92.0)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ctx, |ui| {
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
                            for i in 0..self.develop.files.len() {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(92.0, 70.0), egui::Sense::click());
                                let pt = ui.painter();
                                pt.rect_filled(r, 7.0, p.card);
                                if let Some(t) = self.develop.film.get(&i) {
                                    crate::util::draw_thumb_contain(pt, t, r.shrink(2.0));
                                }
                                let sel = i == self.develop.file_idx;
                                if sel {
                                    pt.rect_stroke(r.shrink(1.0), 7.0, egui::Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                                }
                                // 已调色的照片打一个小橙点提示
                                let edited = self
                                    .develop
                                    .files
                                    .get(i)
                                    .and_then(|q| self.develop.recipes.get(q))
                                    .map(|rc| !rc.is_identity())
                                    .unwrap_or(false);
                                if edited {
                                    pt.circle_filled(egui::pos2(r.right() - 9.0, r.top() + 9.0), 4.0, ACCENT);
                                }
                                if resp.clicked() {
                                    self.develop.select_idx(i);
                                }
                            }
                        });
                    });
            });
    }
}

// ---------------------------------------------------------------- 修图导出与跨工作台联动

impl App {
    pub fn send_develop_to_frame(&mut self) {
        let Some(path) = self.develop.cur_path().cloned() else {
            self.show_toast("请先载入照片");
            return;
        };
        let out = if gleam_core::raw::can_develop(&path) {
            if let Some(lin) = gleam_core::raw::decode_linear(&path) {
                develop::develop_linear(&lin, &self.develop.recipe)
            } else {
                let Some(full) = load_rgb(&path) else {
                    self.show_toast("读取原图失败");
                    return;
                };
                develop::apply_develop(&full, &self.develop.recipe)
            }
        } else {
            let Some(full) = load_rgb(&path) else {
                self.show_toast("读取原图失败");
                return;
            };
            develop::apply_develop(&full, &self.develop.recipe)
        };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let mut h = 2166136261u32;
        for b in path.to_string_lossy().as_bytes() {
            h = (h ^ (*b as u32)).wrapping_mul(16777619);
        }
        let tmp = crate::util::cache_dir().join(format!("yk_dev_{}_{:08x}.jpg", stem, h));
        let mut buf = Vec::new();
        let ok = {
            use image::codecs::jpeg::JpegEncoder;
            let mut enc = JpegEncoder::new_with_quality(&mut buf, 96);
            enc.encode_image(&out).is_ok()
        };
        if !ok {
            self.show_toast("编码临时修图失败");
            return;
        }
        if let Some(ic) = icc::read_icc(&path) {
            buf = icc::attach_icc(buf, &ic, "jpg");
        }
        if let Some(tiff) = exif_write::read_exif(&path) {
            buf = exif_write::attach_with_mode(buf, &tiff, "jpg", self.exif_mode == 1);
        }
        if std::fs::write(&tmp, buf).is_ok() {
            if let Some(pos) = self.files.iter().position(|p| p == &tmp) {
                self.file_idx = pos;
            } else {
                self.files.push(tmp);
                self.file_idx = self.files.len() - 1;
            }
            self.reset_caches();
            self.mode = WorkspaceMode::Frame;
            self.dirty = true;
            self.show_toast("已将修图成品（含 EXIF 与 ICC）送入相框工作台");
        }
    }

    pub fn send_develop_to_collage(&mut self) {
        let Some(path) = self.develop.cur_path().cloned() else {
            self.show_toast("请先载入照片");
            return;
        };
        let out = if gleam_core::raw::can_develop(&path) {
            if let Some(lin) = gleam_core::raw::decode_linear(&path) {
                develop::develop_linear(&lin, &self.develop.recipe)
            } else {
                let Some(full) = load_rgb(&path) else {
                    self.show_toast("读取原图失败");
                    return;
                };
                develop::apply_develop(&full, &self.develop.recipe)
            }
        } else {
            let Some(full) = load_rgb(&path) else {
                self.show_toast("读取原图失败");
                return;
            };
            develop::apply_develop(&full, &self.develop.recipe)
        };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let mut h = 2166136261u32;
        for b in path.to_string_lossy().as_bytes() {
            h = (h ^ (*b as u32)).wrapping_mul(16777619);
        }
        let tmp = crate::util::cache_dir().join(format!("yk_dev_col_{}_{:08x}.jpg", stem, h));
        let mut buf = Vec::new();
        {
            use image::codecs::jpeg::JpegEncoder;
            let mut enc = JpegEncoder::new_with_quality(&mut buf, 96);
            if enc.encode_image(&out).is_err() {
                self.show_toast("编码临时修图失败");
                return;
            }
        }
        if let Some(ic) = icc::read_icc(&path) {
            buf = icc::attach_icc(buf, &ic, "jpg");
        }
        if std::fs::write(&tmp, buf).is_ok() {
            let idx = self.collage.files.len();
            self.collage.files.push(tmp);
            self.collage.files_generation = self.collage.files_generation.wrapping_add(1);
            self.collage.push_undo();
            self.collage.put_in_empty(idx);
            self.mode = WorkspaceMode::Collage;
            self.show_toast("已将修图成品送入拼图工作台");
        }
    }

    pub fn do_export_develop(&mut self, ctx: &egui::Context, only_current: bool) {
        use std::sync::atomic::Ordering;
        if self.develop.export_running.load(Ordering::Relaxed) {
            self.show_toast("修图正在后台导出中，请稍候…");
            return;
        }
        self.develop.save_cur_recipe_mem();
        let targets: Vec<PathBuf> = if only_current {
            self.develop.cur_path().cloned().into_iter().collect()
        } else {
            self.develop.files.clone()
        };
        if targets.is_empty() {
            self.show_toast("修图工作台没有可导出的照片");
            return;
        }
        let Some(dir) = self.pick_export_dir() else { return };
        self.last_export_dir = Some(dir.clone());

        let recipes = self.develop.recipes.clone();
        let out_fmt = self.develop.out_format.clone();
        let quality = self.develop.quality;
        let max_side = self.develop.max_side;
        let exif_mode = self.exif_mode;
        let cs = icc::OutputColorSpace::from_key(&self.output_color_space);
        let concurrency = self.export_concurrency.clamp(1, 16);
        let running = self.develop.export_running.clone();
        let cancel_flag = self.develop.export_cancel.clone();
        cancel_flag.store(false, Ordering::Relaxed);
        running.store(true, Ordering::Relaxed);
        let st_slot = self.develop.export_status.clone();
        let err_slot = self.develop.export_errors.clone();
        let total = targets.len();
        self.show_toast(format!("开始后台导出 {} 张修图（{} 并发）…", total, concurrency));
        let ctx2 = ctx.clone();

        std::thread::spawn(move || {
            use rayon::prelude::*;
            use std::sync::atomic::AtomicUsize;
            let ok_cnt = AtomicUsize::new(0);
            let cancel_cnt = AtomicUsize::new(0);
            let errs: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

            let run = || {
                targets.par_iter().for_each(|f| {
                    if cancel_flag.load(Ordering::Relaxed) {
                        cancel_cnt.fetch_add(1, Ordering::Relaxed);
                        return;
                    }
                    let fname = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let r = (|| -> Result<bool, String> {
                        let rec = recipes.get(f).cloned().unwrap_or_default();
                        let edited = if gleam_core::raw::can_develop(f) {
                            if let Some(lin) = gleam_core::raw::decode_linear(f) {
                                if cancel_flag.load(Ordering::Relaxed) {
                                    return Ok(false);
                                }
                                develop::develop_linear(&lin, &rec)
                            } else {
                                let full = load_rgb(f).ok_or_else(|| "解码失败".to_string())?;
                                if cancel_flag.load(Ordering::Relaxed) {
                                    return Ok(false);
                                }
                                develop::apply_develop(&full, &rec)
                            }
                        } else {
                            let full = load_rgb(f).ok_or_else(|| "解码失败".to_string())?;
                            if cancel_flag.load(Ordering::Relaxed) {
                                return Ok(false);
                            }
                            develop::apply_develop(&full, &rec)
                        };
                        let scaled0 = if max_side > 0 { fit_max(&edited, max_side) } else { edited };
                        // 色彩管理：保持原图色域时零转换；否则经 moxcms 16-bit 映射到目标色域
                        let src_icc = icc::read_icc_raw(f);
                        let (scaled, out_icc) = if cs == icc::OutputColorSpace::KeepOriginal {
                            (scaled0, None)
                        } else {
                            let (c, o) = icc::convert_rgb8(&scaled0, src_icc.as_deref(), cs);
                            (c, o)
                        };
                        let mut buf = Vec::new();
                        if out_fmt == "png" {
                            use image::ImageEncoder;
                            let enc = image::codecs::png::PngEncoder::new_with_quality(
                                &mut buf,
                                image::codecs::png::CompressionType::Default,
                                image::codecs::png::FilterType::Adaptive,
                            );
                            enc.write_image(
                                scaled.as_raw(),
                                scaled.width(),
                                scaled.height(),
                                image::ExtendedColorType::Rgb8,
                            )
                            .map_err(|e| e.to_string())?;
                        } else {
                            use image::codecs::jpeg::JpegEncoder;
                            let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
                            enc.encode_image(&scaled).map_err(|e| e.to_string())?;
                        }
                        // 写回 ICC：转换过用目标色域 profile；保持原图色域时透传原图配置
                        if let Some(o) = &out_icc {
                            buf = icc::attach_icc_raw(buf, o, &out_fmt);
                        } else if cs == icc::OutputColorSpace::KeepOriginal {
                            if let Some(ic) = icc::read_icc(f) {
                                buf = icc::attach_icc(buf, &ic, &out_fmt);
                            }
                        }
                        if exif_mode > 0 {
                            if let Some(tiff) = exif_write::read_exif(f) {
                                buf = exif_write::attach_with_mode(buf, &tiff, &out_fmt, exif_mode == 1);
                            }
                        }
                        let stem = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                        let dst = reserve_unique_out(&dir, &format!("{}_dev", stem), &out_fmt)?;
                        write_reserved_atomic(&dst, &buf)?;
                        Ok(true)
                    })();
                    match r {
                        Ok(true) => { ok_cnt.fetch_add(1, Ordering::Relaxed); }
                        Ok(false) => { cancel_cnt.fetch_add(1, Ordering::Relaxed); }
                        Err(e) => {
                            if let Ok(mut v) = errs.lock() {
                                v.push(format!("{}: {}", fname, e));
                            }
                        }
                    }
                });
            };
            if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(concurrency).build() {
                pool.install(run);
            } else {
                run();
            }
            let ok = ok_cnt.load(Ordering::Relaxed);
            let cancelled = cancel_cnt.load(Ordering::Relaxed);
            let fail = errs.lock().map(|v| v.len()).unwrap_or(0);
            let detail = errs.lock().map(|v| v.join("\n")).unwrap_or_default();
            *err_slot.lock().unwrap() = detail;
            running.store(false, Ordering::Relaxed);
            *st_slot.lock().unwrap() = if fail == 0 && cancelled == 0 {
                format!("已导出 {} 张修图（含原图 ICC 色彩保护）", ok)
            } else {
                format!("修图导出结束：成功 {} · 失败 {} · 取消 {}", ok, fail, cancelled)
            };
            ctx2.request_repaint();
        });
    }
}
