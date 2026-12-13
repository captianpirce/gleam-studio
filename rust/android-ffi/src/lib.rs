//! 拾光室 · Gleam Studio — Android JNI 桥接层（libgleam_android.so）
//! 复用 gleam-core 全部影像算法（相框 / 14-bit RAW 显影 / 256 级直方图 / YCbCr+亮度降噪 / ICC+EXIF 保留）

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageReader, RgbImage};
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jint, jstring};
use jni::JNIEnv;
use serde::{Deserialize, Serialize};
use gleam_core::develop::{self, EditRecipe, LinearImage};
use gleam_core::{collage, embed, exif_orientation, exif_write, icc, meta, raw, render};

struct MobileSession {
    logo_dir: PathBuf,
    font_bold: Option<String>,
    font_reg: Option<String>,
    /// 已加载的系统字体缓存，避免每帧重复扫描 /system/fonts
    cached_ctx: Option<render::Ctx>,
    /// 当前相框工作台预览底图缓存（最高 2048px，切换照片时替换）
    frame_path: Option<PathBuf>,
    frame_rgb: Option<RgbImage>,
    /// 拼图预览照片缓存（单张降采样至 1600px，最多缓存 16 张，彻底消除拖动/调参重读盘）
    collage_cache: HashMap<String, DynamicImage>,
    /// 当前修图工作台打开的照片缓存（切换照片或收到系统内存警告时主动释放）
    dev_path: Option<PathBuf>,
    dev_rgb: Option<RgbImage>,
    dev_lin: Option<LinearImage>,
}

impl Default for MobileSession {
    fn default() -> Self {
        Self {
            logo_dir: PathBuf::new(),
            font_bold: None,
            font_reg: None,
            cached_ctx: None,
            frame_path: None,
            frame_rgb: None,
            collage_cache: HashMap::new(),
            dev_path: None,
            dev_rgb: None,
            dev_lin: None,
        }
    }
}

static SESSION: OnceLock<Mutex<MobileSession>> = OnceLock::new();

fn session() -> &'static Mutex<MobileSession> {
    SESSION.get_or_init(|| Mutex::new(MobileSession::default()))
}

fn jstr(env: &mut JNIEnv, s: JString) -> String {
    env.get_string(&s).map(|v| v.into()).unwrap_or_default()
}

fn ret_str(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|v| v.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn ret_bytes<'a>(env: &mut JNIEnv<'a>, bytes: &[u8]) -> JByteArray<'a> {
    env.byte_array_from_slice(bytes)
        .unwrap_or_else(|_| env.new_byte_array(0).expect("alloc empty byte array"))
}

fn load_rgb_oriented(path: &Path) -> Option<RgbImage> {
    let img: DynamicImage = if raw::is_raw_path(path) {
        raw::decode_raw(path)?
    } else {
        let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
        let im = reader.decode().ok()?;
        match exif_orientation(&path.to_string_lossy()) {
            2 => im.fliph(),
            3 => im.rotate180(),
            4 => im.flipv(),
            5 => im.rotate90().fliph(),
            6 => im.rotate90(),
            7 => im.rotate270().fliph(),
            8 => im.rotate270(),
            _ => im,
        }
    };
    Some(img.to_rgb8())
}

fn fit_max(src: &RgbImage, max_side: u32) -> RgbImage {
    let (w, h) = src.dimensions();
    let long = w.max(h);
    if max_side == 0 || long <= max_side {
        return src.clone();
    }
    let scale = max_side as f32 / long as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    render::resize_fast(src, nw, nh)
}

fn encode_jpeg(img: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.clamp(60, 100));
    enc.encode_image(img).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn encode_output(img: &RgbImage, format: &str, quality: u8) -> Result<(Vec<u8>, &'static str), String> {
    if format.eq_ignore_ascii_case("png") {
        let mut buf = Vec::new();
        image::write_buffer_with_format(
            &mut std::io::Cursor::new(&mut buf),
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
            image::ImageFormat::Png,
        )
        .map_err(|e| e.to_string())?;
        Ok((buf, "png"))
    } else {
        Ok((encode_jpeg(img, quality)?, "jpg"))
    }
}

fn apply_exif(buf: Vec<u8>, src_path: &Path, ext: &str, exif_mode: &str) -> Vec<u8> {
    if exif_mode.eq_ignore_ascii_case("strip") {
        return buf;
    }
    let strip_gps = exif_mode.eq_ignore_ascii_case("no_gps");
    if let Some(tiff) = exif_write::read_exif(src_path) {
        exif_write::attach_with_mode(buf, &tiff, ext, strip_gps)
    } else {
        buf
    }
}

fn get_render_ctx(sess: &mut MobileSession, show: render::Show) -> render::Ctx {
    if sess.cached_ctx.is_none() {
        sess.cached_ctx = Some(build_render_ctx(sess));
    }
    if let Some(ref c) = sess.cached_ctx {
        render::Ctx {
            bold: c.bold.clone(),
            reg: c.reg.clone(),
            logo_dir: c.logo_dir.clone(),
            show,
        }
    } else {
        render::Ctx {
            bold: None,
            reg: None,
            logo_dir: sess.logo_dir.to_string_lossy().to_string(),
            show,
        }
    }
}

