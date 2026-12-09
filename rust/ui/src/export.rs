// 导出链路：原子防重名占位、编码错误传递、三档 EXIF 策略、可控并发线程池、准确进度与取消统计、安全还原。

/// 原子占位生成不重名的输出路径（使用 create_new 杜绝并行导出同名覆盖）
pub fn reserve_unique_out(dir: &std::path::Path, base: &str, ext: &str) -> Result<std::path::PathBuf, String> {
    let _ = std::fs::create_dir_all(dir);
    for i in 1..10000u32 {
        let name = if i == 1 {
            format!("{}.{}", base, ext)
        } else {
            format!("{}-{}.{}", base, i, ext)
        };
        let p = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("无法创建输出文件 {}: {}", p.display(), e)),
        }
    }
    let fallback = dir.join(format!("{}-{}.{}", base, std::process::id(), ext));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&fallback)
        .map_err(|e| format!("无法创建输出文件 {}: {}", fallback.display(), e))?;
    Ok(fallback)
}

/// 兼容旧签名（仅在非并发估算路径名时使用）
#[allow(dead_code)]
fn uniq_out(dir: &std::path::Path, base: &str, ext: &str) -> std::path::PathBuf {
    reserve_unique_out(dir, base, ext).unwrap_or_else(|_| dir.join(format!("{}.{}", base, ext)))
}

/// 先写临时文件再替换已占位的目标文件，确保中途失败不留半截损坏图
pub fn write_reserved_atomic(dst: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = dst.with_extension(format!(
        "{}.tmp",
        dst.extension().and_then(|s| s.to_str()).unwrap_or("out")
    ));
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(dst);
        return Err(format!("写入临时文件失败: {}", e));
    }
    // Windows 上 rename 覆盖已有占位文件需先删除空占位
    let _ = std::fs::remove_file(dst);
    if let Err(e) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("提交成品文件失败: {}", e));
    }
    Ok(())
}

/// 按导出设置编码：可选最长边缩放 + JPG/PNG + 三档 EXIF 元数据策略
/// `exif_mode`: 0 = 隐私模式（全部剥离），1 = 保留摄影信息（去 GPS），2 = 完整保留（默认）
fn encode_out(
    img: &RgbImage,
    fmt: &str,
    q: u8,
    max_side: u32,
    src_path: &std::path::Path,
    exif_mode: u8,
    cs: gleam_core::icc::OutputColorSpace,
) -> Result<(Vec<u8>, u32, u32), String> {
    let long = img.width().max(img.height());
    let scaled: Option<RgbImage> = if max_side > 0 && long > max_side {
        let k = max_side as f32 / long as f32;
        let w = ((img.width() as f32 * k).round() as u32).max(1);
        let h = ((img.height() as f32 * k).round() as u32).max(1);
        Some(image::imageops::resize(img, w, h, image::imageops::FilterType::Lanczos3))
    } else {
        None
    };
    let src = scaled.as_ref().unwrap_or(img);
    // 色彩管理：保持原图色域时零转换；否则按目标色域经 moxcms 16-bit 精确映射
    let keep = cs == gleam_core::icc::OutputColorSpace::KeepOriginal;
    let converted = if keep {
        None
    } else {
        let src_icc = gleam_core::icc::read_icc_raw(src_path);
        Some(gleam_core::icc::convert_rgb8(src, src_icc.as_deref(), cs))
    };
    let src: &RgbImage = match &converted {
        Some((i, _)) => i,
        None => src,
    };
    let (ew, eh) = (src.width(), src.height());
    let mut buf: Vec<u8> = Vec::new();
    if fmt == "png" {
        use image::ImageEncoder;
        let enc = image::codecs::png::PngEncoder::new_with_quality(
            &mut buf,
            image::codecs::png::CompressionType::Default,
            image::codecs::png::FilterType::Adaptive,
        );
        enc.write_image(src.as_raw(), ew, eh, image::ExtendedColorType::Rgb8)
            .map_err(|e| format!("PNG 编码失败: {}", e))?;
    } else {
        use image::codecs::jpeg::JpegEncoder;
        let mut enc = JpegEncoder::new_with_quality(&mut buf, q);
        enc.encode_image(src)
            .map_err(|e| format!("JPEG 编码失败: {}", e))?;
    }
    // 写回 ICC：转换过就用目标色域 profile，否则透传原图配置（JPEG/PNG 自动重编，跨格式不丢）
    match &converted {
        Some((_, Some(bytes))) => {
            buf = gleam_core::icc::attach_icc_raw(buf, bytes, fmt);
        }
        Some((_, None)) => {}
        None => {
            if let Some(ic) = gleam_core::icc::read_icc(src_path) {
                buf = gleam_core::icc::attach_icc(buf, &ic, fmt);
            }
        }
    }
    if exif_mode > 0 {
        if let Some(tiff) = exif_write::read_exif(src_path) {
            buf = exif_write::attach_with_mode(buf, &tiff, fmt, exif_mode == 1);
        }
    }
    Ok((buf, ew, eh))
}

