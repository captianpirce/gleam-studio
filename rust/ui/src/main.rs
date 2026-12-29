//! 拾光室 · Rust GUI（egui）
#![windows_subsystem = "windows"]


use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
mod collage_ui;
mod develop_ui;
mod shortcuts;
mod theme;
mod util;

use collage_ui::{CollageState, WorkspaceMode};
use develop_ui::DevelopState;
use shortcuts::{ShortcutAction, ShortcutsConfig};

use image::RgbImage;
use gleam_core::{embed, exif_write, meta, render};

use theme::{
    chip_btn, collapsible_group, group, pal, pill, segmented_switch_3, settings_btn, theme_toggle_btn, ui_slim_slider_fine, win_btn, Pal, ACCENT, ON_ACCENT, BG, CARD, CARD_H, CARD_W, RED, SURFACE, THUMB_H,
    THUMB_W, TXT,
};
use util::*;


/// 持久化设置（exe 同目录 settings.json）
#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Settings {
    dark: bool,
    restore_mode: u8,
    edit_target: u8,
    font_name: String,
    show: [bool; 7],
    off_model: [f32; 2],
    off_param: [f32; 2],
    off_sub: [f32; 2],
    off_logo: [f32; 2],
    scale_model: f32,
    scale_param: f32,
    scale_sub: f32,
    scale_logo: f32,
    last_dir: String,
    /// 上次使用的模板 key（跨次启动恢复）
    #[serde(default)]
    tpl: String,
    /// 导出格式：jpg / png
    #[serde(default = "def_fmt")]
    out_format: String,
    /// JPEG 画质 60–100
    #[serde(default = "def_q")]
    quality: u8,
    /// 最长边上限，0 = 保持原始尺寸
    #[serde(default)]
    max_side: u32,
    /// 文字覆写（空串 = 用照片 EXIF）
    #[serde(default)]
    ov_model: String,
    #[serde(default)]
    ov_params: String,
    #[serde(default)]
    ov_artist: String,
    #[serde(default)]
    ov_gps: String,
    /// 锁定排版：锁定时左键拖动 = 平移画布，防误触把文字拖歪
    #[serde(default = "def_lock")]
    lock_layout: bool,
    /// 尺寸 / 配色 / 标识位置（跨次启动恢复；切模板时会被模板值覆盖）。
    /// 用 Option：旧 settings.json 没有这些字段时保持 None，不覆盖模板默认值。
    #[serde(default)]
    bar: Option<f32>,
    #[serde(default)]
    ratio: Option<f32>,
    #[serde(default)]
    radius: Option<f32>,
    #[serde(default)]
    color: Option<[u8; 3]>,
    #[serde(default)]
    logo_pos: Option<String>,
    #[serde(default)]
    brand: Option<String>,
    #[serde(default)]
    logo_style: Option<String>,
    #[serde(default = "def_schema_v")]
    schema_version: u32,
    /// 元数据保留策略：0=隐私剥离, 1=保留摄影参数去GPS, 2=完整保留（默认）
    #[serde(default = "def_exif_mode")]
    exif_mode: u8,
    /// 输出色彩空间：keep / p3 / srgb
    #[serde(default = "def_cs")]
    output_color_space: String,
    #[serde(default)]
    use_default_export_dir: bool,
    #[serde(default)]
    default_export_dir: String,
    /// 批量导出并发队列数（默认 6）
    #[serde(default = "def_concurrency")]
    export_concurrency: usize,
    /// 主预览显示分辨率上限（默认 1280）
    #[serde(default = "def_preview_max")]
    preview_max_side: u32,
    /// 拼图拖动期流畅预览分辨率（默认 760）
    #[serde(default = "def_drag_preview")]
    collage_drag_preview: u32,
    #[serde(default)]
    show_perf_overlay: bool,
    /// 退出软件时自动清理磁盘缓存
    #[serde(default)]
    clear_cache_on_exit: bool,
    /// 自定义缓存目录（空串 = 使用默认便携目录或系统回落目录）
    #[serde(default)]
    custom_cache_dir: String,
    /// 自定义快捷键配置
    #[serde(default)]
    shortcuts: ShortcutsConfig,
}

fn def_schema_v() -> u32 { 2 }
fn def_exif_mode() -> u8 { 2 }
fn def_cs() -> String { "keep".into() }
fn def_concurrency() -> usize { 6 }
fn def_preview_max() -> u32 { 1280 }
fn def_drag_preview() -> u32 { 760 }

fn def_lock() -> bool { true }

/// 空串/纯空白 → None（表示不覆写）
fn nz(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}

fn def_fmt() -> String { "jpg".to_string() }
fn def_q() -> u8 { 95 }

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true, restore_mode: 2, edit_target: 0,
            font_name: "微软雅黑".to_string(),
            show: [true; 7],
            off_model: [0.0, 0.0], off_param: [0.0, 0.0],
            off_sub: [0.0, 0.0], off_logo: [0.0, 0.0],
            scale_model: 1.0, scale_param: 1.0, scale_sub: 1.0, scale_logo: 1.0,
            last_dir: String::new(),
            tpl: String::new(),
            out_format: def_fmt(),
            quality: def_q(),
            max_side: 0,
            ov_model: String::new(),
            ov_params: String::new(),
            ov_artist: String::new(),
            ov_gps: String::new(),
            lock_layout: true,
            bar: None,
            ratio: None,
            radius: None,
            color: None,
            logo_pos: None,
            brand: None,
            logo_style: None,
            schema_version: def_schema_v(),
            exif_mode: def_exif_mode(),
            output_color_space: def_cs(),
            use_default_export_dir: false,
            default_export_dir: String::new(),
            export_concurrency: def_concurrency(),
            preview_max_side: def_preview_max(),
            collage_drag_preview: def_drag_preview(),
            show_perf_overlay: false,
            clear_cache_on_exit: false,
            custom_cache_dir: String::new(),
            shortcuts: ShortcutsConfig::default(),
        }
    }
}

/// 撤销/重做快照：只含可编辑的排版参数
#[derive(Clone, PartialEq)]
struct Snap {
    tpl_idx: usize,
    bar: f32,
    ratio: f32,
    logo_pos: String,
    color: [u8; 3],
    show: [bool; 7],
    off_model: [f32; 2],
    off_param: [f32; 2],
    off_sub: [f32; 2],
    off_logo: [f32; 2],
    scale_model: f32,
    scale_param: f32,
    scale_sub: f32,
    scale_logo: f32,
    edit_target: u8,
    font_name: String,
    palette_n: usize,
    palette_shape: String,
    palette_label: String,
    poster_title: String,
    poster_subtitle: String,
    poster_footer: String,
    poster_deco: String,
    radius: f32,
    brand: String,
    logo_style: String,
}

/// 解析设置文件路径：优先 exe 同级绿色目录；若所在目录只读（如 Program Files），自动降级到用户本地配置目录
fn settings_path() -> std::path::PathBuf {
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let portable_dir = render::data_dir();
        let probe = portable_dir.join(".gs_write_probe");
        let writable = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&probe)
            .is_ok();
        let _ = std::fs::remove_file(&probe);
        if writable {
            return portable_dir.join("settings.json");
        }
        let fallback_dir = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .or_else(|| std::env::var_os("HOME"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("GleamStudio");
        let _ = std::fs::create_dir_all(&fallback_dir);
        fallback_dir.join("settings.json")
    })
    .clone()
}

/// 读取配置：主文件缺失或 JSON 损坏时自动回退到 `.bak` 备份文件，避免异常退出丢配置
fn load_settings() -> Settings {
    let dst = settings_path();
    if let Some(st) = std::fs::read_to_string(&dst)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
    {
        return st;
    }
    let bak = dst.with_extension("json.bak");
    if let Some(st) = std::fs::read_to_string(&bak)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
    {
        return st;
    }
    Settings::default()
}