fn build_render_ctx(sess: &MobileSession) -> render::Ctx {
    let load_any = |pref: &Option<String>, fallbacks: &[&str]| {
        if let Some(p) = pref {
            if let Some(f) = render::load_font(p) {
                return Some(f);
            }
        }
        for fb in fallbacks {
            if let Some(f) = render::load_font(fb) {
                return Some(f);
            }
        }
        None
    };
    let bold = load_any(
        &sess.font_bold,
        &[
            "/system/fonts/NotoSansCJK-Bold.ttc",
            "/system/fonts/NotoSansCJK-Regular.ttc",
            "/system/fonts/Roboto-Bold.ttf",
        ],
    );
    let reg = load_any(
        &sess.font_reg,
        &[
            "/system/fonts/NotoSansCJK-Regular.ttc",
            "/system/fonts/Roboto-Regular.ttf",
        ],
    );
    render::Ctx {
        bold,
        reg,
        logo_dir: sess.logo_dir.to_string_lossy().to_string(),
        show: render::Show::default(),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FrameParams {
    bar: Option<f32>,
    ratio: Option<f32>,
    radius: Option<f32>,
    color: Option<[u8; 3]>,
    brand: Option<String>,
    logo_pos: Option<String>,
    ov_model: Option<String>,
    ov_params: Option<String>,
    ov_artist: Option<String>,
    ov_gps: Option<String>,
    show_model: Option<bool>,
    show_params: Option<bool>,
    show_lens: Option<bool>,
    show_author: Option<bool>,
    show_date: Option<bool>,
    show_gps: Option<bool>,
    show_logo: Option<bool>,
    exif_mode: Option<String>,
    format: Option<String>,
    restore_mode: Option<String>,
}

fn build_frame_show(fp: &FrameParams) -> render::Show {
    let mut sh = render::Show::default();
    if let Some(v) = fp.show_model { sh.model = v; }
    if let Some(v) = fp.show_params { sh.params = v; }
    if let Some(v) = fp.show_lens { sh.lens = v; }
    if let Some(v) = fp.show_author { sh.author = v; }
    if let Some(v) = fp.show_date { sh.date = v; }
    if let Some(v) = fp.show_gps { sh.gps = v; }
    if let Some(v) = fp.show_logo { sh.logo = v; }
    sh
}

fn apply_frame_params(mut tpl: render::Tpl, p: &FrameParams) -> render::Tpl {
    if let Some(v) = p.bar { tpl.bar = v; }
    if let Some(v) = p.ratio { tpl.ratio = v; }
    if let Some(v) = p.radius { tpl.radius = Some(v); }
    if let Some(c) = p.color { tpl.color = format!("{},{},{}", c[0], c[1], c[2]); }
    if let Some(ref b) = p.brand {
        if !b.is_empty() && b != "auto" {
            tpl.brand = b.clone();
        }
    }
    if let Some(ref lp) = p.logo_pos {
        if !lp.is_empty() {
            tpl.logo_pos = lp.clone();
        }
    }
    tpl
}

fn parse_rgb_str(s: &str) -> [u8; 3] {
    let parts: Vec<u8> = s.split(',').filter_map(|x| x.trim().parse::<u8>().ok()).collect();
    if parts.len() >= 3 { [parts[0], parts[1], parts[2]] } else { [255, 255, 255] }
}

#[derive(Serialize)]
struct TplItem {
    id: String,
    name: String,
    mode: String,
    bar: f32,
    ratio: f32,
    radius: f32,
    color: [u8; 3],
}

#[derive(Serialize)]
struct PresetItem {
    name: String,
    desc: String,
    recipe: EditRecipe,
}

#[derive(Serialize)]
struct OpenDevelopResp {
    ok: bool,
    error: String,
    width: u32,
    height: u32,
    is_raw_14bit: bool,
    recipe: EditRecipe,
}

#[derive(Serialize)]
struct HistPayload {
    r: Vec<u32>,
    g: Vec<u32>,
    b: Vec<u32>,
    l: Vec<u32>,
    width: u32,
    height: u32,
}

/// 1. 初始化引擎（设置品牌徽章目录、中文字体路径，并将移动端 Rayon 线程数限制为 2 防 OOM）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    logo_dir: JString,
    font_bold: JString,
    font_reg: JString,
) -> jstring {
    let _ = rayon::ThreadPoolBuilder::new().num_threads(2).build_global();
    let ld = jstr(&mut env, logo_dir);
    let fb = jstr(&mut env, font_bold);
    let fr = jstr(&mut env, font_reg);
    if let Ok(mut s) = session().lock() {
        s.logo_dir = PathBuf::from(ld);
        s.font_bold = if fb.is_empty() { None } else { Some(fb) };
        s.font_reg = if fr.is_empty() { None } else { Some(fr) };
        s.cached_ctx = None;
    }
    ret_str(&mut env, r#"{"ok":true,"engine":"Gleam Studio Core V2.1.0"}"#)
}

/// 2. 列出所有内置相框模板（JSON 数组）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeListFrameTemplates(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let list: Vec<TplItem> = render::templates_all()
        .into_iter()
        .map(|(id, t)| TplItem {
            name: t.desc.clone().unwrap_or_else(|| id.clone()),
            id,
            mode: t.mode,
            bar: t.bar,
            ratio: t.ratio,
            radius: t.radius.unwrap_or(0.0),
            color: parse_rgb_str(&t.color),
        })
        .collect();
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
    ret_str(&mut env, &json)
}

/// 3. 列出所有 10 套内置胶片修图预设（JSON 数组）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeListDevelopPresets(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let list: Vec<PresetItem> = develop::builtin_presets()
        .into_iter()
        .map(|(name, desc, recipe)| PresetItem {
            name: name.to_string(),
            desc: desc.to_string(),
            recipe,
        })
        .collect();
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
    ret_str(&mut env, &json)
}

