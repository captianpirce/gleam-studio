// 多图拼图工作台（UI 层）：双工作台解耦状态 / 自由文字图层（花字与标注）/
// 画布直接操纵（格内构图、缝隙调比例、格间互换、文字拖拽缩放旋转）/ 独立撤销栈 / 导出与发往相框

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use image::{DynamicImage, ImageReader, RgbImage};
use gleam_core::collage::{
    self, CollageAspect, CollageConfig, CollageLayout, CollageSlotState, CollageStickerLayer, CollageTextLayer, FontArc,
    CollageTextStyle, SlotRect, TextAlign, TextHitBox,
};
use gleam_core::{exif_orientation, render};

use crate::theme::{chip_btn, group, pill, segmented_switch_3, ui_slim_slider_fine, ACCENT, ON_ACCENT, Pal};
use crate::{reserve_unique_out, write_reserved_atomic};
use crate::App;

/// 顶栏切换的两个工作台
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkspaceMode {
    Frame,
    Collage,
    Develop,
}

impl WorkspaceMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            WorkspaceMode::Frame => "相框",
            WorkspaceMode::Collage => "拼图",
            WorkspaceMode::Develop => "修图",
        }
    }
}

/// 拼图独立撤销快照
#[derive(Clone, PartialEq)]
struct CollageSnapshot {
    layout_id: String,
    custom_slots: Vec<SlotRect>,
    slots: Vec<CollageSlotState>,
    cfg: CollageConfig,
}

/// 正在进行的缝隙拖动状态
#[derive(Clone, Copy)]
struct GutterDrag {
    /// true = 垂直缝隙（改 x），false = 水平缝隙（改 y）
    vertical: bool,
    /// 当前缝隙位置（用于实时吸附绘制）
    cur_pos: f32,
}

/// 拼图工作台的全部状态（放进 `App.collage`，切换工作台时不重置）
pub struct CollageState {
    /// 拼图工作台独立照片列表（方案 B：与相框工作台完全隔离）
    pub files: Vec<PathBuf>,
    /// 拼图独立胶片条缩略图缓存
    pub film: HashMap<usize, egui::TextureHandle>,
    /// 胶片条解码失败的下标集合（防止损坏图片每帧无限重解卡死 UI）
    film_failed: std::collections::HashSet<usize>,
    /// 胶片条后台解码通道（(files_generation, idx, Option<ColorImage>)）
    film_rx: Option<std::sync::mpsc::Receiver<(u64, usize, Option<egui::ColorImage>)>>,
    film_started_gen: u64,
    /// 照片列表版本号（换目录/重扫时自增，彻底杜绝旧纹理串图）
    pub files_generation: u64,
    pub layout_id: String,
    /// 当前可自由拖动缝隙调整的格子几何（切换版式时从版式模板重置）
    pub custom_slots: Vec<SlotRect>,
    pub slots: Vec<CollageSlotState>,
    pub cfg: CollageConfig,
    /// 参数变化时置 true，画布据此重绘
    pub dirty: bool,
    /// 当前选中的格子
    pub selected: usize,
    /// 待互换的源格子（点击格子悬浮条「互换」后激活）
    pub swap_from: Option<usize>,
    /// 当前选中的文字图层 ID
    pub selected_text: Option<u64>,
    /// 下一个分配的文字图层 ID
    next_text_id: u64,
    /// 双击画布文字后聚焦右侧输入框
    pub focus_text_edit: bool,
    /// 渲染后回传的文字命中包围盒
    pub hit_boxes: Vec<TextHitBox>,
    /// 吸附参考线（归一化坐标，仅拖拽中非空）
    snap_x: Option<f32>,
    snap_y: Option<f32>,
    /// 缝隙拖拽状态
    gutter_drag: Option<GutterDrag>,
    /// 独立撤销/重做栈 + 拖拽事务快照（按下记录、松手提交）
    undo_stack: Vec<CollageSnapshot>,
    redo_stack: Vec<CollageSnapshot>,
    pending_undo: Option<CollageSnapshot>,
    /// 拼图后台导出防重复启动锁
    pub export_running: Arc<std::sync::atomic::AtomicBool>,
    /// 最近一次预览渲染耗时（ms，供性能监控角标使用）
    pub last_render_ms: f32,
    /// 拖动期节流计时与松手高清补渲标志（保证拖动 9 宫格+贴纸始终流畅）
    last_drag_rebuild: std::time::Instant,
    need_hi_res: bool,
    tex: Option<egui::TextureHandle>,
    tex_key: String,
    /// 预览用解码图（已按 EXIF 转正，长边 ≤1400），key = 文件下标
    cache: HashMap<usize, Arc<DynamicImage>>,
    /// 字体缓存（路径 -> FontArc）
    font_cache: HashMap<String, FontArc>,
    /// 当前选中的表情分类下标
    pub sticker_group: usize,
    /// 矢量贴纸按钮纹理缓存（由 collage::render_sticker_rgba 生成，所见即所得）
    sticker_tex: HashMap<char, egui::TextureHandle>,
    /// 外部导入的 PNG/WebP 贴纸缩略图缓存（路径 -> TextureHandle）
    custom_sticker_tex: HashMap<PathBuf, egui::TextureHandle>,
    /// stickers/ 目录已扫描到的自定义贴纸文件
    pub custom_stickers: Vec<PathBuf>,
    /// 预览合成结果尺寸（状态栏用）
    pub out_size: (u32, u32),
    /// 拼图导出格式（jpg / png）
    pub out_format: String,
    /// 拼图 JPG 导出画质（60..=100）
    pub quality: u8,
    /// 拼图导出最长边（4096 / 2560 / 1920 / 1280）
    pub max_side: u32,
    /// 右栏子标签：0 = 排版，1 = 文字，2 = 贴纸
    pub right_tab: usize,
}

impl Default for CollageState {
    fn default() -> Self {
        let cfg = CollageConfig {
            aspect: CollageAspect::Square1x1,
            ..Default::default()
        };
        let id = "c2-lr".to_string();
        let lay = collage::layout_by_id(&id).unwrap_or_else(|| CollageLayout {
            id: id.clone(),
            name: "左右等分".into(),
            group: "2 图".into(),
            slots: vec![
                SlotRect::new(0.0, 0.0, 0.5, 1.0),
                SlotRect::new(0.5, 0.0, 0.5, 1.0),
            ],
        });
        let n = lay.slots.len();
        CollageState {
            files: Vec::new(),
            film: HashMap::new(),
            film_failed: std::collections::HashSet::new(),
            film_rx: None,
            film_started_gen: 0,
            files_generation: 1,
            layout_id: id,
            custom_slots: lay.slots,
            slots: vec![CollageSlotState::default(); n],
            cfg,
            dirty: true,
            selected: 0,
            swap_from: None,
            selected_text: None,
            next_text_id: 1,
            focus_text_edit: false,
            hit_boxes: Vec::new(),
            snap_x: None,
            snap_y: None,
            gutter_drag: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_undo: None,
            export_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            last_render_ms: 0.0,
            last_drag_rebuild: std::time::Instant::now(),
            need_hi_res: false,
            tex: None,
            tex_key: String::new(),
            cache: HashMap::new(),
            font_cache: HashMap::new(),
            sticker_group: 0,
            sticker_tex: HashMap::new(),
            custom_sticker_tex: HashMap::new(),
            custom_stickers: crate::util::scan_stickers(),
            out_size: (0, 0),
            out_format: "jpg".to_string(),
            quality: 95,
            max_side: 4096,
            right_tab: 0,
        }
    }
}

/// 按 EXIF Orientation 转正读取图片（修复竖拍照片在拼图里横躺的问题）
fn load_oriented(p: &PathBuf) -> Option<DynamicImage> {
    if gleam_core::raw::is_raw_path(p) {
        return gleam_core::raw::decode_raw(p);
    }
    let r = ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    let img = r.decode().ok()?;
    let o = exif_orientation(&p.to_string_lossy());
    let img = match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    Some(img)
}

impl CollageState {
    fn snapshot(&self) -> CollageSnapshot {
        CollageSnapshot {
            layout_id: self.layout_id.clone(),
            custom_slots: self.custom_slots.clone(),
            slots: self.slots.clone(),
            cfg: self.cfg.clone(),
        }
    }