struct App {
    /// 上次实际应用的主题（None = 还没应用过）
    theme_applied: Option<bool>,
    ctx_render: render::Ctx,
    templates: Vec<(String, render::Tpl)>,
    tpl_idx: usize,
    files: Vec<PathBuf>,
    file_idx: usize,
    preview: Option<egui::TextureHandle>,
    /// 按住空格时显示的未套框原图
    raw_tex: Option<egui::TextureHandle>,
    raw_for: Option<usize>,
    show_raw: bool,
    /// 预览缩放倍率（滚轮），1.0 = 适合窗口
    zoom: f32,
    /// 预览画布平移（中键 / 右键拖动）
    pan: egui::Vec2,
    /// 上一次选中的照片索引，用于切图时复位视图
    last_file_idx: usize,
    out_format: String,
    quality: u8,
    max_side: u32,
    /// 文字覆写：机型 / 参数 / 作者 / 位置（空 = 用 EXIF）
    ov_model: String,
    ov_params: String,
    ov_artist: String,
    ov_gps: String,
    /// 撤销栈与游标
    hist: Vec<Snap>,
    hist_at: usize,
    hist_last: Option<std::time::Instant>,
    /// 还原快照时抑制记录，避免自己写脏栈
    hist_lock: bool,
    /// Ctrl+F 后要求下一帧聚焦搜索框
    filter_focus: bool,
    thumbs: HashMap<String, egui::TextureHandle>,
    thumb_for: Option<usize>,
    thumb_sig: String,
    auto_fit_for: Option<usize>,
    thumb_src: Option<(RgbImage, meta::Meta)>,
    preview_src: Option<(usize, std::sync::Arc<RgbImage>, String)>,
    /// 交互期用的 720px 快速源（切图时与 preview_src 一起生成）
    preview_fast: Option<(usize, std::sync::Arc<RgbImage>)>,
    /// 后台高清预览渲染通道（(gen, img, orient_label, dw, dh, status)）
    preview_rx: Option<std::sync::mpsc::Receiver<(u64, RgbImage, String, String)>>,
    preview_gen: u64,
    /// float 版式底图缓存（key | 底图 | 几何）：拖文字时只重画文字层
    /// 高清档与 720px 交互档分开存，交互期的高频渲染不会把高清底图挤掉
    float_cache: Option<(String, std::sync::Arc<RgbImage>, render::FloatGeom)>,
    float_cache_fast: Option<(String, std::sync::Arc<RgbImage>, render::FloatGeom)>,
    /// 当前是否处于连续交互（拖动 / 拖滑条 / 滚轮缩放）
    interacting: bool,
    /// 交互期只渲染了快速档，松手后需要补一帧高清
    need_hi_res: bool,
    /// 松手后开始等待 120ms 的时刻
    hi_at: Option<std::time::Instant>,
    /// 最近一次滚轮缩放时刻（缩放后 200ms 内也算交互）
    last_zoom: std::time::Instant,
    film: HashMap<usize, egui::TextureHandle>,
    film_rx: Option<std::sync::mpsc::Receiver<(u64, usize, RgbImage)>>,
    /// 胶片条批次号：换目录/换图时自增，丢弃上一批迟到结果
    film_gen: u64,
    filter: String,
    /// 左栏当前功能模块（由选中模板派生）
    module: String,
    status: String,
    bar: f32,
    ratio: f32,
    logo_pos: String,
    color: [u8; 3],
    show: render::Show,
    off_model: [f32; 2],
    off_param: [f32; 2],
    off_sub: [f32; 2],
    off_logo: [f32; 2],
    scale_model: f32,
    scale_param: f32,
    scale_sub: f32,
    scale_logo: f32,
    edit_target: u8,
    font_name: String,
    /// 可选字体列表（系统 5 个 + exe 同级 fonts/ 目录）
    fonts: Vec<FontOpt>,
    /// 锁定时左键拖动 = 平移画布，解锁才移动文字块
    lock_layout: bool,
    /// 上次打开的目录（欢迎页「继续上次」入口）
    last_dir: String,
    settings_dirty: bool,
    last_save: std::time::Instant,
    last_preview: std::time::Instant,
    dlg_save: bool,
    dlg_name: String,
    /// 重命名目标（Some = 弹窗处于重命名模式）
    pending_rename: Option<String>,
    restore_mode: u8,
    dark: bool,
    radius: f32,
    brand: String,
    logo_style: String,
    /// 色卡参数（只对带 palette_n 的模板生效）
    palette_n: usize,
    palette_shape: String,
    palette_label: String,
    /// 海报文案与装饰（只对海报模板生效）
    poster_title: String,
    poster_subtitle: String,
    poster_footer: String,
    poster_deco: String,
    orient_label: String,
    /// 原图像素尺寸（状态栏显示用，不受预览缩放影响）
    src_w: u32,
    src_h: u32,
    dirty: bool,
    export_job: Option<ExportJob>,
    export_done_flag: bool,
    shot_path: Option<String>,
    shot_frame: u32,
    /// 当前工作台：相框 / 拼图（顶栏切换，状态互不影响）
    mode: WorkspaceMode,
    /// 拼图工作台状态（切到相框再切回来不丢）
    collage: CollageState,
    /// 修图工作台状态（第三独立工作台）
    develop: DevelopState,
    /// 拼图后台导出回传的消息（UI 每帧取走一次）
    collage_status: Arc<std::sync::Mutex<String>>,
    /// 沉浸预览模式（Tab 切换，收起左右栏与底栏）
    immersive: bool,
    /// 顶部非阻塞轻提示（消息 + 触发时间）
    toast: Option<(String, std::time::Instant)>,
    /// 参数 0.01% 微调模式（相框与拼图共用）
    fine_tune: bool,
    /// 设置弹窗开关（顶栏齿轮按钮）
    dlg_settings: bool,
    /// 设置弹窗分页：0 = 常规与导出，1 = 快捷键
    settings_tab: u8,
    /// 当前正在录制按键的快捷键动作
    recording_shortcut: Option<ShortcutAction>,
    /// 自定义快捷键配置
    shortcuts: ShortcutsConfig,
    /// 元数据模式：0=隐私剥离, 1=保留摄影信息去GPS, 2=完整保留（默认）
    exif_mode: u8,
    /// 输出色彩空间（keep / p3 / srgb）
    output_color_space: String,
    use_default_export_dir: bool,
    default_export_dir: String,
    export_concurrency: usize,
    preview_max_side: u32,
    collage_drag_preview: u32,
    show_perf_overlay: bool,
    clear_cache_on_exit: bool,
    custom_cache_dir: String,
    cached_disk_bytes: u64,
    cache_bytes_refreshed: std::time::Instant,
    last_export_dir: Option<PathBuf>,
    last_export_errors: String,
}