/// 4. 渲染相框预览（返回 JPEG 字节数组，移动端直接 BitmapFactory.decodeByteArray 显示）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeRenderFramePreview<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    photo_path: JString<'a>,
    tpl_id: JString<'a>,
    params_json: JString<'a>,
    max_side: jint,
) -> JByteArray<'a> {
    let path_str = jstr(&mut env, photo_path);
    let tid = jstr(&mut env, tpl_id);
    let pjson = jstr(&mut env, params_json);

    let path_buf = PathBuf::from(&path_str);
    let cached_base: Option<RgbImage> = session().lock().ok().and_then(|s| {
        if s.frame_path.as_ref() == Some(&path_buf) {
            s.frame_rgb.clone()
        } else {
            None
        }
    });
    let base_img = match cached_base {
        Some(img) => img,
        None => {
            let Some(raw_img) = load_rgb_oriented(&path_buf) else {
                return ret_bytes(&mut env, &[]);
            };
            let shrunk = fit_max(&raw_img, 2048);
            if let Ok(mut s) = session().lock() {
                s.frame_path = Some(path_buf.clone());
                s.frame_rgb = Some(shrunk.clone());
            }
            shrunk
        }
    };
    let preview = fit_max(&base_img, (max_side.max(480)) as u32);
    let mut m = meta::read(&path_str);
    let fp: FrameParams = serde_json::from_str(&pjson).unwrap_or_default();
    if let Some(ref v) = fp.ov_model { if !v.is_empty() { m.ov_model = Some(v.clone()); } }
    if let Some(ref v) = fp.ov_params { if !v.is_empty() { m.ov_params = Some(v.clone()); } }
    if let Some(ref v) = fp.ov_artist { if !v.is_empty() { m.ov_artist = Some(v.clone()); } }
    if let Some(ref v) = fp.ov_gps { if !v.is_empty() { m.ov_gps = Some(v.clone()); } }

    let tpls = render::templates_all();
    let tpl_base = tpls.get(&tid).cloned().unwrap_or_default();
    let tpl = apply_frame_params(tpl_base, &fp);
    let show = build_frame_show(&fp);
    let ctx = session()
        .lock()
        .map(|mut s| get_render_ctx(&mut s, show))
        .unwrap_or_else(|_| render::Ctx {
            bold: None,
            reg: None,
            logo_dir: String::new(),
            show: render::Show::default(),
        });
    let rendered = render::render(&preview, &m, &tpl, &ctx);
    let bytes = encode_jpeg(&rendered, 90).unwrap_or_default();
    ret_bytes(&mut env, &bytes)
}