    pub fn push_undo(&mut self) {
        let snap = self.snapshot();
        if self.undo_stack.last() == Some(&snap) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// 交互事务开始（鼠标按下/开始拖动时调用，记录修改前的快照）
    pub fn begin_tx(&mut self) {
        if self.pending_undo.is_none() {
            self.pending_undo = Some(self.snapshot());
        }
    }

    /// 交互事务结束（鼠标释放时调用，仅在确实发生变化时压入修改前快照）
    pub fn commit_tx(&mut self) {
        if let Some(before) = self.pending_undo.take() {
            let after = self.snapshot();
            if before != after {
                if self.undo_stack.last() != Some(&before) {
                    self.undo_stack.push(before);
                    if self.undo_stack.len() > 40 {
                        self.undo_stack.remove(0);
                    }
                }
                self.redo_stack.clear();
            }
        }
    }

    /// 替换拼图独立照片列表（方案 B），同步失效全部缓存并清理旧照片引用
    pub fn set_files(&mut self, files: Vec<PathBuf>) {
        self.files = files;
        self.files_generation = self.files_generation.wrapping_add(1);
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_undo = None;
        for sl in &mut self.slots {
            sl.photo_idx = None;
            sl.reset_view();
        }
        self.purge_cache();
    }

    /// 后台线程解码拼图胶片条缩略图（不阻塞 UI 主线程，坏图记录失败不再无限重解）
    pub fn ensure_film(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.film_rx.as_ref() {
            let mut uploaded = 0usize;
            while uploaded < 6 {
                match rx.try_recv() {
                    Ok((gen_id, i, Some(ci))) => {
                        if gen_id == self.files_generation {
                            let th = ctx.load_texture(
                                format!("cfilm_{}_{}", gen_id, i),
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
                let ci = load_oriented(&path).map(|im| {
                    let small = im.thumbnail(144, 108).to_rgba8();
                    egui::ColorImage::from_rgba_unmultiplied(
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

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let cur = self.snapshot();
            self.redo_stack.push(cur);
            self.layout_id = prev.layout_id;
            self.custom_slots = prev.custom_slots;
            self.slots = prev.slots;
            self.cfg = prev.cfg;
            if self.selected >= self.slots.len() {
                self.selected = 0;
            }
            if let Some(tid) = self.selected_text {
                if !self.cfg.text_layers.iter().any(|t| t.id == tid) {
                    self.selected_text = None;
                }
            }
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let cur = self.snapshot();
            self.undo_stack.push(cur);
            self.layout_id = next.layout_id;
            self.custom_slots = next.custom_slots;
            self.slots = next.slots;
            self.cfg = next.cfg;
            if self.selected >= self.slots.len() {
                self.selected = 0;
            }
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn layout(&self) -> CollageLayout {
        let mut base = collage::layout_by_id(&self.layout_id)
            .or_else(|| collage::builtin_layouts().into_iter().next())
            .unwrap_or(CollageLayout {
                id: "c2-lr".into(),
                name: "左右等分".into(),
                group: "2 图".into(),
                slots: vec![],
            });
        if !self.cfg.aspect.is_long() && self.custom_slots.len() == base.slots.len() {
            base.slots = self.custom_slots.clone();
        }
        base
    }

    /// 版式格子数变化时对齐 `slots`（多出来的图尽量保留到前面的空位）
    pub fn sync_slots(&mut self) {
        if self.cfg.aspect.is_long() {
            self.slots.retain(|s| s.photo_idx.is_some());
            if self.slots.is_empty() {
                self.slots.push(CollageSlotState::default());
            }
            self.selected = self.selected.min(self.slots.len() - 1);
            return;
        }
        let base_slots = collage::layout_by_id(&self.layout_id)
            .map(|l| l.slots)
            .unwrap_or_default();
        self.custom_slots = base_slots;
        let want = self.custom_slots.len().max(1);
        if self.slots.len() > want {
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
        self.swap_from = None;
    }

    pub fn set_layout(&mut self, id: &str) {
        self.push_undo();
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

    pub fn set_aspect(&mut self, a: CollageAspect) {
        self.push_undo();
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

    pub fn put_in_empty(&mut self, file_idx: usize) -> bool {
        if self.cfg.aspect.is_long() {
            if let Some(p) = self.slots.iter().position(|s| s.photo_idx.is_none()) {
                self.slots[p].photo_idx = Some(file_idx);
                self.slots[p].reset_view();
                self.selected = p;
            } else {
                self.slots.push(CollageSlotState {
                    photo_idx: Some(file_idx),
                    ..Default::default()
                });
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

    pub fn slot_of(&self, file_idx: usize) -> Option<usize> {
        self.slots.iter().position(|s| s.photo_idx == Some(file_idx))
    }

    pub fn swap_slots(&mut self, a: usize, b: usize) {
        if a < self.slots.len() && b < self.slots.len() && a != b {
            self.push_undo();
            self.slots.swap(a, b);
            self.selected = b;
            self.dirty = true;
        }
    }

    pub fn rotate_slot(&mut self, i: usize) {
        if self.slots.get(i).and_then(|s| s.photo_idx).is_some() {
            self.push_undo();
            self.slots[i].rot = (self.slots[i].rot + 1) % 4;
            self.dirty = true;
        }
    }

    pub fn clear_slot(&mut self, i: usize) {
        self.push_undo();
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
        self.push_undo();
        for s in &mut self.slots {
            s.photo_idx = None;
            s.reset_view();
        }
        self.dirty = true;
    }

    // ---- 自由文字图层操作 ----

    /// 添加外部导入的 PNG/WebP 贴纸图层（支持 Fluent Emoji / Noto Emoji / 任意可商用 PNG）
    pub fn add_png_sticker(&mut self, path: PathBuf) {
        self.push_undo();
        let id = self.next_text_id;
        self.next_text_id += 1;
        let off = ((self.cfg.sticker_layers.len() % 5) as f32) * 0.04;
        self.cfg.sticker_layers.push(CollageStickerLayer {
            id,
            path: path.to_string_lossy().to_string(),
            x: (0.5 + off).clamp(0.15, 0.85),
            y: (0.5 + off).clamp(0.15, 0.85),
            size: 0.16,
            rotation_deg: 0.0,
        });
        self.selected_text = Some(id);
        self.dirty = true;
    }

    pub fn add_text_layer(&mut self, preset_idx: Option<usize>) {
        self.push_undo();
        let id = self.next_text_id;
        self.next_text_id += 1;
        let presets = collage::text_style_presets();
        let mut layer = preset_idx
            .and_then(|i| presets.get(i).map(|(_, l)| l.clone()))
            .unwrap_or_else(|| CollageTextLayer::new_default(id));
        layer.id = id;
        // 避免多次添加完全重叠
        let offset = ((self.cfg.text_layers.len() % 5) as f32) * 0.04;
        layer.y = (layer.y + offset).clamp(0.12, 0.88);
        self.cfg.text_layers.push(layer);
        self.selected_text = Some(id);
        self.focus_text_edit = true;
        self.right_tab = 1;
        self.dirty = true;
    }

    pub fn duplicate_selected_text(&mut self) -> bool {
        let Some(tid) = self.selected_text else { return false; };
        let Some(orig) = self.cfg.text_layers.iter().find(|t| t.id == tid).cloned() else {
            return false;
        };
        self.push_undo();
        let id = self.next_text_id;
        self.next_text_id += 1;
        let mut copy = orig;
        copy.id = id;
        copy.x = (copy.x + 0.04).clamp(0.08, 0.92);
        copy.y = (copy.y + 0.04).clamp(0.08, 0.92);
        self.cfg.text_layers.push(copy);
        self.selected_text = Some(id);
        self.dirty = true;
        true
    }

    pub fn delete_selected_text(&mut self) -> bool {
        let Some(tid) = self.selected_text else { return false; };
        if let Some(pos) = self.cfg.text_layers.iter().position(|t| t.id == tid) {
            self.push_undo();
            self.cfg.text_layers.remove(pos);
            self.selected_text = None;
            self.dirty = true;
            return true;
        }
        if let Some(pos) = self.cfg.sticker_layers.iter().position(|t| t.id == tid) {
            self.push_undo();
            self.cfg.sticker_layers.remove(pos);
            self.selected_text = None;
            self.dirty = true;
            return true;
        }
        false
    }

    pub fn bring_selected_text_front(&mut self) {
        let Some(tid) = self.selected_text else { return; };
        if let Some(pos) = self.cfg.text_layers.iter().position(|t| t.id == tid) {
            if pos + 1 < self.cfg.text_layers.len() {
                self.push_undo();
                let item = self.cfg.text_layers.remove(pos);
                self.cfg.text_layers.push(item);
                self.dirty = true;
            }
        }
    }

    fn img_for(&mut self, idx: usize, files: &[PathBuf], limit: u32) -> Option<Arc<DynamicImage>> {
        if let Some(v) = self.cache.get(&idx) {
            return Some(v.clone());
        }
        let p = files.get(idx)?;
        let im = load_oriented(p)?;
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
        self.film.clear();
        self.film_failed.clear();
        self.film_rx = None;
        self.film_started_gen = 0;
        self.tex = None;
        self.tex_key.clear();
        self.dirty = true;
    }

    fn resolve_font_cached(
        font_cache: &mut HashMap<String, FontArc>,
        name: Option<&str>,
        fonts: &[(String, String)],
        fallback: Option<&FontArc>,
    ) -> Option<FontArc> {
        if let Some(n) = name {
            if let Some((_, path)) = fonts.iter().find(|(fnm, _)| fnm == n) {
                if let Some(f) = font_cache.get(path) {
                    return Some(f.clone());
                }
                if let Some(f) = render::load_font(path) {
                    font_cache.insert(path.clone(), f.clone());
                    return Some(f);
                }
            }
        }
        if let Some(fb) = fallback {
            return Some(fb.clone());
        }
        if let Some((_, path)) = fonts.first() {
            if let Some(f) = font_cache.get(path) {
                return Some(f.clone());
            }
            if let Some(f) = render::load_font(path) {
                font_cache.insert(path.clone(), f.clone());
                return Some(f);
            }
        }
        None
    }

    /// 预览合成：最长边 `limit`，同时更新文字命中包围盒
    pub fn rebuild(
        &mut self,
        ctx: &egui::Context,
        files: &[PathBuf],
        font_pairs: &[(String, String)],
        fallback_font: Option<FontArc>,
        limit: u32,
    ) {
        let layout = self.layout();
        let key = self.signature(limit);
        if key == self.tex_key && self.tex.is_some() {
            self.dirty = false;
            return;
        }
        let idxs: Vec<Option<usize>> = self.slots.iter().map(|s| s.photo_idx).collect();
        let mut owned: Vec<Option<Arc<DynamicImage>>> = Vec::with_capacity(idxs.len());
        for idx in idxs {
            owned.push(match idx {
                Some(i) => self.img_for(i, files, 1400),
                None => None,
            });
        }
        // 预先把用到的字体加载到局部映射，避免在闭包里可变借用 self.font_cache
        let mut resolved_map: HashMap<Option<String>, FontArc> = HashMap::new();
        for layer in &self.cfg.text_layers {
            if !resolved_map.contains_key(&layer.font_name) {
                if let Some(f) = Self::resolve_font_cached(
                    &mut self.font_cache,
                    layer.font_name.as_deref(),
                    font_pairs,
                    fallback_font.as_ref(),
                ) {
                    resolved_map.insert(layer.font_name.clone(), f);
                }
            }
        }
        let t0 = std::time::Instant::now();
        let refs: Vec<Option<&DynamicImage>> = owned.iter().map(|o| o.as_deref()).collect();
        let (out, hit_boxes) = collage::render_collage_full(
            &layout,
            &self.cfg,
            &self.slots,
            &refs,
            limit,
            &|name| resolved_map.get(&name.map(|s| s.to_string())).cloned(),
        );
        self.last_render_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.hit_boxes = hit_boxes;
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

    fn signature(&self, limit: u32) -> String {
        let mut s = format!(
            "g{}|{}|{}|{:?}|{:.2}|{:.2}|{:.2}|{:?}",
            self.files_generation,
            limit,
            self.layout_id,
            self.cfg.aspect,
            self.cfg.outer_pad,
            self.cfg.gutter,
            self.cfg.radius,
            self.cfg.bg_color
        );
        for r in &self.custom_slots {
            s.push_str(&format!("[{:.3},{:.3},{:.3},{:.3}]", r.x, r.y, r.w, r.h));
        }
        for sl in &self.slots {
            s.push_str(&format!(
                ";{:?},{:.3},{:.3},{:.2},{}",
                sl.photo_idx, sl.pan.0, sl.pan.1, sl.zoom, sl.rot
            ));
        }
        for t in &self.cfg.text_layers {
            s.push_str(&format!(
                "|T:{}:{}:{:.3},{:.3},{:.3},{:.1},{:?},{},{:.2},{:.2},{:.2},{:?},{:?},{:?}",
                t.id,
                t.text,
                t.x,
                t.y,
                t.font_size,
                t.rotation_deg,
                t.align,
                t.vertical,
                t.letter_spacing,
                t.line_height,
                t.max_width,
                t.color,
                t.font_name,
                t.style
            ));
        }
        for st in &self.cfg.sticker_layers {
            s.push_str(&format!(
                "|S:{}:{}:{:.3},{:.3},{:.3},{:.1}",
                st.id, st.path, st.x, st.y, st.size, st.rotation_deg
            ));
        }
        s
    }
}

// ---------------------------------------------------------------- 辅助函数

fn truncate_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// 将拼图画布中的归一化格子坐标映射到屏幕矩形
fn slot_screen_rect(draw: egui::Rect, cfg: &CollageConfig, s: &SlotRect) -> egui::Rect {
    let short = draw.width().min(draw.height());
    let pad = short * cfg.outer_pad.clamp(0.0, 12.0) / 100.0;
    let gut = short * cfg.gutter.clamp(0.0, 8.0) / 100.0;
    let iw = (draw.width() - pad * 2.0).max(1.0);
    let ih = (draw.height() - pad * 2.0).max(1.0);
    let half = gut * 0.5;
    egui::Rect::from_min_size(
        egui::pos2(draw.left() + pad + s.x * iw + half, draw.top() + pad + s.y * ih + half),
        egui::vec2((s.w * iw - gut).max(4.0), (s.h * ih - gut).max(4.0)),
    )
}

/// 检测指针是否落在某个内部缝隙上，返回 (vertical, 归一化坐标)
fn detect_gutter(
    pos: egui::Pos2,
    draw: egui::Rect,
    cfg: &CollageConfig,
    slots: &[SlotRect],
) -> Option<(bool, f32)> {
    if cfg.aspect.is_long() || slots.len() < 2 {
        return None;
    }
    let short = draw.width().min(draw.height());
    let pad = short * cfg.outer_pad.clamp(0.0, 12.0) / 100.0;
    let iw = (draw.width() - pad * 2.0).max(1.0);
    let ih = (draw.height() - pad * 2.0).max(1.0);
    let nx = (pos.x - draw.left() - pad) / iw;
    let ny = (pos.y - draw.top() - pad) / ih;
    if !(0.0..=1.0).contains(&nx) || !(0.0..=1.0).contains(&ny) {
        return None;
    }
    let tol_x = 7.0 / iw;
    let tol_y = 7.0 / ih;

    // 检查所有内部垂直边界
    for s in slots {
        let edge = s.x + s.w;
        if edge > 0.05 && edge < 0.95 && (nx - edge).abs() < tol_x && ny >= s.y && ny <= s.y + s.h {
            return Some((true, edge));
        }
    }
    // 检查所有内部水平边界
    for s in slots {
        let edge = s.y + s.h;
        if edge > 0.05 && edge < 0.95 && (ny - edge).abs() < tol_y && nx >= s.x && nx <= s.x + s.w {
            return Some((false, edge));
        }
    }
    None
}

/// 拖动内部缝隙时同步更新所有贴着该缝隙的格子
fn apply_gutter_move(slots: &mut [SlotRect], vertical: bool, from: f32, target: f32) -> f32 {
    let eps = 0.012;
    let min_dim = 0.15;
    let mut lo = 0.15f32;
    let mut hi = 0.85f32;

    for s in slots.iter() {
        if vertical {
            if ((s.x + s.w) - from).abs() < eps {
                lo = lo.max(s.x + min_dim);
            }
            if (s.x - from).abs() < eps {
                hi = hi.min(s.x + s.w - min_dim);
            }
        } else {
            if ((s.y + s.h) - from).abs() < eps {
                lo = lo.max(s.y + min_dim);
            }
            if (s.y - from).abs() < eps {
                hi = hi.min(s.y + s.h - min_dim);
            }
        }
    }
    if lo >= hi {
        return from;
    }
    let mut next = target.clamp(lo, hi);
    for snap in [0.25f32, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75] {
        if (next - snap).abs() < 0.015 && snap >= lo && snap <= hi {
            next = snap;
            break;
        }
    }
    for s in slots.iter_mut() {
        if vertical {
            if ((s.x + s.w) - from).abs() < eps {
                s.w = (next - s.x).max(min_dim);
            } else if (s.x - from).abs() < eps {
                let right = s.x + s.w;
                s.x = next;
                s.w = (right - next).max(min_dim);
            }
        } else if ((s.y + s.h) - from).abs() < eps {
            s.h = (next - s.y).max(min_dim);
        } else if (s.y - from).abs() < eps {
            let bot = s.y + s.h;
            s.y = next;
            s.h = (bot - next).max(min_dim);
        }
    }
    next
}

// ---------------------------------------------------------------- 左栏

impl App {
    pub fn ui_left_collage(&mut self, ctx: &egui::Context, p: Pal) {
        if self.immersive {
            return;
        }
        egui::SidePanel::left("collage_tpl")
            .exact_width(226.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("拼图版式").size(10.5).color(p.dim));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{} 格", self.collage.slots.len()))
                                .size(9.5)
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
                            ui.add_space(3.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for l in layouts.iter().filter(|l| l.group == g) {
                                    let sel = self.collage.layout_id == l.id;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(54.0, 54.0),
                                        egui::Sense::click(),
                                    );
                                    let hover = ctx.animate_bool(resp.id, resp.hovered());
                                    let painter = ui.painter().clone();
                                    painter.rect_filled(
                                        rect,
                                        8.0,
                                        if sel {
                                            ACCENT.gamma_multiply(0.18)
                                        } else if hover > 0.05 {
                                            p.card_hi
                                        } else {
                                            p.card
                                        },
                                    );
                                    painter.rect_stroke(
                                        rect,
                                        8.0,
                                        egui::Stroke::new(
                                            if sel { 1.5_f32 } else { 1.0_f32 },
                                            if sel {
                                                ACCENT
                                            } else if hover > 0.1 {
                                                p.border_hi
                                            } else {
                                                p.line
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    let inner = rect.shrink(8.0);
                                    let gap = if l.slots.len() > 4 { 1.2 } else { 2.0 };
                                    for s in &l.slots {
                                        let r = egui::Rect::from_min_size(
                                            egui::pos2(
                                                inner.left() + s.x * inner.width(),
                                                inner.top() + s.y * inner.height(),
                                            ),
                                            egui::vec2(
                                                (s.w * inner.width() - gap).max(1.0),
                                                (s.h * inner.height() - gap).max(1.0),
                                            ),
                                        );
                                        painter.rect_filled(
                                            r,
                                            1.8,
                                            if sel { ACCENT.gamma_multiply(0.85) } else { p.dim },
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
        if self.immersive {
            return;
        }
        let font_names: Vec<String> = self.fonts.iter().map(|f| f.name.clone()).collect();
        egui::SidePanel::right("collage_side")
            .exact_width(296.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(12, 10)))
            .show(ctx, |ui| {
                // 顶部三子标签（排版 | 文字 | 贴纸）
                if let Some(tab) = segmented_switch_3(
                    ui,
                    p,
                    "col_rtab",
                    ["排版", "文字", "贴纸"],
                    self.collage.right_tab,
                    ui.available_width(),
                    28.0,
                ) {
                    self.collage.right_tab = tab;
                }
                ui.add_space(6.0);

                // 顶栏工具行：工程存取 + 精细微调
                let fine = self.fine_tune;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if chip_btn(ui, p, "存工程", false, 9.5, egui::vec2(52.0, 20.0))
                        .on_hover_text("保存当前拼图布局、文字与贴纸为 .gsc 工程文件")
                        .clicked()
                    {
                        self.save_collage_project();
                    }
                    if chip_btn(ui, p, "开工程", false, 9.5, egui::vec2(52.0, 20.0))
                        .on_hover_text("打开已保存的 .gsc 拼图工程文件（也可直接拖入窗口）")
                        .clicked()
                    {
                        self.open_collage_project_dialog();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chip_btn(
                            ui,
                            p,
                            if fine { "微调 0.01% · 开" } else { "微调 0.01%" },
                            fine,
                            9.5,
                            egui::vec2(88.0, 20.0),
                        )
                        .on_hover_text("开启后所有百分比滑块支持 0.01% 精细微调与 ± 步进")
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
                        if self.collage.right_tab == 1 {
                        // ---- Tab 1：花字自由加字模块 ----
                        group(ui, p, "自由文字 / 花字", |ui| {
                            ui.horizontal(|ui| {
                                if pill(ui, p, "+ 地点标注", true, 92.0)
                                    .on_hover_text("添加带红色图钉的地点标注（如 📍 屯溪老街）")
                                    .clicked()
                                {
                                    self.collage.add_text_layer(Some(0));
                                }
                                if pill(ui, p, "+ 配文", false, 64.0)
                                    .on_hover_text("添加支持自动换行与表情的旅行配文")
                                    .clicked()
                                {
                                    self.collage.add_text_layer(Some(1));
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} 层",
                                                self.collage.cfg.text_layers.len()
                                            ))
                                            .size(9.5)
                                            .color(p.mute),
                                        );
                                    },
                                );
                            });

                            if !self.collage.cfg.text_layers.is_empty() {
                                ui.add_space(6.0);
                                let layers_meta: Vec<(u64, String)> = self
                                    .collage
                                    .cfg
                                    .text_layers
                                    .iter()
                                    .enumerate()
                                    .map(|(i, t)| {
                                        let preview = t
                                            .text
                                            .lines()
                                            .next()
                                            .unwrap_or("")
                                            .trim();
                                        let label = if preview.is_empty() {
                                            format!("文字 {}", i + 1)
                                        } else {
                                            truncate_str(preview, 6)
                                        };
                                        (t.id, label)
                                    })
                                    .collect();
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    for (tid, label) in layers_meta {
                                        let sel = self.collage.selected_text == Some(tid);
                                        if chip_btn(ui, p, &label, sel, 9.5, egui::vec2(52.0, 22.0))
                                            .clicked()
                                        {
                                            self.collage.selected_text =
                                                if sel { None } else { Some(tid) };
                                        }
                                    }
                                });
                            }

                            // 选中文字图层 → 展开文字编辑面板
                            if let Some(tid) = self.collage.selected_text {
                                if let Some(pos) = self
                                    .collage
                                    .cfg
                                    .text_layers
                                    .iter()
                                    .position(|t| t.id == tid)
                                {
                                    ui.add_space(8.0);
                                    let mut changed = false;
                                    let mut need_undo_commit = false;

                                    // 文案输入
                                    let te_resp = ui.add(
                                        egui::TextEdit::multiline(
                                            &mut self.collage.cfg.text_layers[pos].text,
                                        )
                                        .desired_rows(2)
                                        .desired_width(ui.available_width())
                                        .hint_text("输入标题或配文（支持回车换行）"),
                                    );
                                    if self.collage.focus_text_edit {
                                        te_resp.request_focus();
                                        self.collage.focus_text_edit = false;
                                    }
                                    if te_resp.changed() {
                                        changed = true;
                                    }

                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                                        for (gi, gname) in collage::STICKER_GROUPS.iter().enumerate() {
                                            let sel = self.collage.sticker_group == gi;
                                            if chip_btn(ui, p, gname, sel, 9.0, egui::vec2(36.0, 19.0)).clicked() {
                                                self.collage.sticker_group = gi;
                                            }
                                        }
                                    });
                                    ui.add_space(3.0);
                                    let active_group = collage::STICKER_GROUPS
                                        .get(self.collage.sticker_group)
                                        .copied()
                                        .unwrap_or("心情");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                        for st in collage::STICKERS.iter().filter(|x| x.group == active_group) {
                                            if !self.collage.sticker_tex.contains_key(&st.ch) {
                                                if let Some(rgba) = collage::render_sticker_rgba(st.ch, 48) {
                                                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                                                        [rgba.width() as usize, rgba.height() as usize],
                                                        rgba.as_raw(),
                                                    );
                                                    let th = ctx.load_texture(
                                                        format!("stk_{:x}", st.ch as u32),
                                                        ci,
                                                        egui::TextureOptions::LINEAR,
                                                    );
                                                    self.collage.sticker_tex.insert(st.ch, th);
                                                }
                                            }
                                            let (br, bresp) = ui.allocate_exact_size(
                                                egui::vec2(28.0, 26.0),
                                                egui::Sense::click(),
                                            );
                                            let hov = ui.ctx().animate_bool(bresp.id, bresp.hovered());
                                            let pt = ui.painter().clone();
                                            pt.rect_filled(
                                                br,
                                                6.0,
                                                if hov > 0.05 { p.btn_hi } else { p.card_hi },
                                            );
                                            if let Some(th) = self.collage.sticker_tex.get(&st.ch) {
                                                pt.image(
                                                    th.id(),
                                                    br.shrink(3.0),
                                                    egui::Rect::from_min_max(
                                                        egui::pos2(0.0, 0.0),
                                                        egui::pos2(1.0, 1.0),
                                                    ),
                                                    egui::Color32::WHITE,
                                                );
                                            }
                                            if bresp.on_hover_text(format!("点击插入：{}", st.name)).clicked() {
                                                self.collage.push_undo();
                                                self.collage.cfg.text_layers[pos].text.push_str(st.tag);
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new("一键花字 / 标注预设").size(9.5).color(p.mute));
                                    ui.add_space(3.0);
                                    let presets = collage::text_style_presets();
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                        for (pname, preset) in &presets {
                                            let is_cur = self.collage.cfg.text_layers[pos].style.kind_name()
                                                == preset.style.kind_name()
                                                && self.collage.cfg.text_layers[pos].vertical == preset.vertical;
                                            if chip_btn(ui, p, pname, is_cur, 9.5, egui::vec2(68.0, 22.0))
                                                .clicked()
                                            {
                                                self.collage.push_undo();
                                                self.collage.cfg.text_layers[pos]
                                                    .apply_preset_keep_text(preset);
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.add_space(6.0);
                                    // 字体选择 + 横排/竖排
                                    ui.horizontal(|ui| {
                                        let cur_font = self.collage.cfg.text_layers[pos]
                                            .font_name
                                            .clone()
                                            .unwrap_or_else(|| "默认字体".to_string());
                                        egui::ComboBox::from_id_salt("collage_text_font")
                                            .selected_text(truncate_str(&cur_font, 7))
                                            .width(96.0)
                                            .show_ui(ui, |ui| {
                                                if ui
                                                    .selectable_label(
                                                        self.collage.cfg.text_layers[pos]
                                                            .font_name
                                                            .is_none(),
                                                        "默认字体",
                                                    )
                                                    .clicked()
                                                {
                                                    self.collage.cfg.text_layers[pos].font_name = None;
                                                    changed = true;
                                                }
                                                for fnm in &font_names {
                                                    let sel = self.collage.cfg.text_layers[pos]
                                                        .font_name
                                                        .as_deref()
                                                        == Some(fnm.as_str());
                                                    if ui.selectable_label(sel, fnm).clicked() {
                                                        self.collage.cfg.text_layers[pos].font_name =
                                                            Some(fnm.clone());
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        if chip_btn(ui, p, "+字体", false, 9.0, egui::vec2(42.0, 22.0))
                                            .on_hover_text("手动导入本地 .ttf / .otf 字体文件")
                                            .clicked()
                                        {
                                            let prev_name = self.font_name.clone();
                                            self.import_fonts();
                                            if self.font_name != prev_name {
                                                self.collage.cfg.text_layers[pos].font_name =
                                                    Some(self.font_name.clone());
                                                changed = true;
                                            }
                                        }
                                        let vert = self.collage.cfg.text_layers[pos].vertical;
                                        if chip_btn(ui, p, "横排", !vert, 9.5, egui::vec2(42.0, 22.0))
                                            .clicked()
                                        {
                                            self.collage.cfg.text_layers[pos].vertical = false;
                                            changed = true;
                                        }
                                        if chip_btn(ui, p, "竖排", vert, 9.5, egui::vec2(42.0, 22.0))
                                            .clicked()
                                        {
                                            self.collage.cfg.text_layers[pos].vertical = true;
                                            changed = true;
                                        }
                                    });

                                    ui.add_space(4.0);
                                    // 对齐 + 文字颜色
                                    ui.horizontal(|ui| {
                                        let cur_align = self.collage.cfg.text_layers[pos].align;
                                        for (al, lbl) in [
                                            (TextAlign::Left, "左"),
                                            (TextAlign::Center, "中"),
                                            (TextAlign::Right, "右"),
                                        ] {
                                            if chip_btn(
                                                ui,
                                                p,
                                                lbl,
                                                cur_align == al,
                                                9.5,
                                                egui::vec2(26.0, 20.0),
                                            )
                                            .clicked()
                                            {
                                                self.collage.cfg.text_layers[pos].align = al;
                                                changed = true;
                                            }
                                        }
                                        ui.add_space(6.0);
                                        ui.label(egui::RichText::new("字色").size(9.5).color(p.mute));
                                        let mut rgb = [
                                            self.collage.cfg.text_layers[pos].color[0],
                                            self.collage.cfg.text_layers[pos].color[1],
                                            self.collage.cfg.text_layers[pos].color[2],
                                        ];
                                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                                            self.collage.cfg.text_layers[pos].color[0] = rgb[0];
                                            self.collage.cfg.text_layers[pos].color[1] = rgb[1];
                                            self.collage.cfg.text_layers[pos].color[2] = rgb[2];
                                            changed = true;
                                        }
                                        // 装饰色（描边 / 胶囊底 / 荧光笔色）
                                        match &mut self.collage.cfg.text_layers[pos].style {
                                            CollageTextStyle::LocationPin { pin_color, .. } => {
                                                ui.label(egui::RichText::new("图钉").size(9.5).color(p.mute));
                                                let mut pc = [pin_color[0], pin_color[1], pin_color[2]];
                                                if ui.color_edit_button_srgb(&mut pc).changed() {
                                                    pin_color[0] = pc[0];
                                                    pin_color[1] = pc[1];
                                                    pin_color[2] = pc[2];
                                                    changed = true;
                                                }
                                            }
                                            CollageTextStyle::Outline { stroke_color, .. } => {
                                                ui.label(egui::RichText::new("描边").size(9.5).color(p.mute));
                                                let mut sc = [stroke_color[0], stroke_color[1], stroke_color[2]];
                                                if ui.color_edit_button_srgb(&mut sc).changed() {
                                                    stroke_color[0] = sc[0];
                                                    stroke_color[1] = sc[1];
                                                    stroke_color[2] = sc[2];
                                                    changed = true;
                                                }
                                            }
                                            CollageTextStyle::PillBox { bg_color, .. } => {
                                                ui.label(egui::RichText::new("胶囊").size(9.5).color(p.mute));
                                                let mut bc = [bg_color[0], bg_color[1], bg_color[2]];
                                                if ui.color_edit_button_srgb(&mut bc).changed() {
                                                    bg_color[0] = bc[0];
                                                    bg_color[1] = bc[1];
                                                    bg_color[2] = bc[2];
                                                    changed = true;
                                                }
                                            }
                                            CollageTextStyle::MarkerUnderline { bar_color, .. } => {
                                                ui.label(egui::RichText::new("色带").size(9.5).color(p.mute));
                                                let mut mc = [bar_color[0], bar_color[1], bar_color[2]];
                                                if ui.color_edit_button_srgb(&mut mc).changed() {
                                                    bar_color[0] = mc[0];
                                                    bar_color[1] = mc[1];
                                                    bar_color[2] = mc[2];
                                                    changed = true;
                                                }
                                            }
                                            _ => {}
                                        }
                                    });

                                    ui.add_space(4.0);
                                    // 细轨滑块：字号 / 字距 / 行距 / 旋转
                                    let mut sz_pct = self.collage.cfg.text_layers[pos].font_size * 100.0;
                                    let r_sz = ui_slim_slider_fine(ui, p, "字号", &mut sz_pct, 2.0..=20.0, 6.8, 1, "%", fine);
                                    if r_sz.changed() {
                                        self.collage.cfg.text_layers[pos].font_size = sz_pct / 100.0;
                                        changed = true;
                                    }
                                    if r_sz.drag_started() { self.collage.begin_tx(); }
                                    need_undo_commit |= r_sz.drag_stopped();

                                    let r_sp = ui_slim_slider_fine(ui, p, "字距", &mut self.collage.cfg.text_layers[pos].letter_spacing, -0.04..=0.45, 0.06, 2, "", fine);
                                    if r_sp.changed() {
                                        changed = true;
                                    }
                                    if r_sp.drag_started() { self.collage.begin_tx(); }
                                    need_undo_commit |= r_sp.drag_stopped();

                                    let r_lh = ui_slim_slider_fine(ui, p, "行距", &mut self.collage.cfg.text_layers[pos].line_height, 0.95..=2.0, 1.28, 2, "", fine);
                                    if r_lh.changed() {
                                        changed = true;
                                    }
                                    if r_lh.drag_started() { self.collage.begin_tx(); }
                                    need_undo_commit |= r_lh.drag_stopped();

                                    let mut mw_pct = self.collage.cfg.text_layers[pos].max_width * 100.0;
                                    let r_mw = ui_slim_slider_fine(ui, p, "行宽", &mut mw_pct, 30.0..=96.0, 88.0, 0, "%", fine);
                                    if r_mw.changed() {
                                        self.collage.cfg.text_layers[pos].max_width = mw_pct / 100.0;
                                        changed = true;
                                    }
                                    if r_mw.drag_started() { self.collage.begin_tx(); }
                                    need_undo_commit |= r_mw.drag_stopped();

                                    let r_rot = ui_slim_slider_fine(ui, p, "旋转", &mut self.collage.cfg.text_layers[pos].rotation_deg, -90.0..=90.0, 0.0, 0, "°", fine);
                                    if r_rot.changed() {
                                        changed = true;
                                    }
                                    if r_rot.drag_started() { self.collage.begin_tx(); }
                                    need_undo_commit |= r_rot.drag_stopped();

                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if chip_btn(ui, p, "复制", false, 9.5, egui::vec2(52.0, 22.0))
                                            .clicked()
                                        {
                                            self.collage.duplicate_selected_text();
                                        }
                                        if chip_btn(ui, p, "置顶", false, 9.5, egui::vec2(52.0, 22.0))
                                            .clicked()
                                        {
                                            self.collage.bring_selected_text_front();
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("删除")
                                                        .size(9.5)
                                                        .color(crate::theme::RED),
                                                )
                                                .fill(p.card_hi)
                                                .corner_radius(11.0)
                                                .min_size(egui::vec2(52.0, 22.0)),
                                            )
                                            .clicked()
                                        {
                                            self.collage.delete_selected_text();
                                        }
                                    });

                                    if need_undo_commit {
                                        self.collage.commit_tx();
                                    }
                                    if changed {
                                        self.collage.dirty = true;
                                    }
                                }
                            }
                        });
                        } else if self.collage.right_tab == 2 {
                        // ---- Tab 2：外部可商用 PNG 贴纸包（stickers/ 目录）----
                        group(ui, p, "导入贴纸 / 商用表情包", |ui| {
                            ui.horizontal(|ui| {
                                if chip_btn(ui, p, "+ 导入 PNG 贴纸", true, 9.5, egui::vec2(106.0, 22.0))
                                    .on_hover_text("支持导入 Fluent Emoji / Noto Emoji / Twemoji 等可商用 PNG 表情包")
                                    .clicked()
                                {
                                    if let Some(picks) = rfd::FileDialog::new()
                                        .set_title("选择 PNG / WebP 贴纸（可多选）")
                                        .add_filter("贴纸图片", &["png", "webp"])
                                        .pick_files()
                                    {
                                        let dir = crate::util::stickers_dir();
                                        let mut added = 0usize;
                                        for src in picks {
                                            if let Some(fname) = src.file_name() {
                                                let dst = dir.join(fname);
                                                if std::fs::copy(&src, &dst).is_ok() {
                                                    added += 1;
                                                }
                                            }
                                        }
                                        self.collage.custom_stickers = crate::util::scan_stickers();
                                        if added > 0 {
                                            self.show_toast(format!("已导入 {} 个贴纸，点击即可贴到拼图上", added));
                                        }
                                    }
                                }
                                if chip_btn(ui, p, "打开目录", false, 9.5, egui::vec2(62.0, 22.0))
                                    .on_hover_text("直接把下载好的 PNG 表情包丢进 stickers/ 文件夹")
                                    .clicked()
                                {
                                    let _ = std::process::Command::new("explorer")
                                        .arg(crate::util::stickers_dir())
                                        .spawn();
                                }
                                if chip_btn(ui, p, "刷新", false, 9.5, egui::vec2(38.0, 22.0))
                                    .clicked()
                                {
                                    self.collage.custom_stickers = crate::util::scan_stickers();
                                }
                            });
                            if self.collage.custom_stickers.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("可把 Fluent Emoji / Noto Emoji 等可商用 PNG 直接放入 stickers/ 目录")
                                        .size(9.0)
                                        .color(p.mute),
                                );
                            } else {
                                ui.add_space(6.0);
                                let list = self.collage.custom_stickers.clone();
                                egui::ScrollArea::vertical()
                                    .id_salt("custom_stickers_scroll")
                                    .max_height(320.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    for sp in list {
                                        if !self.collage.custom_sticker_tex.contains_key(&sp) {
                                            if let Ok(im) = image::open(&sp) {
                                                let small = im.thumbnail(64, 64).to_rgba8();
                                                let ci = egui::ColorImage::from_rgba_unmultiplied(
                                                    [small.width() as usize, small.height() as usize],
                                                    small.as_raw(),
                                                );
                                                let th = ctx.load_texture(
                                                    format!("cstk_{}", sp.display()),
                                                    ci,
                                                    egui::TextureOptions::LINEAR,
                                                );
                                                self.collage.custom_sticker_tex.insert(sp.clone(), th);
                                            }
                                        }
                                        let (br, bresp) = ui.allocate_exact_size(
                                            egui::vec2(34.0, 34.0),
                                            egui::Sense::click(),
                                        );
                                        let pt = ui.painter().clone();
                                        pt.rect_filled(br, 6.0, p.card_hi);
                                        if let Some(th) = self.collage.custom_sticker_tex.get(&sp) {
                                            pt.image(
                                                th.id(),
                                                br.shrink(3.0),
                                                egui::Rect::from_min_max(
                                                    egui::pos2(0.0, 0.0),
                                                    egui::pos2(1.0, 1.0),
                                                ),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        let fname = sp.file_stem().unwrap_or_default().to_string_lossy().to_string();
                                        if bresp.on_hover_text(format!("贴入：{}", fname)).clicked() {
                                            self.collage.add_png_sticker(sp);
                                        }
                                    }
                                });
                                    });
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("提示：点击贴纸直接贴到画布，画布上可拖动缩放")
                                .size(9.0)
                                .color(p.mute),
                        );
                        } else {
                        // ---- Tab 0：排版（画幅 + 间距圆角 + 底色 + 格子 + 导出参数）----
                        group(ui, p, "画幅比例", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                for a in CollageAspect::all() {
                                    let sel = self.collage.cfg.aspect == a;
                                    if chip_btn(ui, p, a.label(), sel, 10.0, egui::vec2(52.0, 22.0))
                                        .clicked()
                                    {
                                        self.collage.set_aspect(a);
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // ---- 间距与圆角（自绘细轨滑块）----
                        group(ui, p, "间距与圆角", |ui| {
                            let r1 = ui_slim_slider_fine(ui, p, "外边距", &mut self.collage.cfg.outer_pad, 0.0..=12.0, 2.4, 1, "%", fine);
                            let r2 = ui_slim_slider_fine(ui, p, "格间距", &mut self.collage.cfg.gutter, 0.0..=8.0, 1.6, 1, "%", fine);
                            let r3 = ui_slim_slider_fine(ui, p, "圆角", &mut self.collage.cfg.radius, 0.0..=25.0, 2.0, 1, "%", fine);
                            if r1.changed() || r2.changed() || r3.changed() {
                                self.collage.dirty = true;
                            }
                            if r1.drag_started() || r2.drag_started() || r3.drag_started() {
                                self.collage.begin_tx();
                            }
                            if r1.drag_stopped() || r2.drag_stopped() || r3.drag_stopped() {
                                self.collage.commit_tx();
                            }
                        });
                        ui.add_space(8.0);

                        // ---- 底色 ----
                        group(ui, p, "画布底色", |ui| {
                            let presets: [[u8; 3]; 6] = [
                                [255, 255, 255],
                                [245, 243, 238],
                                [238, 240, 244],
                                [36, 36, 40],
                                [17, 17, 19],
                                [244, 234, 224],
                            ];
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for c in presets {
                                    let sel = self.collage.cfg.bg_color == c;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(24.0, 24.0),
                                        egui::Sense::click(),
                                    );
                                    let painter = ui.painter().clone();
                                    painter.rect_filled(
                                        rect,
                                        12.0,
                                        egui::Color32::from_rgb(c[0], c[1], c[2]),
                                    );
                                    painter.circle_stroke(
                                        rect.center(),
                                        12.0,
                                        egui::Stroke::new(
                                            if sel { 2.0_f32 } else { 1.0_f32 },
                                            if sel { ACCENT } else { p.border },
                                        ),
                                    );
                                    if resp.clicked() {
                                        self.collage.push_undo();
                                        self.collage.cfg.bg_color = c;
                                        self.collage.dirty = true;
                                    }
                                }
                                if ui.color_edit_button_srgb(&mut self.collage.cfg.bg_color).changed() {
                                    self.collage.dirty = true;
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
                                    None => "空位".to_string(),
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
                                        self.collage.selected_text = None;
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(truncate_str(&label, 12))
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
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new("转").size(9.0).color(p.mute),
                                                    )
                                                    .fill(p.card_hi)
                                                    .corner_radius(5.0)
                                                    .min_size(egui::vec2(20.0, 18.0)),
                                                )
                                                .on_hover_text("顺时针旋转 90°")
                                                .clicked()
                                            {
                                                self.collage.rotate_slot(i);
                                            }
                                        },
                                    );
                                });
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if chip_btn(ui, p, "全部清空", false, 9.5, egui::vec2(66.0, 22.0))
                                    .clicked()
                                {
                                    self.collage.clear_all();
                                }
                                if chip_btn(ui, p, "整体随机", false, 9.5, egui::vec2(66.0, 22.0))
                                    .on_hover_text("把所有照片打乱后依次填满格子")
                                    .clicked()
                                {
                                    let mut idx: Vec<usize> = (0..self.collage.files.len()).collect();
                                    let seed = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.subsec_nanos() as usize)
                                        .unwrap_or(1);
                                    for i in (1..idx.len()).rev() {
                                        let j = (seed.wrapping_mul(i + 7).wrapping_add(i * 31))
                                            % (i + 1);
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
                        ui.add_space(8.0);
                        // ---- 拼图导出设置（参考相框输出模块）----
                        group(ui, p, "导出设置", |ui| {
                            ui.label(egui::RichText::new("导出格式").size(9.5).color(p.mute));
                            ui.horizontal(|ui| {
                                for (v, label) in [("jpg", "JPG"), ("png", "PNG")] {
                                    let sel = self.collage.out_format == v;
                                    if chip_btn(ui, p, label, sel, 10.0, egui::vec2(52.0, 22.0)).clicked() {
                                        self.collage.out_format = v.to_string();
                                    }
                                }
                            });
                            if self.collage.out_format == "jpg" {
                                ui.add_space(3.0);
                                let mut q = self.collage.quality as f32;
                                if ui_slim_slider_fine(ui, p, "画质", &mut q, 60.0..=100.0, 95.0, 0, "", false).changed() {
                                    self.collage.quality = q.round().clamp(60.0, 100.0) as u8;
                                }
                            }
                            ui.add_space(3.0);
                            ui.label(egui::RichText::new("最长边分辨率").size(9.5).color(p.mute));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                for (v, label) in [(4096u32, "4096"), (2560, "2560"), (1920, "1920"), (1280, "1280")] {
                                    let sel = self.collage.max_side == v;
                                    if chip_btn(ui, p, label, sel, 9.5, egui::vec2(48.0, 22.0)).clicked() {
                                        self.collage.max_side = v;
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("画布提示：拖照片调构图 · Ctrl+滚轮缩放 · 拖缝隙改比例 · 拖文字/贴纸移动")
                                .size(9.0)
                                .color(p.mute),
                        );
                        }
                    });

                // ---- 底部固定导出栏（切换标签或滚动始终可见）----
                ui.add_space(6.0);
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("导出拼图").size(12.0).strong().color(ON_ACCENT))
                            .fill(ACCENT)
                            .corner_radius(12.0)
                            .min_size(egui::vec2(ui.available_width().max(120.0), 36.0)),
                    )
                    .clicked()
                {
                    self.do_export_collage(ctx);
                }
            });
    }
}

// ---------------------------------------------------------------- 画布（直接操纵）

impl App {
    pub fn ui_canvas_collage(&mut self, ctx: &egui::Context, p: Pal) {
        let font_pairs: Vec<(String, String)> = self
            .fonts
            .iter()
            .map(|f| (f.name.clone(), f.bold.clone()))
            .collect();
        let fallback_font = self
            .ctx_render
            .bold
            .clone()
            .or_else(|| self.ctx_render.reg.clone());

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                let bottom_bar_h = 56.0;
                let area = egui::vec2(
                    ui.available_width(),
                    (ui.available_height() - bottom_bar_h).max(120.0),
                );
                let is_dragging_any = ctx.input(|i| i.pointer.primary_down());
                let preview_limit = if is_dragging_any {
                    self.collage_drag_preview.max(480)
                } else {
                    self.preview_max_side.max(720)
                };

                if is_dragging_any {
                    if self.collage.dirty || self.collage.tex.is_none() {
                        if self.collage.last_drag_rebuild.elapsed().as_millis() >= 25
                            || self.collage.tex.is_none()
                        {
                            let files = self.collage.files.clone();
                            self.collage.rebuild(
                                ctx,
                                &files,
                                &font_pairs,
                                fallback_font.clone(),
                                preview_limit,
                            );
                            self.collage.last_drag_rebuild = std::time::Instant::now();
                            self.collage.need_hi_res = true;
                        } else {
                            ctx.request_repaint();
                        }
                    }
                } else if self.collage.dirty || self.collage.need_hi_res || self.collage.tex.is_none() {
                    let files = self.collage.files.clone();
                    self.collage.rebuild(
                        ctx,
                        &files,
                        &font_pairs,
                        fallback_font.clone(),
                        preview_limit,
                    );
                    self.collage.need_hi_res = false;
                }

                let (rect, canvas_resp) =
                    ui.allocate_exact_size(area, egui::Sense::click_and_drag());
                let painter = ui.painter().clone();
                painter.rect_filled(rect, egui::CornerRadius::ZERO, p.bg);

                if self.collage.files.is_empty() && self.collage.cfg.text_layers.is_empty() {
                    // 空状态引导卡片
                    let box_rect =
                        egui::Rect::from_center_size(rect.center(), egui::vec2(340.0, 150.0));
                    painter.rect_filled(box_rect, 14.0, p.surface);
                    painter.rect_stroke(
                        box_rect,
                        14.0,
                        egui::Stroke::new(1.0_f32, p.border),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        box_rect.center() - egui::vec2(0.0, 14.0),
                        egui::Align2::CENTER_CENTER,
                        "把多张照片直接拖进窗口，或点击右上角「打开文件夹」",
                        egui::FontId::proportional(11.5),
                        p.dim,
                    );
                    painter.text(
                        box_rect.center() + egui::vec2(0.0, 14.0),
                        egui::Align2::CENTER_CENTER,
                        "支持自由拖拽构图 · 拖动缝隙调比例 · 花字风格花字",
                        egui::FontId::proportional(10.0),
                        p.mute,
                    );
                } else if let Some(t) = self.collage.tex.as_ref() {
                    let size = t.size_vec2();
                    let k = ((area.x - 24.0) / size.x)
                        .min((area.y - 24.0) / size.y)
                        .min(1.0)
                        .max(0.1);
                    let draw = egui::Rect::from_center_size(rect.center(), size * k);

                    // 柔和多层暗房投影，让拼图浮起在画布上
                    for (expand, dy, alpha) in [(10.0, 8.0, 26u8), (4.0, 4.0, 42u8)] {
                        painter.rect_filled(
                            draw.expand(expand).translate(egui::vec2(0.0, dy)),
                            6.0,
                            egui::Color32::from_black_alpha(if self.dark { alpha } else { alpha / 3 }),
                        );
                    }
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

                    // ---------------- 画布直接操纵（按住 Space 隐藏所有辅助框纯净预览） ----------------
                    let clean_preview = self.show_raw;
                    let hover_pos = ctx.input(|i| i.pointer.hover_pos());
                    let layout_cur = self.collage.layout();

                    // 1) 若当前选中了文字图层，绘制包围盒与缩放/旋转/删除控制点
                    let mut consumed_by_text_handle = false;
                    if !clean_preview {
                        if let Some(sel_tid) = self.collage.selected_text {
                            if let Some(hb) = self
                                .collage
                                .hit_boxes
                                .iter()
                                .find(|h| h.id == sel_tid)
                                .copied()
                            {
                                let t_rect = egui::Rect::from_center_size(
                                    egui::pos2(
                                        draw.left() + hb.cx * draw.width(),
                                        draw.top() + hb.cy * draw.height(),
                                    ),
                                    egui::vec2(
                                        (hb.w * draw.width()).max(26.0),
                                        (hb.h * draw.height()).max(22.0),
                                    ),
                                )
                                .expand(4.0);
                                painter.rect_stroke(
                                    t_rect,
                                    4.0,
                                    egui::Stroke::new(1.5_f32, ACCENT),
                                    egui::StrokeKind::Outside,
                                );

                                // 右上角删除小叉
                                let del_pos = egui::pos2(t_rect.right(), t_rect.top());
                                let del_r = egui::Rect::from_center_size(del_pos, egui::vec2(18.0, 18.0));
                                let del_resp = ui.interact(
                                    del_r,
                                    ui.id().with(("txt_del", sel_tid)),
                                    egui::Sense::click(),
                                );
                                painter.circle_filled(del_pos, 8.5, crate::theme::RED);
                                painter.text(
                                    del_pos,
                                    egui::Align2::CENTER_CENTER,
                                    "×",
                                    egui::FontId::proportional(11.0),
                                    egui::Color32::WHITE,
                                );
                                if del_resp.clicked() {
                                    self.collage.delete_selected_text();
                                    consumed_by_text_handle = true;
                                }

                                // 右下角缩放圆点
                                let scale_pos = egui::pos2(t_rect.right(), t_rect.bottom());
                                let scale_r = egui::Rect::from_center_size(scale_pos, egui::vec2(18.0, 18.0));
                                let scale_resp = ui.interact(
                                    scale_r,
                                    ui.id().with(("txt_scale", sel_tid)),
                                    egui::Sense::drag(),
                                );
                                painter.circle_filled(scale_pos, 6.0, egui::Color32::WHITE);
                                painter.circle_stroke(
                                    scale_pos,
                                    6.0,
                                    egui::Stroke::new(1.5_f32, ACCENT),
                                );
                                if scale_resp.hovered() || scale_resp.dragged() {
                                    ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                                }
                                if scale_resp.drag_started() {
                                    self.collage.begin_tx();
                                }
                                if scale_resp.dragged() {
                                    let d = scale_resp.drag_delta();
                                    if let Some(layer) = self
                                        .collage
                                        .cfg
                                        .text_layers
                                        .iter_mut()
                                        .find(|t| t.id == sel_tid)
                                    {
                                        layer.font_size = (layer.font_size
                                            + (d.x + d.y) / draw.width().max(100.0) * 0.45)
                                            .clamp(0.018, 0.24);
                                        self.collage.dirty = true;
                                    } else if let Some(st) = self
                                        .collage
                                        .cfg
                                        .sticker_layers
                                        .iter_mut()
                                        .find(|t| t.id == sel_tid)
                                    {
                                        st.size = (st.size
                                            + (d.x + d.y) / draw.width().max(100.0) * 0.8)
                                            .clamp(0.04, 0.55);
                                        self.collage.dirty = true;
                                    }
                                    consumed_by_text_handle = true;
                                }
                                if scale_resp.drag_stopped() {
                                    self.collage.commit_tx();
                                    self.collage.dirty = true;
                                }

                                // 顶部旋转圆点
                                let rot_pos = egui::pos2(t_rect.center().x, t_rect.top() - 18.0);
                                painter.line_segment(
                                    [egui::pos2(t_rect.center().x, t_rect.top()), rot_pos],
                                    egui::Stroke::new(1.2_f32, ACCENT),
                                );
                                let rot_r = egui::Rect::from_center_size(rot_pos, egui::vec2(18.0, 18.0));
                                let rot_resp = ui.interact(
                                    rot_r,
                                    ui.id().with(("txt_rot", sel_tid)),
                                    egui::Sense::drag(),
                                );
                                painter.circle_filled(rot_pos, 6.0, egui::Color32::WHITE);
                                painter.circle_stroke(
                                    rot_pos,
                                    6.0,
                                    egui::Stroke::new(1.5_f32, ACCENT),
                                );
                                if rot_resp.drag_started() {
                                    self.collage.begin_tx();
                                }
                                if rot_resp.dragged() {
                                    if let Some(ptr) = rot_resp.interact_pointer_pos() {
                                        let v = ptr - t_rect.center();
                                        let mut deg = v.y.atan2(v.x).to_degrees() + 90.0;
                                        if deg > 180.0 {
                                            deg -= 360.0;
                                        }
                                        for snap in [-90.0f32, -45.0, 0.0, 45.0, 90.0] {
                                            if (deg - snap).abs() < 3.0 {
                                                deg = snap;
                                            }
                                        }
                                        if let Some(layer) = self
                                            .collage
                                            .cfg
                                            .text_layers
                                            .iter_mut()
                                            .find(|t| t.id == sel_tid)
                                        {
                                            layer.rotation_deg = deg.clamp(-180.0, 180.0);
                                            self.collage.dirty = true;
                                        } else if let Some(st) = self
                                            .collage
                                            .cfg
                                            .sticker_layers
                                            .iter_mut()
                                            .find(|t| t.id == sel_tid)
                                        {
                                            st.rotation_deg = deg.clamp(-180.0, 180.0);
                                            self.collage.dirty = true;
                                        }
                                    }
                                    consumed_by_text_handle = true;
                                }
                                if rot_resp.drag_stopped() {
                                    self.collage.commit_tx();
                                    self.collage.dirty = true;
                                }
                            }
                        }
                    }

                    // 2) 文字命中 / 缝隙拖动 / 格子内拖拽构图
                    if !consumed_by_text_handle && !clean_preview {
                        let ptr_in_draw = hover_pos.filter(|q| draw.contains(*q));
                        let hit_text_id = ptr_in_draw.and_then(|q| {
                            let nx = (q.x - draw.left()) / draw.width().max(1.0);
                            let ny = (q.y - draw.top()) / draw.height().max(1.0);
                            self.collage.hit_boxes.iter().rev().find_map(|h| {
                                let hw = (h.w * 0.5).max(0.03);
                                let hh = (h.h * 0.5).max(0.025);
                                if (nx - h.cx).abs() <= hw && (ny - h.cy).abs() <= hh {
                                    Some(h.id)
                                } else {
                                    None
                                }
                            })
                        });

                        // 高亮悬停缝隙
                        let hover_gutter = if hit_text_id.is_none() && self.collage.gutter_drag.is_none() {
                            ptr_in_draw.and_then(|q| {
                                detect_gutter(q, draw, &self.collage.cfg, &self.collage.custom_slots)
                            })
                        } else {
                            None
                        };
                        if let Some((vert, edge)) = hover_gutter {
                            ctx.set_cursor_icon(if vert {
                                egui::CursorIcon::ResizeHorizontal
                            } else {
                                egui::CursorIcon::ResizeVertical
                            });
                            let short = draw.width().min(draw.height());
                            let pad = short * self.collage.cfg.outer_pad.clamp(0.0, 12.0) / 100.0;
                            let iw = (draw.width() - pad * 2.0).max(1.0);
                            let ih = (draw.height() - pad * 2.0).max(1.0);
                            let seg = if vert {
                                let x = draw.left() + pad + edge * iw;
                                [egui::pos2(x, draw.top() + pad), egui::pos2(x, draw.bottom() - pad)]
                            } else {
                                let y = draw.top() + pad + edge * ih;
                                [egui::pos2(draw.left() + pad, y), egui::pos2(draw.right() - pad, y)]
                            };
                            painter.line_segment(seg, egui::Stroke::new(2.0_f32, ACCENT));
                        } else if hit_text_id.is_some() {
                            ctx.set_cursor_icon(egui::CursorIcon::Move);
                        }

                        // 点击选中（文字优先，其次格子/互换）
                        if canvas_resp.clicked() {
                            if let Some(tid) = hit_text_id {
                                self.collage.selected_text = Some(tid);
                            } else if let Some(q) = ptr_in_draw {
                                self.collage.selected_text = None;
                                if !self.collage.cfg.aspect.is_long() {
                                    for (i, s) in layout_cur.slots.iter().enumerate() {
                                        let sr = slot_screen_rect(draw, &self.collage.cfg, s);
                                        if sr.contains(q) {
                                            if let Some(src) = self.collage.swap_from.take() {
                                                self.collage.swap_slots(src, i);
                                            } else {
                                                self.collage.selected = i;
                                            }
                                            break;
                                        }
                                    }
                                }
                            } else {
                                self.collage.selected_text = None;
                                self.collage.swap_from = None;
                            }
                        }

                        // 双击：文字 → 立即聚焦编辑；格子 → 重置取景
                        if canvas_resp.double_clicked() {
                            if let Some(tid) = hit_text_id {
                                self.collage.selected_text = Some(tid);
                                self.collage.focus_text_edit = true;
                                self.collage.right_tab = 1;
                            } else if let Some(q) = ptr_in_draw {
                                if !self.collage.cfg.aspect.is_long() {
                                    for (i, s) in layout_cur.slots.iter().enumerate() {
                                        let sr = slot_screen_rect(draw, &self.collage.cfg, s);
                                        if sr.contains(q) {
                                            if self.collage.slots.get(i).and_then(|sl| sl.photo_idx).is_some() {
                                                self.collage.push_undo();
                                                self.collage.slots[i].reset_view();
                                                self.collage.dirty = true;
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                        }

                        // 拖动开始：判断是拖文字、拖缝隙还是拖格内构图
                        if canvas_resp.drag_started() {
                            self.collage.begin_tx();
                            if let Some(tid) = hit_text_id {
                                self.collage.selected_text = Some(tid);
                                self.collage.gutter_drag = None;
                            } else if let Some((vert, edge)) = hover_gutter {
                                self.collage.selected_text = None;
                                self.collage.gutter_drag = Some(GutterDrag {
                                    vertical: vert,
                                    cur_pos: edge,
                                });
                            } else if let Some(q) = ptr_in_draw {
                                self.collage.selected_text = None;
                                self.collage.gutter_drag = None;
                                if !self.collage.cfg.aspect.is_long() {
                                    for (i, s) in layout_cur.slots.iter().enumerate() {
                                        if slot_screen_rect(draw, &self.collage.cfg, s).contains(q) {
                                            self.collage.selected = i;
                                            break;
                                        }
                                    }
                                }
                            }
                        }

                        // 拖动进行中
                        if canvas_resp.dragged() {
                            let delta = canvas_resp.drag_delta();
                            if let Some(mut gd) = self.collage.gutter_drag {
                                let short = draw.width().min(draw.height());
                                let pad = short * self.collage.cfg.outer_pad.clamp(0.0, 12.0) / 100.0;
                                let iw = (draw.width() - pad * 2.0).max(1.0);
                                let ih = (draw.height() - pad * 2.0).max(1.0);
                                if let Some(q) = canvas_resp.interact_pointer_pos() {
                                    let target = if gd.vertical {
                                        (q.x - draw.left() - pad) / iw
                                    } else {
                                        (q.y - draw.top() - pad) / ih
                                    };
                                    let next = apply_gutter_move(
                                        &mut self.collage.custom_slots,
                                        gd.vertical,
                                        gd.cur_pos,
                                        target,
                                    );
                                    gd.cur_pos = next;
                                    self.collage.gutter_drag = Some(gd);
                                    self.collage.dirty = true;
                                }
                            } else if let Some(sel_tid) = self.collage.selected_text {
                                if let Some(layer) = self
                                    .collage
                                    .cfg
                                    .text_layers
                                    .iter_mut()
                                    .find(|t| t.id == sel_tid)
                                {
                                    let mut nx = (layer.x + delta.x / draw.width().max(1.0))
                                        .clamp(0.03, 0.97);
                                    let mut ny = (layer.y + delta.y / draw.height().max(1.0))
                                        .clamp(0.03, 0.97);
                                    self.collage.snap_x = None;
                                    self.collage.snap_y = None;
                                    for sx in [0.08f32, 0.5, 0.92] {
                                        if (nx - sx).abs() < 0.012 {
                                            nx = sx;
                                            self.collage.snap_x = Some(sx);
                                        }
                                    }
                                    for sy in [0.08f32, 0.5, 0.92] {
                                        if (ny - sy).abs() < 0.012 {
                                            ny = sy;
                                            self.collage.snap_y = Some(sy);
                                        }
                                    }
                                    layer.x = nx;
                                    layer.y = ny;
                                    self.collage.dirty = true;
                                } else if let Some(st) = self
                                    .collage
                                    .cfg
                                    .sticker_layers
                                    .iter_mut()
                                    .find(|t| t.id == sel_tid)
                                {
                                    st.x = (st.x + delta.x / draw.width().max(1.0)).clamp(0.03, 0.97);
                                    st.y = (st.y + delta.y / draw.height().max(1.0)).clamp(0.03, 0.97);
                                    self.collage.dirty = true;
                                }
                            } else if !self.collage.cfg.aspect.is_long() {
                                let i = self.collage.selected;
                                if let Some(slot) = self.collage.slots.get_mut(i) {
                                    if slot.photo_idx.is_some() {
                                        ctx.set_cursor_icon(egui::CursorIcon::Grab);
                                        let sens = 2.6 / draw.width().min(draw.height()).max(100.0);
                                        slot.pan.0 = (slot.pan.0 - delta.x * sens).clamp(-1.0, 1.0);
                                        slot.pan.1 = (slot.pan.1 - delta.y * sens).clamp(-1.0, 1.0);
                                        self.collage.dirty = true;
                                    }
                                }
                            }
                        }

                        if canvas_resp.drag_stopped() {
                            self.collage.gutter_drag = None;
                            self.collage.snap_x = None;
                            self.collage.snap_y = None;
                            self.collage.commit_tx();
                            self.collage.dirty = true;
                        }

                        // Ctrl + 滚轮缩放悬停格
                        let (ctrl_down, scroll_y) = ctx.input(|i| {
                            (i.modifiers.ctrl || i.modifiers.command, i.smooth_scroll_delta.y)
                        });
                        if ctrl_down && scroll_y.abs() > 0.5 && !self.collage.cfg.aspect.is_long() {
                            if let Some(q) = ptr_in_draw {
                                for (i, s) in layout_cur.slots.iter().enumerate() {
                                    if slot_screen_rect(draw, &self.collage.cfg, s).contains(q) {
                                        if let Some(slot) = self.collage.slots.get_mut(i) {
                                            if slot.photo_idx.is_some() {
                                                slot.zoom = (slot.zoom + scroll_y * 0.004)
                                                    .clamp(1.0, 4.0);
                                                self.collage.selected = i;
                                                self.collage.dirty = true;
                                            }
                                        }
                                        break;
                                    }
                                }
                            }
                        }

                        // 绘制吸附参考线
                        if let Some(sx) = self.collage.snap_x {
                            let x = draw.left() + sx * draw.width();
                            painter.line_segment(
                                [egui::pos2(x, draw.top()), egui::pos2(x, draw.bottom())],
                                egui::Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.85)),
                            );
                        }
                        if let Some(sy) = self.collage.snap_y {
                            let y = draw.top() + sy * draw.height();
                            painter.line_segment(
                                [egui::pos2(draw.left(), y), egui::pos2(draw.right(), y)],
                                egui::Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.85)),
                            );
                        }

                        // 格子悬浮微工具条（旋转 / 互换 / 清空）与互换高亮框
                        if !self.collage.cfg.aspect.is_long() && self.collage.selected_text.is_none() {
                            for (i, s) in layout_cur.slots.iter().enumerate() {
                                let sr = slot_screen_rect(draw, &self.collage.cfg, s);
                                if self.collage.swap_from == Some(i) {
                                    painter.rect_stroke(
                                        sr,
                                        4.0,
                                        egui::Stroke::new(2.0_f32, ACCENT),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                let has_pic = self
                                    .collage
                                    .slots
                                    .get(i)
                                    .and_then(|sl| sl.photo_idx)
                                    .is_some();
                                let hovered_slot =
                                    has_pic && ptr_in_draw.map(|q| sr.contains(q)).unwrap_or(false);
                                if hovered_slot && sr.width() > 86.0 && sr.height() > 44.0 {
                                    let bar = egui::Rect::from_min_size(
                                        egui::pos2(sr.right() - 78.0, sr.top() + 6.0),
                                        egui::vec2(72.0, 22.0),
                                    );
                                    painter.rect_filled(
                                        bar,
                                        11.0,
                                        egui::Color32::from_black_alpha(165),
                                    );
                                    let mut tb = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(bar)
                                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                    );
                                    tb.spacing_mut().item_spacing.x = 2.0;
                                    tb.add_space(4.0);
                                    if tb
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("转")
                                                    .size(9.5)
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(20.0, 18.0)),
                                        )
                                        .on_hover_text("顺时针旋转 90°")
                                        .clicked()
                                    {
                                        self.collage.rotate_slot(i);
                                    }
                                    if tb
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("换")
                                                    .size(9.5)
                                                    .color(if self.collage.swap_from == Some(i) {
                                                        ACCENT
                                                    } else {
                                                        egui::Color32::WHITE
                                                    }),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(20.0, 18.0)),
                                        )
                                        .on_hover_text("点击后，再点另一格即可互换位置")
                                        .clicked()
                                    {
                                        self.collage.swap_from = if self.collage.swap_from == Some(i)
                                        {
                                            None
                                        } else {
                                            Some(i)
                                        };
                                    }
                                    if tb
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("×")
                                                    .size(11.0)
                                                    .color(crate::theme::RED),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(20.0, 18.0)),
                                        )
                                        .on_hover_text("清空此格")
                                        .clicked()
                                    {
                                        self.collage.clear_slot(i);
                                    }
                                }
                            }
                        }
                    }
                }

                // ---- 画布底部悬浮快捷胶囊（+ 添加文字 / 撤销 / 重做 / 沉浸模式）----
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let lay = self.collage.layout();
                    let (ow, oh) = self.collage.out_size;
                    let txt = format!(
                        "拼图 · {} · {}/{} 格 · {} 层文字 · 预览 {}×{}",
                        lay.name,
                        self.collage.filled(),
                        self.collage.slots.len(),
                        self.collage.cfg.text_layers.len(),
                        ow,
                        oh
                    );
                    ui.label(egui::RichText::new(txt).size(9.5).color(p.mute));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let imm_lbl = if self.immersive { "退出沉浸".to_string() } else { format!("沉浸({})", self.shortcuts.immersive.display()) };
                        if chip_btn(ui, p, &imm_lbl, self.immersive, 9.5, egui::vec2(66.0, 22.0))
                            .clicked()
                        {
                            self.immersive = !self.immersive;
                        }
                        if ui
                            .add_enabled(
                                self.collage.can_redo(),
                                egui::Button::new(egui::RichText::new("重做").size(9.5).color(p.dim))
                                    .fill(p.card)
                                    .corner_radius(11.0)
                                    .min_size(egui::vec2(44.0, 22.0)),
                            )
                            .on_hover_text(self.shortcuts.redo.display())
                            .clicked()
                        {
                            self.collage.redo();
                        }
                        if ui
                            .add_enabled(
                                self.collage.can_undo(),
                                egui::Button::new(egui::RichText::new("撤销").size(9.5).color(p.dim))
                                    .fill(p.card)
                                    .corner_radius(11.0)
                                    .min_size(egui::vec2(44.0, 22.0)),
                            )
                            .on_hover_text(self.shortcuts.undo.display())
                            .clicked()
                        {
                            self.collage.undo();
                        }
                        if !self.files.is_empty() {
                            if chip_btn(ui, p, "同步相框图", false, 9.5, egui::vec2(72.0, 22.0))
                                .on_hover_text("将相框工作台当前照片列表复制到拼图工作台（两个工作台默认独立）")
                                .clicked()
                            {
                                let copied = self.files.clone();
                                let n = copied.len();
                                self.collage.set_files(copied);
                                self.show_toast(format!("已同步 {} 张照片到拼图工作台", n));
                            }
                        }

                        if chip_btn(ui, p, "发往修图", false, 9.5, egui::vec2(64.0, 22.0))
                            .on_hover_text("将当前拼图成品送入修图工作台继续调色或裁剪")
                            .clicked()
                        {
                            self.send_collage_to_develop();
                        }
                        if chip_btn(ui, p, "+ 加字", true, 9.5, egui::vec2(56.0, 22.0))
                            .on_hover_text("在拼图上添加一个自由文字图层")
                            .clicked()
                        {
                            self.collage.add_text_layer(Some(0));
                            self.collage.right_tab = 1;
                        }
                        if self.collage.swap_from.is_some() {
                            if chip_btn(ui, p, "取消互换", false, 9.5, egui::vec2(62.0, 22.0))
                                .clicked()
                            {
                                self.collage.swap_from = None;
                            }
                        }
                    });
                });
            });
    }

    /// 拼图模式底部胶片条：点一下 = 填入下一个空位；已入格的照片右上角标序号
    pub fn ui_bottom_collage(&mut self, ctx: &egui::Context, p: Pal) {
        if self.collage.files.is_empty() || self.immersive {
            return;
        }
        self.collage.ensure_film(ctx);
        egui::TopBottomPanel::bottom("collage_film")
            .exact_height(92.0)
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
                            for i in 0..self.collage.files.len() {
                                let size = egui::vec2(92.0, 70.0);
                                let (r, resp) =
                                    ui.allocate_exact_size(size, egui::Sense::click());
                                let painter = ui.painter().clone();
                                painter.rect_filled(r, 7.0, p.card);
                                if let Some(t) = self.collage.film.get(&i) {
                                    crate::util::draw_thumb_contain(&painter, t, r.shrink(2.0));
                                }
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
                                        7.0,
                                        egui::Stroke::new(1.5_f32, ACCENT),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if resp.clicked() {
                                    self.collage.push_undo();
                                    if !self.collage.put_in_empty(i) {
                                        self.show_toast("格子已满，先清空一格或换更多格版式");
                                    }
                                }
                            }
                        });
                    });
            });
    }
}


