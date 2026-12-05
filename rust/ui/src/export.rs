// 导出链路：防重名、编码、后台线程、进度轮询、可恢复成品还原。

fn uniq_out(dir: &std::path::Path, base: &str, ext: &str) -> std::path::PathBuf {
    let p = dir.join(format!("{}.{}", base, ext));
    if !p.exists() {
        return p;
    }
    for i in 2..10000u32 {
        let p = dir.join(format!("{}-{}.{}", base, i, ext));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{}-{}.{}", base, std::process::id(), ext))
}

/// 按导出设置编码：可选最长边缩放 + JPG/PNG；
/// 并把原图 EXIF 完整写回成品（方向置 1、尺寸按成品修正）
fn encode_out(img: &RgbImage, fmt: &str, q: u8, max_side: u32, src_path: &std::path::Path) -> Vec<u8> {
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
    let mut buf: Vec<u8> = Vec::new();
    if fmt == "png" {
        use image::ImageEncoder;
        let enc = image::codecs::png::PngEncoder::new_with_quality(
            &mut buf,
            image::codecs::png::CompressionType::Default,
            image::codecs::png::FilterType::Adaptive,
        );
        let _ = enc.write_image(src.as_raw(), src.width(), src.height(),
                                image::ExtendedColorType::Rgb8);
    } else {
        use image::codecs::jpeg::JpegEncoder;
        let mut enc = JpegEncoder::new_with_quality(&mut buf, q);
        let _ = enc.encode_image(src);
    }
    if let Some(tiff) = exif_write::read_exif(src_path) {
        buf = exif_write::attach(buf, &tiff, fmt);
    }
    buf
}


enum ExportMsg {
    Tick(usize, String),
    Done(usize, usize, String),
}

struct ExportJob {
    rx: std::sync::mpsc::Receiver<ExportMsg>,
    done: usize,
    cur: String,
    t0: std::time::Instant,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}


impl App {
    fn restore_all(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
        let out = dir.join("还原");
        let _ = std::fs::create_dir_all(&out);
        let mut n = 0;
        for f in scan_dir(&dir) {
            let Ok(data) = std::fs::read(&f) else { continue };
            let stem = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
            // ① 内嵌原图：直接写出原始字节
            if let Some(r) = embed::restore(&data) {
                let ext = if r.ext.is_empty() { "jpg".to_string() } else { r.ext.clone() };
                if std::fs::write(out.join(format!("{}.{}", stem, ext)), &r.original).is_ok() {
                    n += 1;
                }
                continue;
            }
            // ② 裁切索引：解码成品，裁掉边框
            if let Some((idx, jlen)) = embed::read_crop(&data) {
                if let Ok(dynimg) = image::load_from_memory(&data[..jlen]) {
                    let img = dynimg.to_rgb8();
                    let restored = embed::crop_original(&img, &idx);
                    let mut bytes = jpeg_bytes(&restored);
                    // 成品里带着原图 EXIF，还原时一并带回去
                    if let Some(tiff) = exif_write::extract_exif(&data[..jlen]) {
                        bytes = exif_write::attach(bytes, &tiff, "jpg");
                    }
                    if std::fs::write(out.join(format!("{}_cropped.jpg", stem)), bytes).is_ok() {
                        n += 1;
                    }
                }
            }
        }
        self.status = if n > 0 {
            format!("还原 {} 张原图 → {}", n, out.display())
        } else {
            "没有找到可还原的成品图".to_string()
        };
    }

    fn do_export(&mut self, only_current: bool) {
        if self.export_job.is_some() {
            return;
        }
        // 自动化测试：YK_EXPORT=目录 时跳过对话框
        let dir = match std::env::var("YK_EXPORT") {
            Ok(d) => PathBuf::from(d),
            Err(_) => match rfd::FileDialog::new().pick_folder() {
                Some(d) => d,
                None => return,
            },
        };
        let Some(tpl) = self.template_at(self.tpl_idx) else { return };
        let tpl = self.apply_overrides(&tpl);
        let files: Vec<PathBuf> = if only_current {
            self.files.get(self.file_idx).cloned().into_iter().collect()
        } else {
            self.files.clone()
        };
        if files.is_empty() {
            self.status = "没有可导出的照片".into();
            return;
        }
        let total = files.len();
        let mode = self.restore_mode;
        let out_fmt = self.out_format.clone();
        let quality = self.quality;
        let max_side = self.max_side;
        let tpl_name = self.templates[self.tpl_idx].0.clone();
        let bold = self.ctx_render.bold.clone();
        let reg = self.ctx_render.reg.clone();
        let logo_dir = self.ctx_render.logo_dir.clone();
        let show = self.show.clone();
        let ov = (self.ov_model.clone(), self.ov_params.clone(),
                  self.ov_artist.clone(), self.ov_gps.clone());
        self.ctx_render.show = self.show.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_t = cancel.clone();

        std::thread::spawn(move || {
            use rayon::prelude::*;
            use std::sync::atomic::{AtomicUsize, Ordering};
            let ctx = render::Ctx { bold, reg, logo_dir, show };
            let done = AtomicUsize::new(0);
            let errors: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

            files.par_iter().for_each(|f| {
                if cancel_t.load(Ordering::Relaxed) {
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = tx.send(ExportMsg::Tick(n, "已取消".into()));
                    return;
                }
                let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                let r = (|| -> Result<(), String> {
                    let img = load_rgb(f).ok_or("解码失败")?;
                    let mut m = meta::read(&f.to_string_lossy());
                    m.ov_model = nz(&ov.0);
                    m.ov_params = nz(&ov.1);
                    m.ov_artist = nz(&ov.2);
                    m.ov_gps = nz(&ov.3);
                    let out = render::render(&img, &m, &tpl, &ctx);
                    let stem = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                    // 成品本体跟随格式设置；内嵌/裁切只是往文件尾部追加索引，
                    // PNG 同样能带（解码器会忽略尾部数据），所以不必强制 JPEG。
                    let dst = uniq_out(&dir, &format!("{}_framed", stem), &out_fmt);
                    let bytes = match mode {
                        2 => {
                            let orig = std::fs::read(f).unwrap_or_default();
                            let ext = f.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
                            embed::embed(&encode_out(&out, &out_fmt, quality, max_side, f),
                                         &orig, &tpl_name, ext)
                        }
                        1 => {
                            let info = render::layout_info(&img, &tpl);
                            // 成品被缩放后裁切索引（按原图坐标）会失配，只能放弃裁切还原
                            if info.restorable && max_side == 0 {
                                let idx = embed::CropIndex {
                                    tpl: tpl_name.clone(), pad: info.pad, bar: info.bar,
                                    ox: info.ox, oy: info.oy, ow: info.orig_w, oh: info.orig_h,
                                    cw: info.canvas_w, ch: info.canvas_h,
                                };
                                embed::write_crop(&encode_out(&out, &out_fmt, quality, max_side, f), &idx)
                            } else {
                                encode_out(&out, &out_fmt, quality, max_side, f)
                            }
                        }
                        _ => encode_out(&out, &out_fmt, quality, max_side, f),
                    };
                    std::fs::write(&dst, bytes).map_err(|e| e.to_string())
                })();
                if let Err(e) = r {
                    if let Ok(mut v) = errors.lock() { v.push(format!("{}: {}", name, e)); }
                }
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                let _ = tx.send(ExportMsg::Tick(n, name));
            });

            let ok = total - errors.lock().map(|v| v.len()).unwrap_or(0);
            let detail = errors.lock().map(|v| v.join("\n")).unwrap_or_default();
            let _ = tx.send(ExportMsg::Done(ok, total, detail));
        });

        self.export_job = Some(ExportJob {
            rx, done: 0, cur: String::new(), t0: std::time::Instant::now(), cancel,
        });
        self.status = format!("开始导出 {} 张…", total);
    }


    fn poll_export(&mut self, ctx: &egui::Context) {
        let mut done: Option<(usize, usize, String)> = None;
        if let Some(job) = self.export_job.as_mut() {
            loop {
                match job.rx.try_recv() {
                    Ok(ExportMsg::Tick(n, name)) => {
                        job.done = n;
                        job.cur = name;
                    }
                    Ok(ExportMsg::Done(ok, total, detail)) => {
                        done = Some((ok, total, detail));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint();
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = Some((0, 0, String::new()));
                        break;
                    }
                }
            }
        }
        if let Some((ok, total, detail)) = done {
            let secs: f32 = self.export_job.as_ref().map(|j| j.t0.elapsed().as_secs_f32()).unwrap_or(0.0);
            self.export_job = None;
            self.status = if detail.is_empty() {
                format!("已导出 {}/{} 张 · {:.1}s", ok, total, secs)
            } else {
                format!("导出 {}/{} 张，{} 张失败", ok, total, total - ok)
            };
        }
    }

}

/// 内存里编码成 JPEG（导出/内嵌都用它）
fn jpeg_bytes(img: &RgbImage) -> Vec<u8> {
    use image::codecs::jpeg::JpegEncoder;
    let mut buf: Vec<u8> = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, 95);
    let _ = enc.encode_image(img);
    buf
}