/// 5. 导出全分辨率相框成品（自动透传原图 ICC + EXIF）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeExportFrame(
    mut env: JNIEnv,
    _class: JClass,
    photo_path: JString,
    out_path: JString,
    tpl_id: JString,
    params_json: JString,
    quality: jint,
    max_side: jint,
) -> jstring {
    let path_str = jstr(&mut env, photo_path);
    let out_str = jstr(&mut env, out_path);
    let tid = jstr(&mut env, tpl_id);
    let pjson = jstr(&mut env, params_json);

    let res = (|| -> Result<(), String> {
        let full = load_rgb_oriented(Path::new(&path_str)).ok_or("读取照片失败")?;
        let scaled = if max_side > 0 { fit_max(&full, max_side as u32) } else { full };
        let mut m = meta::read(&path_str);
        let fp: FrameParams = serde_json::from_str(&pjson).unwrap_or_default();
        if let Some(ref v) = fp.ov_model { if !v.is_empty() { m.ov_model = Some(v.clone()); } }
        if let Some(ref v) = fp.ov_params { if !v.is_empty() { m.ov_params = Some(v.clone()); } }
        if let Some(ref v) = fp.ov_artist { if !v.is_empty() { m.ov_artist = Some(v.clone()); } }
        if let Some(ref v) = fp.ov_gps { if !v.is_empty() { m.ov_gps = Some(v.clone()); } }

        let tpls = render::templates_all();
        let tpl = apply_frame_params(tpls.get(&tid).cloned().unwrap_or_default(), &fp);
        let show = build_frame_show(&fp);
        let ctx = session().lock().map(|mut s| get_render_ctx(&mut s, show)).map_err(|_| "锁异常")?;
        let rendered = render::render(&scaled, &m, &tpl, &ctx);
        let fmt_str = fp.format.as_deref().unwrap_or_else(|| if out_str.ends_with(".png") { "png" } else { "jpg" });
        let (mut buf, ext) = encode_output(&rendered, fmt_str, quality.clamp(60, 100) as u8)?;
        if let Some(ic) = icc::read_icc(Path::new(&path_str)) {
            buf = icc::attach_icc(buf, &ic, ext);
        }
        let exif_mode = fp.exif_mode.as_deref().unwrap_or("keep");
        buf = apply_exif(buf, Path::new(&path_str), ext, exif_mode);
        // 可恢复导出：支持裁切索引（+~100B）与内嵌原图（逐字节无损）；完全隐私模式下自动禁用内嵌原图防 GPS 泄露
        let raw_rm = fp.restore_mode.as_deref().unwrap_or("none");
        let rm = if exif_mode == "strip" && raw_rm == "full" { "none" } else { raw_rm };
        match rm {
            "full" => {
                if let Ok(orig) = std::fs::read(&path_str) {
                    let orig_ext = Path::new(&path_str)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("jpg");
                    buf = embed::embed(&buf, &orig, &tid, orig_ext);
                }
            }
            "crop" => {
                let info = render::layout_info_ctx(&scaled, &m, &tpl, &ctx);
                if info.restorable {
                    let idx = embed::CropIndex {
                        tpl: tid.clone(),
                        pad: info.pad,
                        bar: info.bar,
                        ox: info.ox,
                        oy: info.oy,
                        ow: info.orig_w.max(1),
                        oh: info.orig_h.max(1),
                        cw: info.canvas_w,
                        ch: info.canvas_h,
                    };
                    buf = embed::write_crop(&buf, &idx);
                }
            }
            _ => {}
        }
        std::fs::write(&out_str, buf).map_err(|e| e.to_string())?;
        Ok(())
    })();

    let msg = match res {
        Ok(()) => r#"{"ok":true}"#.to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    ret_str(&mut env, &msg)
}

/// 5b. 从拾光室可恢复成品图中还原原图（自动识别内嵌原图逐字节还原 / 裁切索引裁回原图，兼容桌面端 YKFR1 格式）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeRestoreImage(
    mut env: JNIEnv,
    _class: JClass,
    in_path: JString,
    out_path_base: JString,
) -> jstring {
    let in_str = jstr(&mut env, in_path);
    let out_base = jstr(&mut env, out_path_base);

    let res = (|| -> Result<serde_json::Value, String> {
        let data = std::fs::read(&in_str).map_err(|e| format!("读取成品文件失败: {}", e))?;

        // ① 优先检查内嵌原图（逐字节 100% 无损）
        if let Some(r) = embed::restore(&data) {
            let ext = if r.ext.is_empty() { "jpg".to_string() } else { r.ext.to_lowercase() };
            let dst = format!("{}.{}", out_base, ext);
            std::fs::write(&dst, &r.original).map_err(|e| format!("写出还原原图失败: {}", e))?;
            return Ok(serde_json::json!({
                "ok": true,
                "mode": "full",
                "ext": ext,
                "path": dst,
                "tpl": r.tpl
            }));
        }

        // ② 其次检查裁切索引（解码成品 → 裁掉边框 → 保留原图 ICC + EXIF）
        if let Some((idx, jlen)) = embed::read_crop(&data) {
            let dynimg = image::load_from_memory(&data[..jlen])
                .map_err(|e| format!("解码成品图失败: {}", e))?;
            let img = dynimg.to_rgb8();
            let restored = embed::crop_original(&img, &idx);
            let mut bytes = encode_jpeg(&restored, 96)?;
            if let Some(ic) = icc::read_icc(Path::new(&in_str)) {
                bytes = icc::attach_icc(bytes, &ic, "jpg");
            }
            if let Some(tiff) = exif_write::extract_exif(&data[..jlen]) {
                bytes = exif_write::attach(bytes, &tiff, "jpg");
            }
            let dst = format!("{}.jpg", out_base);
            std::fs::write(&dst, &bytes).map_err(|e| format!("写出裁切原图失败: {}", e))?;
            return Ok(serde_json::json!({
                "ok": true,
                "mode": "crop",
                "ext": "jpg",
                "path": dst,
                "tpl": idx.tpl
            }));
        }

        Err("该图片不含拾光室可恢复信息（仅「裁切索引」或「内嵌原图」模式导出的成品支持还原）".to_string())
    })();

    let msg = match res {
        Ok(v) => v.to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    ret_str(&mut env, &msg)
}

/// 6. 打开修图照片并缓存预览底图（RAW 自动走 14-bit 线性轨，并自动恢复同级 .gs.json / .yk.json）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeOpenDevelop(
    mut env: JNIEnv,
    _class: JClass,
    photo_path: JString,
    max_side: jint,
) -> jstring {
    let path_str = jstr(&mut env, photo_path);
    let path = PathBuf::from(&path_str);
    let limit = (max_side.max(640)) as u32;

    let mut is_raw_14bit = false;
    let mut lin_preview: Option<LinearImage> = None;
    let mut rgb_preview: Option<RgbImage> = None;

    if raw::can_develop(&path) {
        if let Some(lin_full) = raw::decode_linear(&path) {
            lin_preview = Some(lin_full.downscale(limit));
            is_raw_14bit = true;
        }
    }
    if lin_preview.is_none() {
        if let Some(full) = load_rgb_oriented(&path) {
            rgb_preview = Some(fit_max(&full, limit));
        }
    }

    let (w, h) = if let Some(ref l) = lin_preview {
        (l.width, l.height)
    } else if let Some(ref r) = rgb_preview {
        r.dimensions()
    } else {
        let resp = OpenDevelopResp {
            ok: false,
            error: "解码照片失败".into(),
            width: 0,
            height: 0,
            is_raw_14bit: false,
            recipe: EditRecipe::default(),
        };
        return ret_str(&mut env, &serde_json::to_string(&resp).unwrap_or_default());
    };

    let recipe = develop::load_sidecar(&path).unwrap_or_default();
    if let Ok(mut s) = session().lock() {
        s.dev_path = Some(path);
        s.dev_rgb = rgb_preview;
        s.dev_lin = lin_preview;
    }

    let resp = OpenDevelopResp {
        ok: true,
        error: String::new(),
        width: w,
        height: h,
        is_raw_14bit,
        recipe,
    };
    ret_str(&mut env, &serde_json::to_string(&resp).unwrap_or_default())
}