/// `.gsc` 拼图工程文件（Gleam Studio Collage）：完整保存版式、照片路径、裁切缩放、自由文字与贴纸
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CollageProject {
    #[serde(default = "def_gsc_ver")]
    pub version: u32,
    #[serde(default)]
    pub files: Vec<String>,
    pub layout_id: String,
    #[serde(default)]
    pub custom_slots: Vec<SlotRect>,
    #[serde(default)]
    pub slots: Vec<CollageSlotState>,
    #[serde(default)]
    pub cfg: CollageConfig,
    #[serde(default = "def_gsc_fmt")]
    pub out_format: String,
    #[serde(default = "def_gsc_q")]
    pub quality: u8,
    #[serde(default = "def_gsc_side")]
    pub max_side: u32,
}

fn def_gsc_ver() -> u32 { 1 }
fn def_gsc_fmt() -> String { "jpg".to_string() }
fn def_gsc_q() -> u8 { 95 }
fn def_gsc_side() -> u32 { 4096 }

impl App {
    /// 保存当前拼图为 `.gsc` 工程文件（原子写入，支持下次原样继续编辑）
    pub fn save_collage_project(&mut self) {
        let Some(dst) = rfd::FileDialog::new()
            .set_title("保存拼图工程")
            .add_filter("拾光室拼图工程 (.gsc)", &["gsc"])
            .set_file_name("拼图工程.gsc")
            .save_file()
        else {
            return;
        };
        let proj = CollageProject {
            version: 1,
            files: self
                .collage
                .files
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
            layout_id: self.collage.layout_id.clone(),
            custom_slots: self.collage.custom_slots.clone(),
            slots: self.collage.slots.clone(),
            cfg: self.collage.cfg.clone(),
            out_format: self.collage.out_format.clone(),
            quality: self.collage.quality,
            max_side: self.collage.max_side,
        };
        let Ok(txt) = serde_json::to_string_pretty(&proj) else {
            self.show_toast("序列化拼图工程失败");
            return;
        };
        let tmp = dst.with_extension("gsc.tmp");
        if let Err(e) = std::fs::write(&tmp, txt.as_bytes()) {
            self.show_toast(format!("保存工程失败：{}", e));
            return;
        }
        let _ = std::fs::remove_file(&dst);
        match std::fs::rename(&tmp, &dst) {
            Ok(_) => {
                let name = dst.file_name().unwrap_or_default().to_string_lossy().to_string();
                self.show_toast(format!("已保存拼图工程 · {}", name));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                self.show_toast(format!("保存工程失败：{}", e));
            }
        }
    }