/// 资源目录探测：优先 exe 同级的 source/logo_png，其次几个常见相对位置
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let st = load_settings();
        let trimmed_cache = st.custom_cache_dir.trim();
        if trimmed_cache.is_empty() {
            set_custom_cache_dir(None);
        } else {
            set_custom_cache_dir(Some(PathBuf::from(trimmed_cache)));
        }
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\msyh.ttc") {
            fonts.font_data.insert("cjk".into(), Arc::new(egui::FontData::from_owned(data)));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "cjk".into());
            fonts.families.entry(egui::FontFamily::Monospace).or_default().push("cjk".into());
        }
        // 挂载 Windows Emoji 字体回退，解决拼图文字输入框中表情显示为方框（豆腐块）的问题
        if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\seguiemj.ttf") {
            fonts.font_data.insert("emoji".into(), Arc::new(egui::FontData::from_owned(data)));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().push("emoji".into());
            fonts.families.entry(egui::FontFamily::Monospace).or_default().push("emoji".into());
        }
        cc.egui_ctx.set_fonts(fonts);

        let mut v = if st.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.override_text_color = Some(TXT);
        v.widgets.noninteractive.bg_fill = SURFACE;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        v.widgets.inactive.bg_fill = CARD;
        v.widgets.inactive.weak_bg_fill = CARD;
        cc.egui_ctx.set_visuals(v);

        let mut tpls: Vec<(String, render::Tpl)> = render::templates_all().into_iter().collect();
        tpls.sort_by_key(|(k, _)| tpl_rank(k));
        let first = tpls.first().map(|(_, t)| t.clone()).unwrap_or_default();
        let want = std::env::var("YK_FORCE_TPL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                if st.tpl.trim().is_empty() { "classic".to_string() } else { st.tpl.trim().to_string() }
            });
        let tpl_idx = tpls.iter().position(|(k, _)| *k == want).unwrap_or(0);
        let module = tpl_module(&tpls[tpl_idx].0).to_string();

        let mut app = Self {
            ctx_render: render::Ctx {
                bold: render::load_font(r"C:\Windows\Fonts\msyhbd.ttc"),
                reg: render::load_font(r"C:\Windows\Fonts\msyh.ttc"),
                logo_dir: find_logo_dir(),
                show: render::Show::default(),
            },
            templates: tpls,
            tpl_idx,
            files: std::env::var("YK_OPEN")
                .ok()
                .map(|d| scan_dir(std::path::Path::new(&d)))
                .unwrap_or_default(),
            file_idx: 0,
            preview: None,
            thumbs: HashMap::new(),
            thumb_for: None,
            thumb_sig: String::new(),
            auto_fit_for: None,
            thumb_src: None,
            preview_src: None,
            preview_fast: None,
            preview_rx: None,
            preview_gen: 0,
            float_cache: None,
            float_cache_fast: None,
            interacting: false,
            need_hi_res: false,
            hi_at: None,
            last_zoom: std::time::Instant::now() - std::time::Duration::from_secs(10),
            raw_tex: None,
            raw_for: None,
            show_raw: false,
            zoom: 1.0,
            pan: std::env::var("YK_PAN")
                .ok()
                .and_then(|s| {
                    let mut it = s.split(',');
                    let x: f32 = it.next()?.trim().parse().ok()?;
                    let y: f32 = it.next()?.trim().parse().ok()?;
                    Some(egui::vec2(x, y))
                })
                .unwrap_or(egui::Vec2::ZERO),
            last_file_idx: 0,
            out_format: st.out_format.clone(),
            quality: st.quality.clamp(60, 100),
            max_side: st.max_side,
            ov_model: st.ov_model.clone(),
            ov_params: st.ov_params.clone(),
            ov_artist: st.ov_artist.clone(),
            ov_gps: st.ov_gps.clone(),
            hist: Vec::new(),
            hist_at: 0,
            hist_last: None,
            hist_lock: false,
            filter_focus: false,
            film: HashMap::new(),
            film_rx: None,
            film_gen: 0,
            filter: String::new(),
            module,
            status: "打开一个文件夹开始".into(),
            bar: first.bar,
            ratio: first.ratio,
            logo_pos: first.logo_pos.clone(),
            color: parse_color(&first.color),
            show: render::Show {
                model: st.show[0], logo: st.show[1], params: st.show[2], lens: st.show[3],
                author: st.show[4], date: st.show[5], gps: st.show[6],
            },
            off_model: st.off_model,
            off_param: st.off_param,
            off_sub: st.off_sub,
            off_logo: st.off_logo,
            scale_model: st.scale_model,
            scale_param: st.scale_param,
            scale_sub: st.scale_sub,
            scale_logo: st.scale_logo,
            edit_target: st.edit_target,
            font_name: st.font_name.clone(),
            fonts: build_font_list(),
            lock_layout: st.lock_layout,
            last_dir: st.last_dir.clone(),
            settings_dirty: true,
            last_save: std::time::Instant::now() - std::time::Duration::from_secs(10),
            last_preview: std::time::Instant::now(),
            dlg_save: false,
            dlg_name: String::new(),
            pending_rename: None,
            restore_mode: st.restore_mode,
            dark: if std::env::var("YK_LIGHT").is_ok() { false } else { st.dark },
            theme_applied: None,
            radius: 0.0,
            brand: "auto".to_string(),
            logo_style: "auto".to_string(),
            palette_n: 0,
            palette_shape: "dot".to_string(),
            palette_label: "hex".to_string(),
            poster_title: String::new(),
            poster_subtitle: String::new(),
            poster_footer: String::new(),
            poster_deco: "none".to_string(),
            orient_label: String::new(),
            src_w: 0,
            src_h: 0,
            dirty: true,
            export_job: None,
            export_done_flag: false,
            shot_path: std::env::var("YK_SHOT").ok(),
            shot_frame: 0,
            mode: if std::env::var("YK_MODE").map(|v| v == "collage").unwrap_or(false) {
                WorkspaceMode::Collage
            } else {
                WorkspaceMode::Frame
            },
            collage: CollageState::default(),
            develop: DevelopState::default(),
            collage_status: Arc::new(std::sync::Mutex::new(String::new())),
            immersive: false,
            toast: None,
            fine_tune: false,
            dlg_settings: false,
            settings_tab: 0,
            recording_shortcut: None,
            shortcuts: st.shortcuts.clone(),
            exif_mode: st.exif_mode.min(2),
            output_color_space: st.output_color_space.clone(),
            use_default_export_dir: st.use_default_export_dir,
            default_export_dir: st.default_export_dir.clone(),
            export_concurrency: st.export_concurrency.clamp(1, 16),
            preview_max_side: st.preview_max_side.clamp(720, 2560),
            collage_drag_preview: st.collage_drag_preview.clamp(480, 1200),
            show_perf_overlay: st.show_perf_overlay,
            clear_cache_on_exit: st.clear_cache_on_exit,
            custom_cache_dir: st.custom_cache_dir.trim().to_string(),
            cached_disk_bytes: 0,
            cache_bytes_refreshed: std::time::Instant::now() - std::time::Duration::from_secs(10),
            last_export_dir: None,
            last_export_errors: String::new(),
        };
        // 自动化验证：指定版式 / 把前几张照片直接填进格子
        if let Ok(lid) = std::env::var("YK_COLLAGE_LAYOUT") {
            if !lid.trim().is_empty() {
                app.collage.set_layout(lid.trim());
            }
        }
        if std::env::var("YK_COLLAGE_AUTOFILL").is_ok() {
            app.collage.set_files(app.files.clone());
            let n = if app.collage.cfg.aspect.is_long() {
                app.collage.files.len().min(9)
            } else {
                app.collage.files.len().min(app.collage.slots.len())
            };
            for i in 0..n {
                app.collage.put_in_empty(i);
            }
        }
        if app.clear_cache_on_exit {
            let _ = clear_disk_cache(&app.active_cache_paths());
        }
        app
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.status = m.clone();
        self.toast = Some((m, std::time::Instant::now()));
    }

    fn ui_toast(&mut self, ctx: &egui::Context, p: Pal) {
        let Some((msg, t0)) = self.toast.clone() else { return; };
        let elapsed = t0.elapsed().as_secs_f32();
        if elapsed > 2.6 {
            self.toast = None;
            return;
        }
        let alpha = if elapsed < 0.16 {
            elapsed / 0.16
        } else if elapsed > 2.2 {
            ((2.6 - elapsed) / 0.4).clamp(0.0, 1.0)
        } else {
            1.0
        };
        ctx.request_repaint();
        egui::Area::new(egui::Id::new("top_toast"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 68.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(p.card.gamma_multiply(0.95 * alpha))
                    .stroke(egui::Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.75 * alpha)))
                    .corner_radius(16.0)
                    .inner_margin(egui::Margin::symmetric(16, 7))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(msg)
                                .size(11.0)
                                .color(p.txt.gamma_multiply(alpha)),
                        );
                    });
            });
    }


    fn active_cache_paths(&self) -> std::collections::HashSet<PathBuf> {
        let mut keep = std::collections::HashSet::with_capacity(
            self.files.len() + self.collage.files.len() + self.develop.files.len(),
        );
        for p in &self.files {
            keep.insert(p.clone());
        }
        for p in &self.collage.files {
            keep.insert(p.clone());
        }
        for p in &self.develop.files {
            keep.insert(p.clone());
        }
        keep
    }

    fn refresh_cache_size(&mut self) {
        self.cached_disk_bytes = cache_size_bytes();
        self.cache_bytes_refreshed = std::time::Instant::now();
    }

    /// 全局设置弹窗（顶栏齿轮入口：常规与导出 / 快捷键自定义）
    fn ui_settings_dialog(&mut self, ctx: &egui::Context, p: Pal) {
        if !self.dlg_settings {
            self.recording_shortcut = None;
            return;
        }
        if self.cache_bytes_refreshed.elapsed().as_secs() >= 2 {
            self.refresh_cache_size();
        }
        // 正在录制快捷键时：Esc 仅取消录制，其他任意按键写入绑定
        if let Some(target_act) = self.recording_shortcut {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.recording_shortcut = None;
            } else if let Some(kb) = ctx.input(shortcuts::capture_pressed) {
                let conflict = self.shortcuts.set_binding(target_act, kb.clone());
                self.recording_shortcut = None;
                self.settings_dirty = true;
                if let Some(old_lbl) = conflict {
                    self.show_toast(format!(
                        "「{}」已设为 {}（原「{}」冲突已解除）",
                        target_act.label(),
                        kb.display(),
                        old_lbl
                    ));
                } else {
                    self.show_toast(format!("「{}」已设为 {}", target_act.label(), kb.display()));
                }
            }
        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dlg_settings = false;
            return;
        }
        let mut open = self.dlg_settings;
        egui::Window::new("设置")
            .id(egui::Id::new("settings_dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(456.0, 500.0))
            .frame(
                egui::Frame::NONE
                    .fill(p.surface)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(18, 14)),
            )
            .show(ctx, |ui| {
                // 顶部分页胶囊：常规与导出 | 快捷键
                ui.horizontal(|ui| {
                    if chip_btn(ui, p, "常规与导出", self.settings_tab == 0, 10.5, egui::vec2(100.0, 26.0)).clicked() {
                        self.settings_tab = 0;
                        self.recording_shortcut = None;
                    }
                    if chip_btn(ui, p, "快捷键自定义", self.settings_tab == 1, 10.5, egui::vec2(108.0, 26.0)).clicked() {
                        self.settings_tab = 1;
                    }
                });
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.settings_tab == 1 {
                            group(ui, p, "自定义键盘快捷键", |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("点击右侧按键胶囊后直接按下新组合键（Esc 取消录制）")
                                            .size(9.5)
                                            .color(p.mute),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if chip_btn(ui, p, "全部恢复默认", false, 9.5, egui::vec2(86.0, 22.0)).clicked() {
                                            self.shortcuts = ShortcutsConfig::default();
                                            self.recording_shortcut = None;
                                            self.settings_dirty = true;
                                            self.show_toast("已将全部快捷键恢复为默认");
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                for &act in ShortcutAction::ALL {
                                    let is_rec = self.recording_shortcut == Some(act);
                                    let cur = self.shortcuts.get(act).clone();
                                    let def = act.default_binding();
                                    let modified = cur != def;
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(act.label()).size(10.5).color(p.txt));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if modified {
                                                if chip_btn(ui, p, "重置", false, 9.0, egui::vec2(38.0, 22.0))
                                                    .on_hover_text(format!("恢复默认：{}", def.display()))
                                                    .clicked()
                                                {
                                                    self.shortcuts.set_binding(act, def);
                                                    self.recording_shortcut = None;
                                                    self.settings_dirty = true;
                                                }
                                            }
                                            let btn_txt = if is_rec {
                                                "请按下快捷键…".to_string()
                                            } else {
                                                cur.display()
                                            };
                                            if chip_btn(ui, p, &btn_txt, is_rec, 9.5, egui::vec2(106.0, 22.0)).clicked() {
                                                self.recording_shortcut = if is_rec { None } else { Some(act) };
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                            });
                            return;
                        }
                        // 1) 隐私与元数据
                        group(ui, p, "隐私与元数据（EXIF）", |ui| {
                            ui.horizontal(|ui| {
                                for (v, label, tip) in [
                                    (2u8, "完整保留（默认）", "保留原图全部 EXIF（含相机、镜头、曝光与 GPS）"),
                                    (1u8, "保留摄影信息", "保留相机/镜头/曝光参数，自动剥离 GPS 定位"),
                                    (0u8, "隐私模式", "剥离全部 EXIF / GPS / XMP 元数据"),
                                ] {
                                    let sel = self.exif_mode == v;
                                    if chip_btn(ui, p, label, sel, 10.0, egui::vec2(106.0, 24.0))
                                        .on_hover_text(tip)
                                        .clicked()
                                    {
                                        self.exif_mode = v;
                                        if v == 0 && self.restore_mode == 2 {
                                            self.restore_mode = 0;
                                            self.show_toast("已开启隐私模式，并自动关闭「内嵌原图」防隐私泄露");
                                        }
                                        self.settings_dirty = true;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            let desc = match self.exif_mode {
                                0 => "导出成品将完全清除 EXIF、GPS 与 XMP；同时自动禁用「内嵌原图」以防原文件携带定位信息。",
                                1 => "保留相机型号、焦段、光圈快门等摄影参数，自动移除 GPS 经纬度。",
                                _ => "默认模式：完整保留原图 EXIF 元数据（含定位与拍摄时间）。",
                            };
                            ui.label(egui::RichText::new(desc).size(9.5).color(p.mute));
                        });
                        ui.add_space(8.0);

                        // 1.5) 色彩管理
                        group(ui, p, "色彩管理（导出色彩空间）", |ui| {
                            ui.horizontal(|ui| {
                                for (k, label, tip) in [
                                    ("keep", "保持原图色域", "零损耗：原样透传照片自带 ICC，sRGB 照片仍是 sRGB，P3 照片仍是 P3"),
                                    ("p3", "Display P3", "广色域：适合 iPhone / Mac / 新款显示器，色彩更艳，老设备会略偏"),
                                    ("srgb", "sRGB", "通用：全平台一致，发到任何网站都不偏色"),
                                ] {
                                    let sel = self.output_color_space == k;
                                    if chip_btn(ui, p, label, sel, 10.0, egui::vec2(104.0, 24.0))
                                        .on_hover_text(tip)
                                        .clicked()
                                    {
                                        self.output_color_space = k.to_string();
                                        self.settings_dirty = true;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            let d = match self.output_color_space.as_str() {
                                "p3" => "导出图嵌入 Display P3 ICC；混色域拼图统一转换到 P3，避免合图偏色。",
                                "srgb" => "导出图嵌入 sRGB ICC；广色域照片按感知意图映射，避免发到网络后过饱和。",
                                _ => "默认：原样保留照片 ICC（JPEG↔PNG 互转时自动重编 iCCP / APP2，不丢配置）。",
                            };
                            ui.label(egui::RichText::new(d).size(9.5).color(p.mute));
                        });
                        // 2) 默认导出目录
                        group(ui, p, "导出目录", |ui| {
                            if ui
                                .checkbox(
                                    &mut self.use_default_export_dir,
                                    egui::RichText::new("启用默认导出目录（关闭则每次导出手动选择）")
                                        .size(10.5)
                                        .color(p.txt),
                                )
                                .changed()
                            {
                                self.settings_dirty = true;
                            }
                            ui.add_space(4.0);
                            let shown_dir = if self.default_export_dir.trim().is_empty() {
                                "尚未设置默认导出目录（点击下方选择）".to_string()
                            } else {
                                self.default_export_dir.clone()
                            };
                            egui::Frame::NONE
                                .fill(p.card_hi)
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(shown_dir).size(9.5).color(p.dim),
                                        )
                                        .truncate(),
                                    );
                                });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if chip_btn(ui, p, "选择默认目录…", true, 10.0, egui::vec2(104.0, 24.0))
                                    .clicked()
                                {
                                    if let Some(d) = rfd::FileDialog::new()
                                        .set_title("选择默认导出目录")
                                        .pick_folder()
                                    {
                                        self.default_export_dir = d.to_string_lossy().to_string();
                                        self.use_default_export_dir = true;
                                        self.settings_dirty = true;
                                    }
                                }
                                if !self.default_export_dir.trim().is_empty() {
                                    if chip_btn(ui, p, "打开目录", false, 10.0, egui::vec2(72.0, 24.0))
                                        .clicked()
                                    {
                                        let _ = std::process::Command::new("explorer")
                                            .arg(&self.default_export_dir)
                                            .spawn();
                                    }
                                    if chip_btn(ui, p, "清除", false, 10.0, egui::vec2(48.0, 24.0))
                                        .clicked()
                                    {
                                        self.default_export_dir.clear();
                                        self.use_default_export_dir = false;
                                        self.settings_dirty = true;
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // 3) 性能与显示设置
                        group(ui, p, "性能与显示", |ui| {
                            let mut conc = self.export_concurrency as i32;
                            if ui
                                .add(
                                    egui::Slider::new(&mut conc, 1..=16)
                                        .text("导出并发队列（默认 6）"),
                                )
                                .changed()
                            {
                                self.export_concurrency = conc.clamp(1, 16) as usize;
                                self.settings_dirty = true;
                            }
                            ui.label(
                                egui::RichText::new("批量导出同时处理张数；高像素大图建议 4–8，兼顾速度与内存")
                                    .size(9.0)
                                    .color(p.mute),
                            );
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("画布预览显示分辨率").size(10.0).color(p.dim));
                            ui.horizontal(|ui| {
                                for (v, lbl) in [(900u32, "900px"), (1280, "1280px"), (1440, "1440px"), (1920, "1920px")] {
                                    let sel = self.preview_max_side == v;
                                    if chip_btn(ui, p, lbl, sel, 9.5, egui::vec2(64.0, 22.0)).clicked() {
                                        self.preview_max_side = v;
                                        self.preview_src = None;
                                        self.dirty = true;
                                        self.collage.dirty = true;
                                        self.settings_dirty = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("拼图拖动期流畅预览分辨率").size(10.0).color(p.dim));
                            ui.horizontal(|ui| {
                                for (v, lbl) in [(600u32, "600px"), (760, "760px"), (960, "960px")] {
                                    let sel = self.collage_drag_preview == v;
                                    if chip_btn(ui, p, lbl, sel, 9.5, egui::vec2(64.0, 22.0)).clicked() {
                                        self.collage_drag_preview = v;
                                        self.settings_dirty = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            if ui
                                .checkbox(
                                    &mut self.show_perf_overlay,
                                    egui::RichText::new("显示画布渲染耗时与分辨率监控角标")
                                        .size(10.0)
                                        .color(p.dim),
                                )
                                .changed()
                            {
                                self.settings_dirty = true;
                            }
                        });

                        ui.add_space(8.0);

                        // 3b) 缓存管理（默认便携 / 自定义 cache 目录 + 安全白名单清理 + 退出自动清理）
                        group(ui, p, "缓存管理", |ui| {
                            let cdir = cache_dir_path();
                            let cdir_str = cdir.to_string_lossy().to_string();
                            let is_custom = is_using_custom_cache_dir();
                            let portable = cache_dir_is_portable();
                            let mode_badge = if is_custom {
                                "自定义"
                            } else if portable {
                                "默认 · 软件同级"
                            } else {
                                "默认 · 本地回落"
                            };
                            let mode_desc = if is_custom {
                                "已启用自定义缓存目录（若目录失效将临时回退到默认目录）"
                            } else if portable {
                                "随软件同级目录存放，便于绿色迁移"
                            } else {
                                "软件所在目录只读，已自动回落到用户本地目录"
                            };
                            let dir_tip = format!(
                                "{}\n{}\n仅统计和清理拾光室生成的临时缓存文件，不会影响目录内其他文件",
                                cdir_str, mode_desc
                            );
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("缓存目录").size(10.0).color(p.dim));
                                ui.label(
                                    egui::RichText::new(mode_badge)
                                        .size(9.0)
                                        .color(if is_custom { ACCENT } else { p.mute }),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if self.cached_disk_bytes > 0 {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "已占用 {}",
                                                format_bytes(self.cached_disk_bytes)
                                            ))
                                            .size(9.5)
                                            .strong()
                                            .color(p.txt),
                                        );
                                    } else {
                                        ui.label(
                                            egui::RichText::new("当前无缓存")
                                                .size(9.5)
                                                .color(p.mute),
                                        );
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            egui::Frame::NONE
                                .fill(p.card)
                                .stroke(egui::Stroke::new(1.0_f32, p.line))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&cdir_str).size(9.5).color(p.dim),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(dir_tip);
                                });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if chip_btn(ui, p, "更改目录…", true, 10.0, egui::vec2(76.0, 24.0))
                                    .on_hover_text("选择新的缓存存放目录（仅存放本软件生成的临时文件）")
                                    .clicked()
                                {
                                    if let Some(d) = rfd::FileDialog::new()
                                        .set_title("选择缓存目录")
                                        .pick_folder()
                                    {
                                        match probe_dir_writable(&d) {
                                            Ok(()) => {
                                                self.custom_cache_dir =
                                                    d.to_string_lossy().to_string();
                                                set_custom_cache_dir(Some(d));
                                                self.settings_dirty = true;
                                                self.refresh_cache_size();
                                                self.show_toast("已更新缓存目录");
                                            }
                                            Err(err) => {
                                                self.show_toast(format!("缓存目录不可用：{}", err));
                                            }
                                        }
                                    }
                                }
                                if !self.custom_cache_dir.trim().is_empty()
                                    && chip_btn(ui, p, "恢复默认", false, 10.0, egui::vec2(68.0, 24.0))
                                        .on_hover_text("恢复使用软件同级 cache 目录（只读时自动回落本地目录）")
                                        .clicked()
                                {
                                    self.custom_cache_dir.clear();
                                    set_custom_cache_dir(None);
                                    self.settings_dirty = true;
                                    self.refresh_cache_size();
                                    self.show_toast("已恢复默认缓存目录");
                                }
                                if chip_btn(ui, p, "打开目录", false, 10.0, egui::vec2(68.0, 24.0))
                                    .clicked()
                                {
                                    let dir = cache_dir();
                                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                                }
                                let has_cache = self.cached_disk_bytes > 0;
                                let clear_resp = ui
                                    .add_enabled_ui(has_cache, |ui| {
                                        chip_btn(ui, p, "清理缓存", false, 10.0, egui::vec2(68.0, 24.0))
                                    })
                                    .inner
                                    .on_hover_text("清理临时缓存，自动保留当前正在编辑的照片及目录内其他文件")
                                    .on_disabled_hover_text("当前没有可清理的缓存");
                                if clear_resp.clicked() {
                                    let keep = self.active_cache_paths();
                                    let (freed, cnt) = clear_disk_cache(&keep);
                                    self.refresh_cache_size();
                                    if cnt > 0 {
                                        self.show_toast(format!(
                                            "已清理 {} 个缓存文件，释放 {}",
                                            cnt,
                                            format_bytes(freed)
                                        ));
                                    } else {
                                        self.show_toast("当前缓存均正在编辑使用中，已为您保留");
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            if ui
                                .checkbox(
                                    &mut self.clear_cache_on_exit,
                                    egui::RichText::new("退出时自动清理缓存")
                                        .size(10.5)
                                        .color(p.txt),
                                )
                                .changed()
                            {
                                self.settings_dirty = true;
                            }
                            ui.label(
                                egui::RichText::new(
                                    "关闭软件时自动清理本软件生成的跨工作台临时图与调试缓存，不影响照片原图、导出成品及目录内其他文件",
                                )
                                .size(9.0)
                                .color(p.mute),
                            );
                        });

                        // 4) 最近一次导出结果（含失败详情与打开目录）
                        if self.last_export_dir.is_some() || !self.last_export_errors.is_empty() {
                            ui.add_space(8.0);
                            group(ui, p, "最近导出结果", |ui| {
                                if let Some(d) = self.last_export_dir.clone() {
                                    ui.horizontal(|ui| {
                                        if chip_btn(ui, p, "打开上次导出目录", false, 9.5, egui::vec2(116.0, 22.0))
                                            .clicked()
                                        {
                                            let _ = std::process::Command::new("explorer").arg(&d).spawn();
                                        }
                                        if !self.last_export_errors.is_empty() {
                                            if chip_btn(ui, p, "复制错误报告", false, 9.5, egui::vec2(88.0, 22.0))
                                                .clicked()
                                            {
                                                ctx.copy_text(self.last_export_errors.clone());
                                                self.show_toast("已复制导出错误报告");
                                            }
                                        }
                                    });
                                }
                                if !self.last_export_errors.is_empty() {
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(&self.last_export_errors)
                                            .size(9.0)
                                            .color(RED),
                                    );
                                }
                            });
                        }
                    });
            });
        self.dlg_settings = open;
    }

    fn ui_perf_overlay(&self, ctx: &egui::Context, p: Pal) {
        if !self.show_perf_overlay {
            return;
        }
        let txt = match self.mode {
            WorkspaceMode::Collage => format!(
                "拼图 {:.1}ms · {}×{} · 并发 {}",
                self.collage.last_render_ms,
                self.collage.out_size.0,
                self.collage.out_size.1,
                self.export_concurrency
            ),
            WorkspaceMode::Develop => {
                let bit = if self.develop.has_linear_raw() { "14-bit RAW" } else { "8-bit" };
                format!(
                    "修图 {} · {}×{} · {:.0}ms · 并发 {}",
                    bit,
                    self.develop.out_size.0,
                    self.develop.out_size.1,
                    self.develop.last_render_ms,
                    self.export_concurrency
                )
            }
            WorkspaceMode::Frame => format!(
                "相框预览 {}px · 并发 {} · EXIF {}",
                self.preview_max_side,
                self.export_concurrency,
                match self.exif_mode { 0 => "隐私", 1 => "去GPS", _ => "保留" }
            ),
        };
        let right_w = if self.immersive {
            0.0
        } else {
            match self.mode {
                WorkspaceMode::Frame => 300.0,
                WorkspaceMode::Collage => 296.0,
                WorkspaceMode::Develop => 296.0,
            }
        };
        egui::Area::new(egui::Id::new("perf_overlay"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-(right_w + 14.0), 58.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(p.card.gamma_multiply(0.90))
                    .stroke(egui::Stroke::new(1.0_f32, p.line))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(9, 4))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(txt)
                                    .font(egui::FontId::monospace(9.5))
                                    .color(p.dim),
                            )
                            .extend(),
                        );
                    });
            });
    }


    /// 将相框工作台当前照片送入「修图」工作台（支持调色与裁剪）
    pub fn send_frame_to_develop(&mut self) {
        let Some(path) = self.files.get(self.file_idx).cloned() else {
            self.show_toast("相框工作台还没有打开照片");
            return;
        };
        let mut list = self.develop.files.clone();
        if let Some(pos) = list.iter().position(|p| p == &path) {
            self.develop.select_idx(pos);
        } else {
            list.push(path);
            let idx = list.len() - 1;
            self.develop.set_files(list);
            self.develop.select_idx(idx);
        }
        self.mode = WorkspaceMode::Develop;
        self.show_toast("已将当前照片送入修图工作台");
    }

    /// 将相框工作台当前套框成品渲染后直接送入「拼图」工作台
    pub fn send_frame_to_collage(&mut self) {
        let Some(path) = self.files.get(self.file_idx).cloned() else {
            self.show_toast("相框工作台还没有打开照片");
            return;
        };
        let Some(tpl_base) = self.template_at(self.tpl_idx) else { return };
        let tpl = self.apply_overrides(&tpl_base);
        let Some(img) = load_rgb(&path) else {
            self.show_toast("读取原图失败");
            return;
        };
        let m = self.meta_for(&path);
        self.ctx_render.show = self.show.clone();
        let framed = render::render(&img, &m, &tpl, &self.ctx_render);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tmp = cache_dir().join(format!("yk_frame_col_{}.jpg", ts));
        let mut buf = Vec::new();
        {
            use image::codecs::jpeg::JpegEncoder;
            let mut enc = JpegEncoder::new_with_quality(&mut buf, 96);
            if enc.encode_image(&framed).is_err() {
                self.show_toast("编码相框成品失败");
                return;
            }
        }
        if let Some(ic) = gleam_core::icc::read_icc(&path) {
            buf = gleam_core::icc::attach_icc(buf, &ic, "jpg");
        }
        if std::fs::write(&tmp, buf).is_ok() {
            let idx = self.collage.files.len();
            self.collage.files.push(tmp);
            self.collage.files_generation = self.collage.files_generation.wrapping_add(1);
            self.collage.push_undo();
            self.collage.put_in_empty(idx);
            self.mode = WorkspaceMode::Collage;
            self.show_toast("已将带边框成品送入拼图工作台");
        } else {
            self.show_toast("写入临时相框成品失败");
        }
    }

    /// 把当前模板的参数同步到右栏控件（切模板必须调用，否则 UI 旧值会覆盖模板）
    fn sync_params_from_tpl(&mut self) {
        self.settings_dirty = true;
        if let Some(t) = self.template_at(self.tpl_idx) {
            self.bar = t.bar;
            self.ratio = t.ratio;
            self.radius = t.radius.unwrap_or(0.0);
            self.brand = if t.brand.is_empty() { "auto".into() } else { t.brand.clone() };
            self.logo_style = t.logo_style.clone().unwrap_or_else(|| "auto".into());
            self.palette_n = t.palette_n.unwrap_or(0);
            self.palette_shape = t.palette_shape.clone().unwrap_or_else(|| "dot".into());
            self.palette_label = t.palette_label.clone().unwrap_or_else(|| "hex".into());
            self.poster_title = t.poster_title.clone().unwrap_or_default();
            self.poster_subtitle = t.poster_subtitle.clone().unwrap_or_default();
            self.poster_footer = t.poster_footer.clone().unwrap_or_default();
            self.poster_deco = t.poster_deco.clone().unwrap_or_else(|| "none".into());
            if !t.logo_pos.is_empty() {
                self.logo_pos = t.logo_pos.clone();
            }
            self.color = parse_color(&t.color);
            self.off_model = t.off_model.unwrap_or([0.0, 0.0]);
            self.off_param = t.off_param.unwrap_or([0.0, 0.0]);
            self.off_sub = t.off_sub.unwrap_or([0.0, 0.0]);
            self.off_logo = t.off_logo.unwrap_or([0.0, 0.0]);
            self.scale_model = t.scale_model.unwrap_or(1.0);
            self.scale_param = t.scale_param.unwrap_or(1.0);
            self.scale_sub = t.scale_sub.unwrap_or(1.0);
            self.scale_logo = t.scale_logo.unwrap_or(1.0);
            // 无 show 字段的模板 = 全部显示；有 show 时按模板收敛
            self.show.model = true;
            self.show.params = true;
            self.show.lens = true;
            self.show.author = true;
            self.show.date = true;
            self.show.gps = true;
            self.show.logo = true;
            // 模板自带的建议显示项（如卡片模板只显示 logo）
            if let Some(csv) = t.show.as_deref() {
                if !csv.trim().is_empty() {
                    self.show.model = false;
                    self.show.params = false;
                    self.show.lens = false;
                    self.show.author = false;
                    self.show.date = false;
                    self.show.gps = false;
                    self.show.logo = false;
                    for it in csv.split([',', ' ', '|', '\u{ff0c}']) {
                        match it.trim().to_ascii_lowercase().as_str() {
                            "model" | "\u{673a}\u{578b}" => self.show.model = true,
                            "params" | "param" | "\u{53c2}\u{6570}" => self.show.params = true,
                            "lens" | "\u{955c}\u{5934}" => self.show.lens = true,
                            "author" | "\u{4f5c}\u{8005}" => self.show.author = true,
                            "date" | "\u{65f6}\u{95f4}" | "\u{65e5}\u{671f}" => self.show.date = true,
                            "gps" | "\u{4f4d}\u{7f6e}" => self.show.gps = true,
                            "logo" | "\u{6807}\u{8bc6}" => self.show.logo = true,
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    fn save_settings(&self) {
        // 截图/浅色验证模式不落盘，避免污染用户设置
        if std::env::var("YK_SHOT").is_ok() || std::env::var("YK_LIGHT").is_ok() {
            return;
        }
        let st = Settings {
            dark: self.dark,
            restore_mode: self.restore_mode,
            edit_target: self.edit_target,
            font_name: self.font_name.clone(),
            show: [self.show.model, self.show.logo, self.show.params, self.show.lens,
                   self.show.author, self.show.date, self.show.gps],
            off_model: self.off_model, off_param: self.off_param,
            off_sub: self.off_sub, off_logo: self.off_logo,
            scale_model: self.scale_model, scale_param: self.scale_param,
            scale_sub: self.scale_sub, scale_logo: self.scale_logo,
            last_dir: self
                .files
                .first()
                .and_then(|p| p.parent())
                .map(|p| {
                    // 存绝对路径，避免下次启动 cwd 变化导致找不到
                    let abs = if p.is_absolute() {
                        p.to_path_buf()
                    } else {
                        std::env::current_dir()
                            .map(|c| c.join(p))
                            .unwrap_or_else(|_| p.to_path_buf())
                    };
                    abs.to_string_lossy().to_string()
                })
                .unwrap_or_else(|| self.last_dir.clone()),
            tpl: self
                .templates
                .get(self.tpl_idx)
                .map(|(k, _)| k.clone())
                .unwrap_or_default(),
            out_format: self.out_format.clone(),
            quality: self.quality,
            max_side: self.max_side,
            ov_model: self.ov_model.clone(),
            ov_params: self.ov_params.clone(),
            ov_artist: self.ov_artist.clone(),
            ov_gps: self.ov_gps.clone(),
            lock_layout: self.lock_layout,
            bar: Some(self.bar),
            ratio: Some(self.ratio),
            radius: Some(self.radius),
            color: Some(self.color),
            logo_pos: Some(self.logo_pos.clone()),
            brand: Some(self.brand.clone()),
            logo_style: Some(self.logo_style.clone()),
            schema_version: def_schema_v(),
            exif_mode: self.exif_mode,
            output_color_space: self.output_color_space.clone(),
            use_default_export_dir: self.use_default_export_dir,
            default_export_dir: self.default_export_dir.clone(),
            export_concurrency: self.export_concurrency,
            preview_max_side: self.preview_max_side,
            collage_drag_preview: self.collage_drag_preview,
            show_perf_overlay: self.show_perf_overlay,
            clear_cache_on_exit: self.clear_cache_on_exit,
            custom_cache_dir: self.custom_cache_dir.clone(),
            shortcuts: self.shortcuts.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&st) {
            let dst = settings_path();
            let tmp = dst.with_extension("json.tmp");
            let bak = dst.with_extension("json.bak");
            if std::fs::write(&tmp, &text).is_ok() {
                if dst.exists() {
                    let _ = std::fs::copy(&dst, &bak);
                    let _ = std::fs::remove_file(&dst);
                }
                let _ = std::fs::rename(&tmp, &dst);
            }
        }
    }

    /// 设置当前编辑对象的偏移（0=X, 1=Y）
    fn set_offset(&mut self, axis: usize, v: f32) {
        match self.edit_target {
            0 => self.off_model[axis] = v,
            1 => self.off_param[axis] = v,
            2 => self.off_sub[axis] = v,
            _ => self.off_logo[axis] = v,
        }
    }

    /// 换字体（重新加载字体文件）
    fn apply_font(&mut self) {
        // 先取出路径再改 self，避免借用冲突
        let pick = self
            .fonts
            .iter()
            .find(|f| f.name == self.font_name)
            .or_else(|| self.fonts.first())
            .map(|f| (f.name.clone(), f.reg.clone(), f.bold.clone()));
        let Some((name, reg, bold)) = pick else { return };
        if name != self.font_name {
            // 字体文件被删/改名 → 回落到第一个可用字体
            self.font_name = name;
        }
        self.ctx_render.reg = render::load_font(&reg);
        self.ctx_render.bold = render::load_font(&bold);
        self.dirty = true;
        self.settings_dirty = true;
        self.thumbs.clear();
        self.thumb_for = None;
    }

    /// 从任意位置导入 .ttf/.otf：复制进 exe 同级 fonts/，立刻可选
    fn import_fonts(&mut self) {
        let Some(picks) = rfd::FileDialog::new()
            .set_title("导入字体（可多选 .ttf / .otf）")
            .add_filter("字体", &["ttf", "otf"])
            .pick_files()
        else {
            return;
        };
        let dir = fonts_dir();
        let mut first: Option<String> = None;
        let mut n = 0usize;
        for p in picks {
            let Some(fname) = p.file_name() else { continue };
            let dst = dir.join(fname);
            if std::fs::copy(&p, &dst).is_ok() {
                n += 1;
                if first.is_none() {
                    first = p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string());
                }
            }
        }
        if n == 0 {
            self.status = "字体导入失败（文件被占用或没有权限）".into();
            return;
        }
        self.fonts = build_font_list();
        // 选中刚导入的那个（按基名模糊匹配）
        if let Some(name) = first {
            let low = name.to_ascii_lowercase();
            if let Some(f) = self.fonts.iter().find(|f| {
                let k = f.name.to_ascii_lowercase();
                k == low || low.contains(&k) || k.contains(&low)
            }) {
                self.font_name = f.name.clone();
            }
        }
        self.apply_font();
        self.status = format!("已导入 {} 个字体 · 共 {} 个可选", n, self.fonts.len());
    }

    /// 换照片后按画幅自动适配模板（只切一次，且只在模板声明了 fits 时）
    fn auto_fit_orientation(&mut self) {
        let Some((idx, img, _)) = self.preview_src.as_ref() else { return };
        let idx = *idx;
        if self.auto_fit_for == Some(idx) {
            return;
        }
        self.auto_fit_for = Some(idx);
        let ori = render::orient_of(img.width(), img.height());
        let Some(tpl) = self.template_at(self.tpl_idx) else { return };
        let fits = tpl.fits.clone().unwrap_or_default();
        if fits.is_empty() || fits == ori {
            return;
        }
        // 当前模板画幅不匹配 → 换到同方向的模板
        if let Some(i) = self.templates.iter().position(|(_, t)| t.fits.as_deref() == Some(ori)) {
            let cn = self.templates[i].1.desc.clone().unwrap_or_default();
            let name = cn.split('：').next().unwrap_or("").to_string();
            self.set_tpl(i);
            self.thumb_sig.clear();
            let label = match ori { "portrait" => "竖图", "landscape" => "横图", _ => "方图" };
            self.status = format!("{} → 自动切换到「{}」", label, name);
        }
    }

    /// 取一个不与已有模板重名的名字（新建模板绝不覆盖旧模板）
    fn unique_tpl_name(&self, base: &str) -> String {
        let base = base.trim();
        if base.is_empty() {
            return String::new();
        }
        let map = render::load_user();
        if !map.contains_key(&format!("my:{}", base)) {
            return base.to_string();
        }
        for i in 2..1000 {
            let n = format!("{} {}", base, i);
            if !map.contains_key(&format!("my:{}", n)) {
                return n;
            }
        }
        format!("{} {}", base, std::process::id())
    }

    /// 把当前参数存成用户模板（名字冲突自动加序号，不覆盖）
    fn save_current_as_template(&mut self) {
        let Some(base) = self.template_at(self.tpl_idx) else { return };
        let mut t = self.apply_overrides(&base);
        let name = self.unique_tpl_name(&self.dlg_name);
        if name.is_empty() {
            return;
        }
        t.desc = Some(format!("我的模板 · {}", name));
        let key = format!("my:{}", name);
        let mut map = render::load_user();
        map.insert(key.clone(), t);
        match render::save_user(&map) {
            Ok(_) => {
                self.reload_templates();
                if let Some(i) = self.templates.iter().position(|(k, _)| *k == key) {
                    self.set_tpl(i);
                }
                self.status = format!("已保存模板「{}」", name);
            }
            Err(e) => self.status = format!("保存失败：{}", e),
        }
    }

    /// 重命名我的模板（key 与 desc 同步改，名字重复则覆盖）
    fn rename_template(&mut self, old: &str) {
        let name = self.dlg_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let mut map = render::load_user();
        let Some(mut t) = map.remove(old) else { return };
        t.desc = Some(format!("我的模板 · {}", name));
        let nk = format!("my:{}", name);
        map.insert(nk.clone(), t);
        match render::save_user(&map) {
            Ok(_) => {
                self.reload_templates();
                if let Some(i) = self.templates.iter().position(|(k, _)| *k == nk) {
                    self.set_tpl(i);
                }
                self.status = format!("已重命名为「{}」", name);
            }
            Err(e) => self.status = format!("重命名失败：{}", e),
        }
    }

    fn delete_template(&mut self, key: &str) {
        let mut map = render::load_user();
        if map.remove(key).is_some() {
            let _ = render::save_user(&map);
            self.reload_templates();
            self.status = format!("已删除模板「{}」",
                                  key.trim_start_matches("my:"));
        }
    }

    fn reload_templates(&mut self) {
        let cur = self.templates.get(self.tpl_idx).map(|(k, _)| k.clone());
        let mut v: Vec<(String, render::Tpl)> = render::templates_all().into_iter().collect();
        v.sort_by_key(|(k, _)| tpl_rank(k));
        self.templates = v;
        self.tpl_idx = cur
            .and_then(|k| self.templates.iter().position(|(kk, _)| *kk == k))
            .unwrap_or(0);
        self.sync_module();
        // 模板集合变了（删除/重命名/新增）：右栏参数必须重新按当前模板同步，
        // 否则会把已删模板的尺寸/配色/显示项套到新选中的模板上
        self.sync_params_from_tpl();
        self.thumbs.clear();
        self.thumb_for = None;
        self.dirty = true; self.settings_dirty = true;
    }

    /// 换目录/换照片时把各类缓存一次性清掉
    fn tpl_filtered(&self) -> Vec<(usize, String)> {
        let q = self.filter.to_lowercase();
        let search = !q.is_empty();
        self.templates
            .iter()
            .enumerate()
            .filter(|(_, (k, t))| {
                // 搜索时跨模块找；否则只看当前模块
                (search || tpl_module(k) == self.module)
                    && (q.is_empty()
                        || k.to_lowercase().contains(&q)
                        || t.desc.as_deref().unwrap_or("").to_lowercase().contains(&q))
            })
            .map(|(i, (k, t))| {
                let d = t.desc.clone().unwrap_or_default();
                (i, d.split('：').next().unwrap_or(k).to_string())
            })
            .collect()
    }

    fn apply_overrides(&self, t: &render::Tpl) -> render::Tpl {
        let mut t = t.clone();
        t.bar = self.bar;
        t.ratio = self.ratio;
        t.logo_pos = self.logo_pos.clone();
        t.color = format!("{},{},{}", self.color[0], self.color[1], self.color[2]);
        t.radius = Some(self.radius);
        t.off_model = Some(self.off_model);
        t.off_param = Some(self.off_param);
        t.off_sub = Some(self.off_sub);
        t.off_logo = Some(self.off_logo);
        t.scale_model = Some(self.scale_model);
        t.scale_param = Some(self.scale_param);
        t.scale_sub = Some(self.scale_sub);
        t.scale_logo = Some(self.scale_logo);
        // 注意：Tpl.font 是历史保留字段，渲染层从不读取，所以这里不再写入（避免存出死字段）
        t.brand = self.brand.clone();
        t.logo_style = Some(self.logo_style.clone());
        // 色卡参数只对带色卡的模板生效，避免把色卡带到普通模板上
        if t.palette_n.is_some() {
            t.palette_n = Some(self.palette_n.max(1));
            t.palette_shape = Some(self.palette_shape.clone());
            t.palette_label = Some(self.palette_label.clone());
        } else {
            t.palette_n = None;
            t.palette_shape = None;
            t.palette_label = None;
        }
        // 海报文案 / 装饰同理：只对海报模板生效
        if t.poster_layout.is_some() {
            t.poster_title = Some(self.poster_title.clone());
            t.poster_subtitle = Some(self.poster_subtitle.clone());
            t.poster_footer = Some(self.poster_footer.clone());
            t.poster_deco = Some(self.poster_deco.clone());
        } else {
            t.poster_title = None;
            t.poster_subtitle = None;
            t.poster_footer = None;
            t.poster_deco = None;
        }
        // 显示项跟着右栏开关走，否则「存为我的模板」会把勾选结果丢掉
        t.show = self.show.to_csv();
        t
    }

    fn template_at(&self, i: usize) -> Option<render::Tpl> {
        self.templates.get(i).map(|(_, t)| t.clone())
    }

    /// 当前模板下哪些右栏控件真正生效（不生效的置灰）
    fn caps(&self) -> Caps {
        caps_of(&self.template_at(self.tpl_idx).unwrap_or_default())
    }

    /// 切换模板：同步右栏参数、左栏模块与重绘标记
    fn set_tpl(&mut self, idx: usize) {
        if idx >= self.templates.len() {
            return;
        }
        self.tpl_idx = idx;
        self.sync_params_from_tpl();
        self.sync_module();
        self.dirty = true;
        self.settings_dirty = true;
    }

    /// 模块由选中模板派生（模板 → 模块单向），保证左栏列表与选中项始终一致
    fn sync_module(&mut self) {
        if let Some((k, _)) = self.templates.get(self.tpl_idx) {
            self.module = tpl_module(k).to_string();
        }
    }

    /// 切到指定模块：选中该模块的第一个模板
    fn set_module(&mut self, m: &str) {
        if let Some(i) = self.templates.iter().position(|(k, _)| tpl_module(k) == m) {
            self.set_tpl(i);
        }
    }

    /// 为当前照片批量生成 37 个模板缩略图（300×200 小图渲染，约 0.5–1 s，之后缓存）
    /// 影响缩略图的参数签名（变了就重建）
    /// 读 EXIF 后套用手动覆写（空白项继续沿用原 EXIF）
    fn cur_snap(&self) -> Snap {
        Snap {
            tpl_idx: self.tpl_idx,
            bar: self.bar,
            ratio: self.ratio,
            logo_pos: self.logo_pos.clone(),
            color: self.color,
            show: [self.show.model, self.show.logo, self.show.params, self.show.lens,
                   self.show.author, self.show.date, self.show.gps],
            off_model: self.off_model,
            off_param: self.off_param,
            off_sub: self.off_sub,
            off_logo: self.off_logo,
            scale_model: self.scale_model,
            scale_param: self.scale_param,
            scale_sub: self.scale_sub,
            scale_logo: self.scale_logo,
            edit_target: self.edit_target,
            font_name: self.font_name.clone(),
            palette_n: self.palette_n,
            palette_shape: self.palette_shape.clone(),
            palette_label: self.palette_label.clone(),
            poster_title: self.poster_title.clone(),
            poster_subtitle: self.poster_subtitle.clone(),
            poster_footer: self.poster_footer.clone(),
            poster_deco: self.poster_deco.clone(),
            radius: self.radius,
            brand: self.brand.clone(),
            logo_style: self.logo_style.clone(),
        }
    }

    fn restore_snap(&mut self, s: Snap) {
        self.hist_lock = true;
        self.tpl_idx = s.tpl_idx.min(self.templates.len().saturating_sub(1));
        self.sync_module();
        self.bar = s.bar;
        self.ratio = s.ratio;
        self.logo_pos = s.logo_pos;
        self.color = s.color;
        self.show.model = s.show[0];
        self.show.logo = s.show[1];
        self.show.params = s.show[2];
        self.show.lens = s.show[3];
        self.show.author = s.show[4];
        self.show.date = s.show[5];
        self.show.gps = s.show[6];
        self.off_model = s.off_model;
        self.off_param = s.off_param;
        self.off_sub = s.off_sub;
        self.off_logo = s.off_logo;
        self.scale_model = s.scale_model;
        self.scale_param = s.scale_param;
        self.scale_sub = s.scale_sub;
        self.scale_logo = s.scale_logo;
        self.palette_n = s.palette_n;
        self.palette_shape = s.palette_shape;
        self.palette_label = s.palette_label;
        self.poster_title = s.poster_title;
        self.poster_subtitle = s.poster_subtitle;
        self.poster_footer = s.poster_footer;
        self.poster_deco = s.poster_deco;
        self.radius = s.radius;
        self.brand = s.brand;
        self.logo_style = s.logo_style;
        self.edit_target = s.edit_target;
        self.font_name = s.font_name;
        self.apply_font();
        self.dirty = true;
        self.settings_dirty = true;
    }

    /// 内容变化时记录快照；500ms 内的连续变化（拖滑条）合并成一条
    fn track(&mut self) {
        if self.hist_lock {
            self.hist_lock = false;
            return;
        }
        let s = self.cur_snap();
        if self.hist.get(self.hist_at).map(|h| h == &s).unwrap_or(false) {
            return;
        }
        let merge = self.hist_last.map(|t| t.elapsed().as_millis() < 500).unwrap_or(false)
            && !self.hist.is_empty();
        if merge {
            self.hist[self.hist_at] = s;
        } else {
            if self.hist_at + 1 < self.hist.len() {
                self.hist.truncate(self.hist_at + 1);
            }
            self.hist.push(s);
            if self.hist.len() > 100 {
                self.hist.remove(0);
            }
            self.hist_at = self.hist.len() - 1;
        }
        self.hist_last = Some(std::time::Instant::now());
    }

    fn undo(&mut self) {
        if self.hist_at > 0 {
            self.hist_at -= 1;
            let s = self.hist[self.hist_at].clone();
            self.restore_snap(s);
        }
    }

    fn redo(&mut self) {
        if self.hist_at + 1 < self.hist.len() {
            self.hist_at += 1;
            let s = self.hist[self.hist_at].clone();
            self.restore_snap(s);
        }
    }

}

include!("panels/topbar.rs");
include!("panels/sidebar_left.rs");
include!("panels/sidebar_right.rs");
include!("panels/canvas.rs");
include!("cache.rs");
include!("export.rs");

impl eframe::App for App {
    /// 面板之间的缝隙露出的是窗口清除色，必须跟主题走，否则浅色主题下是一道黑缝
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = pal(self.dark).bg;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // ---------------- 键盘快捷键（支持设置中全部自定义） ----------------
        let typing = ctx.memory(|m| m.focused().is_some()) || self.recording_shortcut.is_some();
        let sc = self.shortcuts.clone();
        let (space, back, fwd, up, down, cf, co, ce, cz, cy, tab, cd, del_k, rot_k, c1, c2, c3) = ctx.input(|i| {
            let redo_extra = sc.redo == ShortcutAction::Redo.default_binding()
                && i.modifiers.command
                && i.modifiers.shift
                && i.key_pressed(egui::Key::Z);
            let del_extra = sc.collage_delete == ShortcutAction::CollageDelete.default_binding()
                && !i.modifiers.command
                && !i.modifiers.alt
                && i.key_pressed(egui::Key::Backspace);
            (
                sc.compare_orig.down(i),
                sc.prev_photo.pressed(i),
                sc.next_photo.pressed(i),
                sc.prev_tpl.pressed(i),
                sc.next_tpl.pressed(i),
                sc.search_tpl.pressed(i),
                sc.open_folder.pressed(i),
                sc.export.pressed(i),
                sc.undo.pressed(i),
                sc.redo.pressed(i) || redo_extra,
                sc.immersive.pressed(i),
                sc.collage_dup_text.pressed(i),
                sc.collage_delete.pressed(i) || del_extra,
                sc.collage_rotate.pressed(i),
                sc.mode_frame.pressed(i),
                sc.mode_collage.pressed(i),
                sc.mode_develop.pressed(i),
            )
        });
        if !typing {
            if cz {
                match self.mode {
                    WorkspaceMode::Collage => {
                        if self.collage.undo() { self.show_toast("已撤销"); }
                    }
                    WorkspaceMode::Develop => {
                        if self.develop.undo() { self.show_toast("已撤销修图"); }
                    }
                    WorkspaceMode::Frame => self.undo(),
                }
            }
            if cy {
                match self.mode {
                    WorkspaceMode::Collage => {
                        if self.collage.redo() { self.show_toast("已重做"); }
                    }
                    WorkspaceMode::Develop => {
                        if self.develop.redo() { self.show_toast("已重做修图"); }
                    }
                    WorkspaceMode::Frame => self.redo(),
                }
            }
            if tab {
                self.immersive = !self.immersive;
            }
            if self.mode == WorkspaceMode::Collage {
                if cd && self.collage.duplicate_selected_text() {
                    self.show_toast("已复制文字图层");
                }
                if del_k {
                    if self.collage.delete_selected_text() {
                        self.show_toast("已删除文字图层");
                    } else if self.collage.selected < self.collage.slots.len() {
                        self.collage.clear_slot(self.collage.selected);
                    }
                }
                if rot_k && self.collage.selected_text.is_none() {
                    self.collage.rotate_slot(self.collage.selected);
                }
            }
            if c1 {
                self.mode = WorkspaceMode::Frame;
            }
            if c2 {
                self.mode = WorkspaceMode::Collage;
            }
            if c3 {
                self.mode = WorkspaceMode::Develop;
            }
            if co {
                self.open_folder_for_current_mode();
            }
            if ce {
                match self.mode {
                    WorkspaceMode::Collage => self.do_export_collage(ctx),
                    WorkspaceMode::Develop => self.do_export_develop(ctx, false),
                    WorkspaceMode::Frame => {
                        if self.export_job.is_none() {
                            self.do_export(false);
                        }
                    }
                }
            }
        }

        // 拖放：文件夹 → 整目录；图片 → 单张
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(path) = dropped.first().and_then(|f| f.path.clone()) {
            let exts = ["jpg", "jpeg", "png", "webp", "tif", "tiff", "nef", "nrw", "dng", "arw", "cr2", "raf", "orf", "rw2", "pef"];
            let fext = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            if path.is_dir() {
                let fs = scan_dir(&path);
                let n = fs.len();
                if self.mode == WorkspaceMode::Collage {
                    self.collage.set_files(fs);
                    if n == 0 {
                        self.show_toast("拖入的文件夹没有支持的照片");
                    } else {
                        self.show_toast(format!("拼图工作台已载入 {} 张照片", n));
                    }
                } else if self.mode == WorkspaceMode::Develop {
                    self.develop.set_files(fs);
                    if n == 0 {
                        self.show_toast("拖入的文件夹没有支持的照片或 NEF/RAW");
                    } else {
                        self.show_toast(format!("修图工作台已载入 {} 张照片", n));
                    }
                } else {
                    self.files = fs;
                    self.file_idx = 0;
                    self.zoom = 1.0;
                    self.reset_caches();
                    if n == 0 {
                        self.show_toast("拖入的文件夹没有支持的照片");
                    } else {
                        self.show_toast(format!("相框工作台已载入 {} 张照片", n));
                    }
                    self.dirty = true;
                    self.settings_dirty = true;
                }
            } else if fext == "gsc" {
                self.load_collage_project(&path);
            } else if fext == "ttf" || fext == "otf" {
                // 拖进来字体文件 → 自动导入 fonts/ 并切换
                let dir = fonts_dir();
                let copied = path
                    .file_name()
                    .map(|fname| std::fs::copy(&path, dir.join(fname)).is_ok())
                    .unwrap_or(false);
                if copied {
                    self.fonts = build_font_list();
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !stem.is_empty() {
                        if let Some(f) = self.fonts.iter().find(|f| {
                            let k = f.name.to_ascii_lowercase();
                            k.contains(&stem) || stem.contains(&k)
                        }) {
                            self.font_name = f.name.clone();
                        }
                    }
                    self.apply_font();
                    self.status = format!("已导入字体「{}」 · 共 {} 个可选", self.font_name, self.fonts.len());
                } else {
                    self.status = "字体导入失败（文件被占用或没有权限）".into();
                }
            } else {
                let ok = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| exts.contains(&s.to_lowercase().as_str()))
                    .unwrap_or(false);
                if ok {
                    let img_paths: Vec<PathBuf> = dropped
                        .iter()
                        .filter_map(|f| f.path.clone())
                        .filter(|p| {
                            p.extension()
                                .and_then(|s| s.to_str())
                                .map(|s| exts.contains(&s.to_lowercase().as_str()))
                                .unwrap_or(false)
                        })
                        .collect();
                    if img_paths.len() > 1 {
                        if self.mode == WorkspaceMode::Collage {
                            let start = self.collage.files.len();
                            for ip in &img_paths {
                                self.collage.files.push(ip.clone());
                            }
                            self.collage.files_generation = self.collage.files_generation.wrapping_add(1);
                            self.collage.push_undo();
                            for idx in start..self.collage.files.len() {
                                if !self.collage.put_in_empty(idx) {
                                    break;
                                }
                            }
                            self.show_toast(format!("拼图工作台已批量拖入 {} 张照片", img_paths.len()));
                        } else if self.mode == WorkspaceMode::Develop {
                            let n = img_paths.len();
                            self.develop.set_files(img_paths.clone());
                            self.show_toast(format!("修图工作台已批量拖入 {} 张照片", n));
                        } else {
                            self.files = img_paths.clone();
                            self.file_idx = 0;
                            self.zoom = 1.0;
                            self.reset_caches();
                            self.show_toast(format!("相框工作台已批量拖入 {} 张照片 · 可点「导出全部」", img_paths.len()));
                        }
                    } else if self.mode == WorkspaceMode::Develop {
                        self.develop.set_files(vec![path.clone()]);
                        self.show_toast(format!(
                            "修图已打开 {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ));
                    } else if self.mode == WorkspaceMode::Collage {
                        let idx = self.collage.files.len();
                        self.collage.files.push(path.clone());
                        self.collage.files_generation = self.collage.files_generation.wrapping_add(1);
                        self.collage.push_undo();
                        self.collage.put_in_empty(idx);
                        self.show_toast(format!(
                            "拼图已加入 {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ));
                    } else {
                        self.files = vec![path.clone()];
                        self.file_idx = 0;
                        self.zoom = 1.0;
                        self.reset_caches();
                        self.show_toast(format!(
                            "已打开 {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ));
                    }
                    self.dirty = true;
                    self.settings_dirty = true;
                }
            }
        }
        if cf {
            self.filter_focus = true;
        }
        // 输入框有焦点时让空格正常输入
        self.show_raw = space && !typing;
        if !typing {
            if self.mode == WorkspaceMode::Develop {
                if back && self.develop.file_idx > 0 {
                    self.develop.select_idx(self.develop.file_idx - 1);
                }
                if fwd && self.develop.file_idx + 1 < self.develop.files.len() {
                    self.develop.select_idx(self.develop.file_idx + 1);
                }
            } else {
                if back && self.file_idx > 0 {
                    self.file_idx -= 1;
                    self.dirty = true;
                }
                if fwd && self.file_idx + 1 < self.files.len() {
                    self.file_idx += 1;
                    self.dirty = true;
                }
            }
            if up || down {
                // 只在左栏当前可见的列表里上下移动（尊重模块与搜索）
                let items = self.tpl_filtered();
                if !items.is_empty() {
                    let step = if down { 1isize } else { -1 };
                    let next = match items.iter().position(|(i, _)| *i == self.tpl_idx) {
                        Some(p) => ((p as isize + step).rem_euclid(items.len() as isize)) as usize,
                        None => 0,
                    };
                    self.set_tpl(items[next].0);
                }
            }
        }

        // 自动化截图
        if let Some(path) = self.shot_path.clone() {
            self.shot_frame += 1;
            ctx.request_repaint();
            if self.shot_frame == 25 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let shot = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let (w, h) = (img.width() as u32, img.height() as u32);
                let mut buf: Vec<u8> = Vec::with_capacity((w * h * 3) as usize);
                for px in img.pixels.iter() { buf.push(px.r()); buf.push(px.g()); buf.push(px.b()); }
                if let Some(rgb) = RgbImage::from_raw(w, h, buf) { let _ = rgb.save(&path); }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        self.poll_export(ctx);
        // 拼图后台导出完成后回传的消息
        let pending_msg = {
            let mut m = self.collage_status.lock().unwrap();
            if !m.is_empty() {
                let msg = m.clone();
                m.clear();
                Some(msg)
            } else {
                None
            }
        };
        if let Some(msg) = pending_msg {
            self.show_toast(msg);
        }
        if self.settings_dirty && self.last_save.elapsed().as_millis() > 500 {
            self.save_settings();
            self.settings_dirty = false;
            self.last_save = std::time::Instant::now();
        }
        let p = pal(self.dark);
        if self.theme_applied != Some(self.dark) {
            let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
            v.panel_fill = p.bg;
            v.window_fill = p.surface;
            v.override_text_color = Some(p.txt);
            v.widgets.noninteractive.bg_fill = p.surface;
            v.widgets.inactive.weak_bg_fill = p.card;
            // 滑条轨道用单独的中间色（与卡片同色会"消失"）
            v.widgets.inactive.bg_fill = p.track;
            v.widgets.hovered.bg_fill = p.track;
            v.widgets.hovered.bg_fill = ACCENT.gamma_multiply(0.8);
            v.widgets.active.bg_fill = ACCENT;
            // 分隔线 / 滚动条 / 输入框底色统一跟主题，避免浅色下冒出深灰条
            v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.line);
            v.widgets.inactive.bg_stroke = egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT);
            v.widgets.hovered.bg_stroke = egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT);
            v.widgets.active.bg_stroke = egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT);
            v.extreme_bg_color = p.bg;
            v.faint_bg_color = p.card;
            v.window_stroke = egui::Stroke::new(1.0_f32, p.line);
            v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
            // 分隔线用主题线色（默认深色在浅色主题下会像一道黑缝）
            v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.line);
            ctx.set_visuals(v);
            self.theme_applied = Some(self.dark);
            // 滚动条改用 solid 风格：handle 取 bg_fill（跟主题），floating 会取 fg_stroke 变深灰
            ctx.style_mut(|st| st.spacing.scroll = egui::style::ScrollStyle::solid());

        }

        if std::env::var("YK_EXPORT").is_ok() && !self.files.is_empty() && self.export_job.is_none()
            && !self.status.starts_with("开始导出") && !self.status.starts_with("已导出")
            && self.status != "没有可导出的照片" && !self.export_done_flag {
            self.export_done_flag = true;
            if self.mode == WorkspaceMode::Collage {
                self.do_export_collage(ctx);
            } else {
                let only = std::env::var("YK_EXPORT_CUR").is_ok();
                self.do_export(only);
            }
        }

        // 切换照片时复位缩放与平移
        if self.file_idx != self.last_file_idx {
            self.last_file_idx = self.file_idx;
            self.zoom = 1.0;
            self.pan = egui::Vec2::ZERO;
        }

        self.ui_topbar(ctx, p);
        if !self.immersive {
            self.ui_left(ctx, p);
            self.ui_right(ctx, p);
        }

        // 参数有变化就记一条撤销点
        if self.dirty {
            self.track();
        }

        if !self.immersive {
            self.ui_bottom(ctx, p);
        }
        self.ui_canvas(ctx, p);
        self.ui_perf_overlay(ctx, p);
        self.ui_settings_dialog(ctx, p);
        self.ui_toast(ctx, p);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.settings_dirty {
            self.save_settings();
            self.settings_dirty = false;
        }
        if self.clear_cache_on_exit {
            let _ = clear_disk_cache(&std::collections::HashSet::new());
            if !is_using_custom_cache_dir() {
                let _ = std::fs::remove_dir(cache_dir_path());
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([1000.0, 660.0])
        .with_decorations(false)
        .with_transparent(false)
        .with_title("拾光室");
    if let Some(ic) = load_icon() {
        vp = vp.with_icon(ic);
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        "拾光室",
        options,
        Box::new(move |cc| {
            let st = load_settings();
            let mut app = App::new(cc);
            // 模板派生的参数（尺寸 / 配色 / 标识 / 显示项）必须按选中模板同步，
            // 否则首帧会拿 templates[0] 的值去渲染上次的模板
            app.sync_params_from_tpl();
            if std::env::var("YK_FORCE_TPL").is_ok() {
                app.auto_fit_for = None;
            } else {
                app.apply_font();

                // 切模板会重置自由排版，但重启不该丢掉上次的微调
                app.off_model = st.off_model;
                app.off_param = st.off_param;
                app.off_sub = st.off_sub;
                app.off_logo = st.off_logo;
                app.scale_model = st.scale_model;
                app.scale_param = st.scale_param;
                app.scale_sub = st.scale_sub;
                app.scale_logo = st.scale_logo;
        // 尺寸 / 配色 / 标识位置的调整也跨次恢复（旧设置文件里没有这些字段就跳过，不覆盖模板默认值）
        if let Some(v) = st.bar { app.bar = v; }
        if let Some(v) = st.ratio { app.ratio = v; }
        if let Some(v) = st.radius { app.radius = v; }
        if let Some(v) = st.color { app.color = v; }
        if let Some(v) = &st.logo_pos { app.logo_pos = v.clone(); }
        if let Some(v) = &st.brand { app.brand = v.clone(); }
        if let Some(v) = &st.logo_style { app.logo_style = v.clone(); }
            }
            if let Some(dir) = args.first() {
                let p = PathBuf::from(dir);
                if p.is_dir() {
                    app.files = scan_dir(&p);
                    app.dirty = true;
                }
            }
            Ok(Box::new(app))
        }),
    )
}