/// 7. 实时渲染修图预览 + 256 级 RGB/亮度直方图
/// 返回打包格式：[4字节大端JSON长度][直方图JSON字节][JPEG预览图字节]
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeRenderDevelopPreview<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    recipe_json: JString<'a>,
) -> JByteArray<'a> {
    let rjson = jstr(&mut env, recipe_json);
    let recipe: EditRecipe = serde_json::from_str(&rjson).unwrap_or_default();

    let out_img: Option<RgbImage> = session().lock().ok().and_then(|s| {
        if let Some(ref lin) = s.dev_lin {
            Some(develop::develop_linear(lin, &recipe))
        } else {
            s.dev_rgb.as_ref().map(|rgb| develop::apply_develop(rgb, &recipe))
        }
    });

    let Some(img) = out_img else {
        return ret_bytes(&mut env, &[]);
    };
    let (hr, hg, hb, hl) = develop::compute_histogram(&img);
    let payload = HistPayload {
        r: hr.to_vec(),
        g: hg.to_vec(),
        b: hb.to_vec(),
        l: hl.to_vec(),
        width: img.width(),
        height: img.height(),
    };
    let meta_bytes = serde_json::to_vec(&payload).unwrap_or_default();
    let jpg_bytes = encode_jpeg(&img, 88).unwrap_or_default();

    let mut packet = Vec::with_capacity(4 + meta_bytes.len() + jpg_bytes.len());
    packet.extend_from_slice(&(meta_bytes.len() as u32).to_be_bytes());
    packet.extend_from_slice(&meta_bytes);
    packet.extend_from_slice(&jpg_bytes);
    ret_bytes(&mut env, &packet)
}