    /// 打开 `.gsc` 拼图工程选择对话框
    pub fn open_collage_project_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("打开拼图工程")
            .add_filter("拾光室拼图工程 (.gsc)", &["gsc"])
            .pick_file()
        {
            self.load_collage_project(&p);
        }
    }

    /// 从 `.gsc` 文件恢复拼图工作台（支持对话框打开或直接拖入窗口）
    pub fn load_collage_project(&mut self, path: &std::path::Path) {
        let Ok(txt) = std::fs::read_to_string(path) else {
            self.show_toast("无法读取拼图工程文件");
            return;
        };
        let Ok(proj) = serde_json::from_str::<CollageProject>(&txt) else {
            self.show_toast("拼图工程文件格式无效或已损坏");
            return;
        };
        let files: Vec<PathBuf> = proj.files.iter().map(PathBuf::from).collect();
        let missing = files.iter().filter(|p| !p.exists()).count();
        self.collage.set_files(files);
        self.collage.layout_id = proj.layout_id;
        if !proj.custom_slots.is_empty() {
            self.collage.custom_slots = proj.custom_slots;
        }
        if !proj.slots.is_empty() {
            self.collage.slots = proj.slots;
        }
        self.collage.cfg = proj.cfg;
        self.collage.out_format = proj.out_format;
        self.collage.quality = proj.quality.clamp(60, 100);
        self.collage.max_side = proj.max_side.max(1280);
        self.collage.selected = 0;
        self.collage.selected_text = None;
        self.collage.swap_from = None;
        let max_tid = self
            .collage
            .cfg
            .text_layers
            .iter()
            .map(|l| l.id)
            .chain(self.collage.cfg.sticker_layers.iter().map(|s| s.id))
            .max()
            .unwrap_or(0);
        self.collage.next_text_id = max_tid + 1;
        self.collage.dirty = true;
        self.mode = WorkspaceMode::Collage;

        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if missing > 0 {
            self.show_toast(format!("已打开工程 {}（注意：{} 张原图路径缺失）", name, missing));
        } else {
            self.show_toast(format!("已恢复拼图工程 · {}", name));
        }
    }
}