enum ExportMsg {
    Tick(usize, String),
    Done(usize, usize, usize, String, std::path::PathBuf),
}

struct ExportJob {
    rx: std::sync::mpsc::Receiver<ExportMsg>,
    done: usize,
    cur: String,
    t0: std::time::Instant,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl App {
    /// 解析本次导出目录：开启默认目录且有效时直接用，否则弹窗让用户选择
    pub fn pick_export_dir(&self) -> Option<std::path::PathBuf> {
        if let Ok(d) = std::env::var("YK_EXPORT") {
            return Some(PathBuf::from(d));
        }
        if self.use_default_export_dir && !self.default_export_dir.trim().is_empty() {
            let p = PathBuf::from(self.default_export_dir.trim());
            if p.is_dir() || std::fs::create_dir_all(&p).is_ok() {
                return Some(p);
            }
        }
        rfd::FileDialog::new().set_title("选择导出目录").pick_folder()
    }

    fn restore_all(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
        let out = dir.join("还原");
        let _ = std::fs::create_dir_all(&out);
        let mut n_full = 0usize;
        let mut n_crop = 0usize;
        for f in scan_dir(&dir) {
            let Ok(data) = std::fs::read(&f) else { continue };
            let stem = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
            // ① 内嵌原图：原子防重名写出原始字节
            if let Some(r) = embed::restore(&data) {
                let ext = if r.ext.is_empty() { "jpg".to_string() } else { r.ext.clone() };
                if let Ok(dst) = reserve_unique_out(&out, &stem, &ext) {
                    if write_reserved_atomic(&dst, &r.original).is_ok() {
                        n_full += 1;
                    }
                }
                continue;
            }
            // ② 裁切索引：解码成品，裁掉边框并原子写出
            if let Some((idx, jlen)) = embed::read_crop(&data) {
                if let Ok(dynimg) = image::load_from_memory(&data[..jlen]) {
                    let img = dynimg.to_rgb8();
                    let restored = embed::crop_original(&img, &idx);
                    if let Ok(mut bytes) = jpeg_bytes_checked(&restored) {
                        if let Some(tiff) = exif_write::extract_exif(&data[..jlen]) {
                            bytes = exif_write::attach(bytes, &tiff, "jpg");
                        }
                        if let Ok(dst) = reserve_unique_out(&out, &format!("{}_cropped", stem), "jpg") {
                            if write_reserved_atomic(&dst, &bytes).is_ok() {
                                n_crop += 1;
                            }
                        }
                    }
                }
            }
        }
        let total = n_full + n_crop;
        let msg = if total > 0 {
            format!("已还原 {} 张原图（内嵌 {} · 裁切 {}）→ {}", total, n_full, n_crop, out.display())
        } else {
            "没有找到可还原的成品图（仅「内嵌」或「裁切」模式导出的成品支持还原）".to_string()
        };
        self.show_toast(msg);
    }

    fn do_export(&mut self, only_current: bool) {
        if self.export_job.is_some() {
            self.show_toast("已有导出任务正在进行中");
            return;
        }
        let Some(dir) = self.pick_export_dir() else { return };
        let Some(tpl) = self.template_at(self.tpl_idx) else { return };
        let tpl = self.apply_overrides(&tpl);
        let files: Vec<PathBuf> = if only_current {
            self.files.get(self.file_idx).cloned().into_iter().collect()
        } else {
            self.files.clone()
        };
        if files.is_empty() {
            self.show_toast("没有可导出的照片");
            return;
        }
        let total = files.len();
        let exif_mode = self.exif_mode;
        let cs = gleam_core::icc::OutputColorSpace::from_key(&self.output_color_space);
        // 隐私模式下强制禁用内嵌原图，避免原文件字节泄露 GPS
        let mode = if exif_mode == 0 && self.restore_mode == 2 { 0 } else { self.restore_mode };
        let concurrency = self.export_concurrency.clamp(1, 16);
        let out_fmt = self.out_format.clone();
        let quality = self.quality;
        let max_side = self.max_side;
        let tpl_name = self.templates[self.tpl_idx].0.clone();
        let bold = self.ctx_render.bold.clone();
        let reg = self.ctx_render.reg.clone();
        let logo_dir = self.ctx_render.logo_dir.clone();
        let show = self.show.clone();
        let ov = (
            self.ov_model.clone(),
            self.ov_params.clone(),
            self.ov_artist.clone(),
            self.ov_gps.clone(),
        );
        self.ctx_render.show = self.show.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_t = cancel.clone();

        std::thread::spawn(move || {
            use rayon::prelude::*;
            use std::sync::atomic::{AtomicUsize, Ordering};
            let ctx = render::Ctx { bold, reg, logo_dir, show };
            let done = AtomicUsize::new(0);
            let ok_cnt = AtomicUsize::new(0);
            let cancel_cnt = AtomicUsize::new(0);
            let errors: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

            let run_batch = || {
                files.par_iter().for_each(|f| {
                    if cancel_t.load(Ordering::Relaxed) {
                        cancel_cnt.fetch_add(1, Ordering::Relaxed);
                        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                        let _ = tx.send(ExportMsg::Tick(n, "已取消".into()));
                        return;
                    }
                    let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let r = (|| -> Result<bool, String> {
                        let img = load_rgb(f).ok_or_else(|| "图片解码失败".to_string())?;
                        if cancel_t.load(Ordering::Relaxed) {
                            return Ok(false);
                        }
                        let mut m = meta::read(&f.to_string_lossy());
                        m.ov_model = nz(&ov.0);
                        m.ov_params = nz(&ov.1);
                        m.ov_artist = nz(&ov.2);
                        m.ov_gps = nz(&ov.3);
                        let out = render::render(&img, &m, &tpl, &ctx);
                        if cancel_t.load(Ordering::Relaxed) {
                            return Ok(false);
                        }
                        let stem = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                        let dst = reserve_unique_out(&dir, &format!("{}_framed", stem), &out_fmt)?;
                        let bytes = match mode {
                            2 => {
                                let orig = std::fs::read(f)
                                    .map_err(|e| format!("读取原图失败（无法内嵌还原）: {}", e))?;
                                let ext = f.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
                                let (enc_bytes, _, _) =
                                    encode_out(&out, &out_fmt, quality, max_side, f, exif_mode, cs)?;
                                embed::embed(&enc_bytes, &orig, &tpl_name, ext)
                            }
                            1 => {
                                let info = render::layout_info_ctx(&img, &m, &tpl, &ctx);
                                let (enc_bytes, ew, eh) =
                                    encode_out(&out, &out_fmt, quality, max_side, f, exif_mode, cs)?;
                                if info.restorable {
                                    let sx = ew as f64 / info.canvas_w.max(1) as f64;
                                    let sy = eh as f64 / info.canvas_h.max(1) as f64;
                                    let idx = embed::CropIndex {
                                        tpl: tpl_name.clone(),
                                        pad: (info.pad as f64 * sx).round() as u32,
                                        bar: (info.bar as f64 * sy).round() as u32,
                                        ox: (info.ox as f64 * sx).round() as u32,
                                        oy: (info.oy as f64 * sy).round() as u32,
                                        ow: (info.orig_w as f64 * sx).round().max(1.0) as u32,
                                        oh: (info.orig_h as f64 * sy).round().max(1.0) as u32,
                                        cw: ew,
                                        ch: eh,
                                    };
                                    embed::write_crop(&enc_bytes, &idx)
                                } else {
                                    enc_bytes
                                }
                            }
                            _ => encode_out(&out, &out_fmt, quality, max_side, f, exif_mode, cs)?.0,
                        };
                        write_reserved_atomic(&dst, &bytes)?;
                        Ok(true)
                    })();
                    match r {
                        Ok(true) => {
                            ok_cnt.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(false) => {
                            cancel_cnt.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(e) => {
                            if let Ok(mut v) = errors.lock() {
                                v.push(format!("{}: {}", name, e));
                            }
                        }
                    }
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = tx.send(ExportMsg::Tick(n, name));
                });
            };

            if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(concurrency).build() {
                pool.install(run_batch);
            } else {
                run_batch();
            }

            let ok = ok_cnt.load(Ordering::Relaxed);
            let cancelled = cancel_cnt.load(Ordering::Relaxed);
            let detail = errors.lock().map(|v| v.join("\n")).unwrap_or_default();
            let fail = errors.lock().map(|v| v.len()).unwrap_or(0);
            let _ = tx.send(ExportMsg::Done(ok, fail, cancelled, detail, dir));
        });

        self.export_job = Some(ExportJob {
            rx,
            done: 0,
            cur: String::new(),
            t0: std::time::Instant::now(),
            cancel,
        });
        self.status = format!("开始导出 {} 张（{} 并发）…", total, concurrency);
    }

    fn poll_export(&mut self, ctx: &egui::Context) {
        let mut done: Option<(usize, usize, usize, String, std::path::PathBuf)> = None;
        if let Some(job) = self.export_job.as_mut() {
            loop {
                match job.rx.try_recv() {
                    Ok(ExportMsg::Tick(n, name)) => {
                        job.done = n;
                        job.cur = name;
                    }
                    Ok(ExportMsg::Done(ok, fail, cancelled, detail, dir)) => {
                        done = Some((ok, fail, cancelled, detail, dir));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint();
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = Some((0, 0, 0, String::new(), PathBuf::new()));
                        break;
                    }
                }
            }
        }
        if let Some((ok, fail, cancelled, detail, dir)) = done {
            let secs: f32 = self
                .export_job
                .as_ref()
                .map(|j| j.t0.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            self.export_job = None;
            if !dir.as_os_str().is_empty() {
                self.last_export_dir = Some(dir);
            }
            self.last_export_errors = detail;
            let msg = if fail == 0 && cancelled == 0 {
                format!("已导出 {} 张 · {:.1}s", ok, secs)
            } else {
                format!(
                    "导出结束：成功 {} · 失败 {} · 取消 {} · {:.1}s",
                    ok, fail, cancelled, secs
                )
            };
            self.show_toast(msg);
        }
    }
}

fn jpeg_bytes_checked(img: &RgbImage) -> Result<Vec<u8>, String> {
    use image::codecs::jpeg::JpegEncoder;
    let mut buf: Vec<u8> = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, 95);
    enc.encode_image(img).map_err(|e| format!("JPEG 编码失败: {}", e))?;
    Ok(buf)
}