/// 8. 全分辨率导出修图成品（含 14-bit RAW 显影 + ICC 透传 + EXIF 写回）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeExportDevelop(
    mut env: JNIEnv,
    _class: JClass,
    photo_path: JString,
    out_path: JString,
    recipe_json: JString,
    quality: jint,
    max_side: jint,
) -> jstring {
    let path_str = jstr(&mut env, photo_path);
    let out_str = jstr(&mut env, out_path);
    let rjson = jstr(&mut env, recipe_json);
    let recipe: EditRecipe = serde_json::from_str(&rjson).unwrap_or_default();
    let p = Path::new(&path_str);

    let res = (|| -> Result<(), String> {
        let edited = if raw::can_develop(p) {
            if let Some(lin) = raw::decode_linear(p) {
                develop::develop_linear(&lin, &recipe)
            } else {
                let full = load_rgb_oriented(p).ok_or("解码照片失败")?;
                develop::apply_develop(&full, &recipe)
            }
        } else {
            let full = load_rgb_oriented(p).ok_or("解码照片失败")?;
            develop::apply_develop(&full, &recipe)
        };
        let scaled = if max_side > 0 { fit_max(&edited, max_side as u32) } else { edited };
        let fmt_str = if out_str.ends_with(".png") { "png" } else { "jpg" };
        let (mut buf, ext) = encode_output(&scaled, fmt_str, quality.clamp(60, 100) as u8)?;
        if let Some(ic) = icc::read_icc(p) {
            buf = icc::attach_icc(buf, &ic, ext);
        }
        let exif_mode = serde_json::from_str::<serde_json::Value>(&rjson)
            .ok()
            .and_then(|v| v.get("_exif_mode").and_then(|m| m.as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| "keep".to_string());
        buf = apply_exif(buf, p, ext, &exif_mode);
        std::fs::write(&out_str, buf).map_err(|e| e.to_string())?;
        Ok(())
    })();

    let msg = match res {
        Ok(()) => r#"{"ok":true}"#.to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    ret_str(&mut env, &msg)
}

/// 9. 主动释放修图 14-bit RAW 缓存（供 Android Activity onTrimMemory / 切换页面时调用防 OOM）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_GleamEngine_nativeReleaseDevelopCache(
    _env: JNIEnv,
    _class: JClass,
) {
    if let Ok(mut s) = session().lock() {
        s.dev_path = None;
        s.dev_rgb = None;
        s.dev_lin = None;
        s.frame_path = None;
        s.frame_rgb = None;
        s.collage_cache.clear();
    }
}

// ============================ 拼图工作台（阶段三） ============================

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollageSlotIn {
    #[serde(default)]
    pan: [f32; 2],
    #[serde(default = "one_f32")]
    zoom: f32,
    #[serde(default)]
    rot: u8,
}

fn one_f32() -> f32 {
    1.0
}

fn white_rgb() -> [u8; 3] {
    [255, 255, 255]
}

fn default_quality() -> u8 {
    95
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollageReq {
    layout_id: String,
    #[serde(default)]
    aspect: String,
    #[serde(default)]
    outer_pad: f32,
    #[serde(default)]
    gutter: f32,
    #[serde(default)]
    radius: f32,
    #[serde(default = "white_rgb")]
    bg: [u8; 3],
    /// 每格对应的照片路径；null 表示空格
    #[serde(default)]
    paths: Vec<Option<String>>,
    #[serde(default)]
    slots: Vec<CollageSlotIn>,
    #[serde(default)]
    max_side: u32,
    #[serde(default)]
    out_path: String,
    #[serde(default = "default_quality")]
    quality: u8,
    /// 自由文字图层（地点标注 / 配文 / 花字）
    #[serde(default)]
    texts: Vec<TextIn>,
    /// 贴纸图层（PNG 路径）
    #[serde(default)]
    stickers: Vec<StickerIn>,
    /// 导出格式："jpg" / "png"
    #[serde(default)]
    format: String,
}

fn half_f32() -> f32 {
    0.5
}

fn maxw_f32() -> f32 {
    0.88
}

fn white_rgba() -> [u8; 4] {
    [255, 255, 255, 255]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TextIn {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    text: String,
    #[serde(default = "half_f32")]
    x: f32,
    #[serde(default = "half_f32")]
    y: f32,
    #[serde(default)]
    font_name: Option<String>,
    #[serde(default)]
    font_size: f32,
    #[serde(default)]
    rotation_deg: f32,
    #[serde(default)]
    align: String,
    #[serde(default)]
    vertical: bool,
    #[serde(default)]
    letter_spacing: f32,
    #[serde(default = "one_f32")]
    line_height: f32,
    #[serde(default = "maxw_f32")]
    max_width: f32,
    #[serde(default = "white_rgba")]
    color: [u8; 4],
    /// 由 nativeTextPresets 原样回传的 style 对象
    #[serde(default)]
    style: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StickerIn {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    path: String,
    #[serde(default = "half_f32")]
    x: f32,
    #[serde(default = "half_f32")]
    y: f32,
    #[serde(default)]
    size: f32,
    #[serde(default)]
    rotation_deg: f32,
}

fn text_align_of(s: &str) -> collage::TextAlign {
    match s {
        "left" => collage::TextAlign::Left,
        "right" => collage::TextAlign::Right,
        _ => collage::TextAlign::Center,
    }
}

impl TextIn {
    fn to_layer(&self, i: usize) -> collage::CollageTextLayer {
        let id = if self.id == 0 { i as u64 + 1 } else { self.id };
        let mut l = collage::CollageTextLayer::new_default(id);
        if !self.text.is_empty() {
            l.text = self.text.clone();
        }
        l.x = self.x.clamp(0.0, 1.0);
        l.y = self.y.clamp(0.0, 1.0);
        l.font_name = self.font_name.clone();
        if self.font_size > 0.0 {
            l.font_size = self.font_size.clamp(0.01, 0.30);
        }
        l.rotation_deg = self.rotation_deg;
        l.align = text_align_of(&self.align);
        l.vertical = self.vertical;
        if self.letter_spacing > 0.0 {
            l.letter_spacing = self.letter_spacing;
        }
        if self.line_height > 0.0 {
            l.line_height = self.line_height.clamp(0.8, 2.5);
        }
        l.max_width = self.max_width.clamp(0.20, 0.98);
        l.color = self.color;
        if let Some(v) = &self.style {
            if let Ok(st) = serde_json::from_value::<collage::CollageTextStyle>(v.clone()) {
                l.style = st;
            }
        }
        l
    }
}

fn aspect_of(s: &str) -> collage::CollageAspect {
    match s {
        "portrait3x4" => collage::CollageAspect::Portrait3x4,
        "portrait4x5" => collage::CollageAspect::Portrait4x5,
        "story9x16" => collage::CollageAspect::Story9x16,
        "landscape16x9" => collage::CollageAspect::Landscape16x9,
        "longVertical" => collage::CollageAspect::LongVertical,
        "longHorizontal" => collage::CollageAspect::LongHorizontal,
        _ => collage::CollageAspect::Square1x1,
    }
}

/// 解析请求并合成一次拼图，返回 RGBA 画布（预览模式自动命中内存图片与字体缓存）
fn run_collage(req: &CollageReq, target: u32, is_preview: bool) -> Result<image::RgbaImage, String> {
    let layout = collage::layout_by_id(&req.layout_id)
        .ok_or_else(|| format!("未知版式: {}", req.layout_id))?;

    let mut cfg = collage::CollageConfig::default();
    cfg.aspect = aspect_of(&req.aspect);
    cfg.outer_pad = req.outer_pad.clamp(0.0, 20.0);
    cfg.gutter = req.gutter.clamp(0.0, 10.0);
    cfg.radius = req.radius.clamp(0.0, 20.0);
    cfg.bg_color = req.bg;
    if !req.texts.is_empty() {
        cfg.text_layers = req
            .texts
            .iter()
            .enumerate()
            .map(|(i, t)| t.to_layer(i))
            .collect();
    }
    if !req.stickers.is_empty() {
        cfg.sticker_layers = req
            .stickers
            .iter()
            .filter(|s| !s.path.is_empty())
            .enumerate()
            .map(|(i, s)| collage::CollageStickerLayer {
                id: if s.id == 0 { i as u64 + 1 } else { s.id },
                path: s.path.clone(),
                x: s.x.clamp(0.0, 1.0),
                y: s.y.clamp(0.0, 1.0),
                size: if s.size > 0.0 { s.size.clamp(0.02, 0.9) } else { 0.18 },
                rotation_deg: s.rotation_deg,
            })
            .collect();
    }

    let n = layout.slots.len();
    let mut slots: Vec<collage::CollageSlotState> = Vec::with_capacity(n);
    for i in 0..n {
        let s = req.slots.get(i);
        slots.push(collage::CollageSlotState {
            photo_idx: if req.paths.get(i).and_then(|p| p.as_ref()).is_some() {
                Some(i)
            } else {
                None
            },
            pan: s.map(|x| (x.pan[0], x.pan[1])).unwrap_or((0.0, 0.0)),
            zoom: s.map(|x| x.zoom).unwrap_or(1.0).clamp(1.0, 4.0),
            rot: s.map(|x| x.rot).unwrap_or(0) % 4,
        });
    }

    let mut owned: Vec<Option<DynamicImage>> = Vec::with_capacity(n);
    for i in 0..n {
        let path_opt = req.paths.get(i).and_then(|p| p.as_ref());
        let img = match path_opt {
            Some(path_str) if is_preview => {
                let cached = session().lock().ok().and_then(|s| s.collage_cache.get(path_str).cloned());
                if let Some(im) = cached {
                    Some(im)
                } else {
                    let loaded = load_rgb_oriented(Path::new(path_str))
                        .map(|rgb| DynamicImage::ImageRgb8(fit_max(&rgb, 1600)));
                    if let (Some(ref im), Ok(mut s)) = (&loaded, session().lock()) {
                        if s.collage_cache.len() >= 16 {
                            s.collage_cache.clear();
                        }
                        s.collage_cache.insert(path_str.clone(), im.clone());
                    }
                    loaded
                }
            }
            Some(path_str) => {
                // 按目标画布与单格占比计算单图安全解码上限，防止 9 张 24MP 原图同时驻留内存导致 OOM
                let slot_ratio = layout
                    .slots
                    .get(i)
                    .map(|sl| sl.w.max(sl.h).clamp(0.25, 1.0))
                    .unwrap_or(0.5);
                let slot_limit = ((target as f32 * slot_ratio * 1.5).round() as u32)
                    .clamp(1200, target.max(1200));
                load_rgb_oriented(Path::new(path_str))
                    .map(|rgb| DynamicImage::ImageRgb8(fit_max(&rgb, slot_limit)))
            }
            None => None,
        };
        owned.push(img);
    }
    let refs: Vec<Option<&DynamicImage>> = owned.iter().map(|o| o.as_ref()).collect();

    let resolver_ctx = {
        let mut s = session().lock().map_err(|_| "session 锁失败".to_string())?;
        get_render_ctx(&mut s, render::Show::default())
    };
    let resolver = |_name: Option<&str>| resolver_ctx.reg.clone();
    let (img, _hb) =
        collage::render_collage_full(&layout, &cfg, &slots, &refs, target, &resolver);
    Ok(img)
}

/// 10. 内置拼图版式列表（JSON 数组：id / name / group / slots）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_CollageEngine_nativeListCollageLayouts<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
) -> jstring {
    let items: Vec<serde_json::Value> = collage::builtin_layouts()
        .into_iter()
        .map(|l| {
            serde_json::json!({
                "id": l.id,
                "name": l.name,
                "group": l.group,
                "slots": l.slots.len(),
                "rects": l.slots.iter().map(|s| [s.x, s.y, s.w, s.h]).collect::<Vec<_>>(),
            })
        })
        .collect();
    ret_str(&mut env, &serde_json::Value::Array(items).to_string())
}

/// 11. 拼图预览（返回 JPEG 字节，失败返回空数组）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_CollageEngine_nativeRenderCollagePreview<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    req_json: JString<'a>,
) -> JByteArray<'a> {
    let raw = jstr(&mut env, req_json);
    let bytes = (|| -> Result<Vec<u8>, String> {
        let req: CollageReq = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let target = if req.max_side == 0 {
            1280
        } else {
            req.max_side.min(2000)
        };
        let img = run_collage(&req, target, true)?;
        encode_jpeg(&DynamicImage::ImageRgba8(img).to_rgb8(), 88)
    })();
    match bytes {
        Ok(b) => ret_bytes(&mut env, &b),
        Err(_) => ret_bytes(&mut env, &[]),
    }
}

/// 12. 拼图导出到文件（返回 JSON：ok / width / height / error）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_CollageEngine_nativeExportCollage<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    req_json: JString<'a>,
) -> jstring {
    let raw = jstr(&mut env, req_json);
    let res = (|| -> Result<(u32, u32), String> {
        let req: CollageReq = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if req.out_path.is_empty() {
            return Err("out_path 不能为空".into());
        }
        let target = if req.max_side == 0 { 4096 } else { req.max_side };
        let img = run_collage(&req, target, false)?;
        let (w, h) = (img.width(), img.height());
        let rgb = DynamicImage::ImageRgba8(img).to_rgb8();
        let fmt_str = if !req.format.is_empty() {
            req.format.as_str()
        } else if req.out_path.ends_with(".png") {
            "png"
        } else {
            "jpg"
        };
        let (buf, _ext) = encode_output(&rgb, fmt_str, req.quality.clamp(50, 100))?;
        std::fs::write(&req.out_path, buf).map_err(|e| e.to_string())?;
        Ok((w, h))
    })();
    let msg = match res {
        Ok((w, h)) => serde_json::json!({"ok": true, "width": w, "height": h}).to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    ret_str(&mut env, &msg)
}

/// 13. 文字样式预设（JSON 数组：[{name, layer}]，layer 为 core 的 CollageTextLayer 原样结构）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_CollageEngine_nativeTextPresets<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
) -> jstring {
    let items: Vec<serde_json::Value> = collage::text_style_presets()
        .into_iter()
        .map(|(name, layer)| {
            serde_json::json!({
                "name": name,
                "layer": serde_json::to_value(&layer).unwrap_or(serde_json::Value::Null),
            })
        })
        .collect();
    let msg = serde_json::Value::Array(items).to_string();
    ret_str(&mut env, &msg)
}