// ---------------------------------------------------------------- 导出与发往相框

impl App {
    /// 预加载拼图文字图层所需的字体映射（供后台导出线程与发往相框复用）
    fn collect_collage_fonts(&self) -> HashMap<Option<String>, FontArc> {
        let mut map = HashMap::new();
        let fallback = self
            .ctx_render
            .bold
            .clone()
            .or_else(|| self.ctx_render.reg.clone());
        for layer in &self.collage.cfg.text_layers {
            if map.contains_key(&layer.font_name) {
                continue;
            }
            let f = layer
                .font_name
                .as_deref()
                .and_then(|n| self.fonts.iter().find(|fo| fo.name == n))
                .and_then(|fo| render::load_font(&fo.bold))
                .or_else(|| fallback.clone())
                .or_else(|| self.fonts.first().and_then(|fo| render::load_font(&fo.bold)));
            if let Some(font) = f {
                map.insert(layer.font_name.clone(), font);
            }
        }
        map
    }

    /// 弱耦合联动：把当前拼图（含文字与贴纸）渲染为临时图并直接送入「修图」工作台
    pub fn send_collage_to_develop(&mut self) {
        if self.collage.filled() == 0 && self.collage.cfg.text_layers.is_empty() && self.collage.cfg.sticker_layers.is_empty() {
            self.show_toast("拼图还是空的，先放几张照片吧");
            return;
        }
        let layout = self.collage.layout();
        let cfg = self.collage.cfg.clone();
        let slots = self.collage.slots.clone();
        let font_map = self.collect_collage_fonts();
        let paths: Vec<Option<PathBuf>> = slots
            .iter()
            .map(|s| s.photo_idx.and_then(|i| self.collage.files.get(i).cloned()))
            .collect();
        let imgs: Vec<Option<DynamicImage>> = paths.iter().map(|p| p.as_ref().and_then(load_oriented)).collect();
        let refs: Vec<Option<&DynamicImage>> = imgs.iter().map(|o| o.as_ref()).collect();
        let target = if cfg.aspect.is_long() { 1800 } else { 2400 };
        let (out_img, _) = collage::render_collage_full(
            &layout, &cfg, &slots, &refs, target,
            &|name| font_map.get(&name.map(|s| s.to_string())).cloned(),
        );
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tmp = crate::util::cache_dir().join(format!("yk_col_dev_{}.png", ts));
        if out_img.save(&tmp).is_ok() {
            let mut list = self.develop.files.clone();
            list.push(tmp);
            let last_idx = list.len() - 1;
            self.develop.set_files(list);
            self.develop.select_idx(last_idx);
            self.mode = WorkspaceMode::Develop;
            self.show_toast("已将拼图成品送入修图工作台");
        } else {
            self.show_toast("生成临时拼图失败");
        }
    }

    /// 弱耦合联动：把当前拼图（含文字与贴纸）渲染为临时图并直接送入「相框」工作台
    pub fn send_collage_to_frame(&mut self) {
        if self.collage.filled() == 0 && self.collage.cfg.text_layers.is_empty() {
            self.show_toast("拼图还是空的，先放几张照片或文字吧");
            return;
        }
        let layout = self.collage.layout();
        let cfg = self.collage.cfg.clone();
        let slots = self.collage.slots.clone();
        let font_map = self.collect_collage_fonts();
        let paths: Vec<Option<PathBuf>> = slots
            .iter()
            .map(|s| s.photo_idx.and_then(|i| self.collage.files.get(i).cloned()))
            .collect();
        let imgs: Vec<Option<DynamicImage>> = paths
            .iter()
            .map(|p| p.as_ref().and_then(load_oriented))
            .collect();
        let refs: Vec<Option<&DynamicImage>> = imgs.iter().map(|o| o.as_ref()).collect();
        let target = if cfg.aspect.is_long() { 1800 } else { 2400 };
        let (out_img, _) = collage::render_collage_full(
            &layout,
            &cfg,
            &slots,
            &refs,
            target,
            &|name| font_map.get(&name.map(|s| s.to_string())).cloned(),
        );
        let tmp = crate::util::cache_dir().join("gleam_collage_to_frame.png");
        if out_img.save(&tmp).is_ok() {
            if let Some(pos) = self.files.iter().position(|p| p == &tmp) {
                self.file_idx = pos;
            } else {
                self.files.push(tmp);
                self.file_idx = self.files.len() - 1;
            }
            self.reset_caches();
            self.mode = WorkspaceMode::Frame;
            self.dirty = true;
            self.show_toast("已将拼图送入相框工作台，可直接套相机水印外框");
        } else {
            self.show_toast("生成临时拼图失败");
        }
    }