/// 14. 内置贴纸列表（JSON 数组：[{ch, name, group, tag}]）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_CollageEngine_nativeStickerList<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
) -> jstring {
    let items: Vec<serde_json::Value> = collage::STICKERS
        .iter()
        .map(|d| {
            serde_json::json!({
                "ch": d.ch.to_string(),
                "name": d.name,
                "group": d.group,
                "tag": d.tag,
            })
        })
        .collect();
    let msg = serde_json::Value::Array(items).to_string();
    ret_str(&mut env, &msg)
}

/// 15. 把内置贴纸字符渲染成 PNG 落盘（供贴纸网格贴到画布）
#[no_mangle]
pub extern "system" fn Java_com_gleamstudio_app_engine_CollageEngine_nativeStickerToPng<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    ch: JString<'a>,
    size: jint,
    out_path: JString<'a>,
) -> jni::sys::jboolean {
    let c = jstr(&mut env, ch);
    let out = jstr(&mut env, out_path);
    let res = (|| -> Option<()> {
        let ch0 = c.chars().next()?;
        let sz = size.clamp(32, 1024) as u32;
        let img = collage::render_sticker_rgba(ch0, sz)?;
        let mut buf: Vec<u8> = Vec::new();
        image::write_buffer_with_format(
            &mut std::io::Cursor::new(&mut buf),
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .ok()?;
        std::fs::write(&out, buf).ok()?;
        Some(())
    })();
    if res.is_some() {
        1
    } else {
        0
    }
}