    /// 拼图导出：防重复启动锁 + 默认导出目录 + 原子防重名写入 + 编码错误检查
    pub fn do_export_collage(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if self.collage.export_running.load(Ordering::Relaxed) {
            self.show_toast("拼图正在后台导出中，请稍候…");
            return;
        }
        if self.collage.files.is_empty() && self.collage.cfg.text_layers.is_empty() && self.collage.cfg.sticker_layers.is_empty() {
            self.show_toast("没有可导出的拼图内容");
            return;
        }
        if self.collage.filled() == 0 && self.collage.cfg.text_layers.is_empty() && self.collage.cfg.sticker_layers.is_empty() {
            self.show_toast("拼图还是空的");
            return;
        }
        let Some(dir) = self.pick_export_dir() else { return };
        let layout = self.collage.layout();
        let cfg = self.collage.cfg.clone();
        let slots = self.collage.slots.clone();
        let font_map = self.collect_collage_fonts();
        let paths: Vec<Option<PathBuf>> = slots
            .iter()
            .map(|s| s.photo_idx.and_then(|i| self.collage.files.get(i).cloned()))
            .collect();
        let out_fmt = self.collage.out_format.clone();
        let quality = self.collage.quality;
        let max_side = self.collage.max_side;
        let target = if cfg.aspect.is_long() {
            max_side.min(2560).max(1280)
        } else {
            max_side.max(1280)
        };
        let out = match reserve_unique_out(&dir, "拼图", &out_fmt) {
            Ok(p) => p,
            Err(e) => {
                self.show_toast(e);
                return;
            }
        };
        self.last_export_dir = Some(dir);

        // 色彩管理：检测各格 ICC 是否一致；一致则零转换直拼，混色域统一到目标色域
        let cs = gleam_core::icc::OutputColorSpace::from_key(&self.output_color_space);
        let icc_list: Vec<Option<Vec<u8>>> = paths
            .iter()
            .map(|p| p.as_deref().and_then(gleam_core::icc::read_icc_raw))
            .collect();
        let (need_cvt, collage_icc) = gleam_core::icc::unify_collage_images(&icc_list, cs);
        let goal = if cs == gleam_core::icc::OutputColorSpace::KeepOriginal {
            gleam_core::icc::OutputColorSpace::DisplayP3
        } else {
            cs
        };

        let running_flag = self.collage.export_running.clone();
        running_flag.store(true, Ordering::Relaxed);
        let slot_state = self.collage_status.clone();
        *slot_state.lock().unwrap() = "正在导出高清拼图…".to_string();
        self.show_toast("开始后台导出高清拼图…");
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            // 按目标格分辨率上限预缩原图，避免 9 张超大原图同时驻留内存造成峰值 OOM
            let per_slot_cap = target.min(2600);
            let imgs: Vec<Option<DynamicImage>> = paths
                .iter()
                .map(|p| {
                    p.as_ref().and_then(load_oriented).map(|im| {
                        if im.width().max(im.height()) > per_slot_cap {
                            im.resize(per_slot_cap, per_slot_cap, image::imageops::FilterType::Lanczos3)
                        } else {
                            im
                        }
                    })
                })
                .collect();
            let mut imgs = imgs;
            if need_cvt {
                for (i, o) in imgs.iter_mut().enumerate() {
                    if let Some(im) = o {
                        let rgb = im.to_rgb8();
                        let (c, _) = gleam_core::icc::convert_rgb8(
                            &rgb,
                            icc_list.get(i).and_then(|v| v.as_deref()),
                            goal,
                        );
                        *im = DynamicImage::ImageRgb8(c);
                    }
                }
            }
            let refs: Vec<Option<&DynamicImage>> = imgs.iter().map(|o| o.as_ref()).collect();
            let (out_img, _) = collage::render_collage_full(
                &layout,
                &cfg,
                &slots,
                &refs,
                target,
                &|name| font_map.get(&name.map(|s| s.to_string())).cloned(),
            );
            drop(imgs);
            let rgb: RgbImage = DynamicImage::ImageRgba8(out_img).to_rgb8();
            let mut buf: Vec<u8> = Vec::new();
            let enc_res: Result<(), String> = if out_fmt == "png" {
                use image::ImageEncoder;
                let enc = image::codecs::png::PngEncoder::new_with_quality(
                    &mut buf,
                    image::codecs::png::CompressionType::Default,
                    image::codecs::png::FilterType::Adaptive,
                );
                enc.write_image(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
                    .map_err(|e| format!("PNG 编码失败：{}", e))
            } else {
                use image::codecs::jpeg::JpegEncoder;
                let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
                enc.encode_image(&rgb).map_err(|e| format!("JPEG 编码失败：{}", e))
            };
            if let Some(ic) = &collage_icc {
                buf = gleam_core::icc::attach_icc_raw(buf, ic, &out_fmt);
            }
            let msg = match enc_res.and_then(|_| write_reserved_atomic(&out, &buf)) {
                Ok(_) => format!(
                    "已导出拼图 · {} ({}×{}, {}{})",
                    out.file_name().unwrap_or_default().to_string_lossy(),
                    rgb.width(),
                    rgb.height(),
                    out_fmt.to_uppercase(),
                    if out_fmt == "jpg" { format!(" Q{}", quality) } else { String::new() }
                ),
                Err(e) => format!("导出拼图失败：{}", e),
            };
            running_flag.store(false, Ordering::Relaxed);
            *slot_state.lock().unwrap() = msg;
            ctx2.request_repaint();
        });
    }
}

