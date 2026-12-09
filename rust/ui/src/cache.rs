// 预览与缩略图缓存：模板缩略图、主预览、胶片条后台加载。

impl App {
    fn reset_caches(&mut self) {
        self.film.clear();
        self.film_rx = None;
        self.film_gen = self.film_gen.wrapping_add(1);
        self.thumbs.clear();
        self.thumb_for = None;
        self.thumb_src = None;
        self.preview_src = None;
        self.preview_fast = None;
        self.preview_rx = None;
        self.preview_gen = self.preview_gen.wrapping_add(1);
        self.float_cache = None;
        self.float_cache_fast = None;
        self.need_hi_res = false;
        self.hi_at = None;
        self.preview = None;
        self.raw_tex = None;
        self.raw_for = None;
        self.auto_fit_for = None;
    }

    fn meta_for(&self, path: &std::path::Path) -> meta::Meta {
        let mut m = meta::read(&path.to_string_lossy());
        m.ov_model = nz(&self.ov_model);
        m.ov_params = nz(&self.ov_params);
        m.ov_artist = nz(&self.ov_artist);
        m.ov_gps = nz(&self.ov_gps);
        m
    }

    fn thumb_signature(&self) -> String {
        // 缩略图只用「模板原始参数」渲染，右栏滑条/开关不该让 31 张卡片整体重建，
        // 所以签名只跟模板集合与字体走。
        format!("{}|{}|{}", self.templates.len(), self.font_name, self.dark)
    }

    fn ensure_thumbs(&mut self, ctx: &egui::Context) {
        let sig = self.thumb_signature();
        if sig != self.thumb_sig {
            self.thumb_sig = sig;
            self.thumbs.clear();
        }
        // 已完成
        if self.thumb_for == Some(self.file_idx) && self.thumbs.len() >= self.templates.len() {
            return;
        }
        // 换图：重置 + 准备 300px 源图
        if self.thumb_for != Some(self.file_idx) {
            self.thumbs.clear();
            self.thumb_for = Some(self.file_idx);
            let (base, thm) = match self.files.get(self.file_idx).cloned() {
                Some(p) => match load_rgb(&p) {
                    Some(i) => (i, self.meta_for(&p)),
                    None => return,
                },
                // 没有照片时用占位样片：优先 assets/sample.jpg，其次编译期内嵌副本
                None => match sample_rgb() {
                    Some(i) => (i, gleam_core::meta::Meta::default()),
                    None => return,
                },
            };
            self.thumb_src = Some((fit_max(&base, 300), thm));
        }
        let Some((small, m)) = self.thumb_src.clone() else { return };

        // 每帧最多做 3 张，剩下的下一帧继续（避免一次卡住 UI）
        let mut budget = 3usize;
        for (key, tpl) in self.templates.clone() {
            if self.thumbs.contains_key(&key) {
                continue;
            }
            if budget == 0 {
                ctx.request_repaint();
                return;
            }
            // 缩略图反映模板本身，不跟随右栏临时参数；
            // 显示项用模板自带的 show（否则 edge-none / card-plain 这类模板卡片会多画字标）
            self.ctx_render.show = match tpl.show.as_deref() {
                Some(csv) if !csv.trim().is_empty() => render::Show::only(csv),
                _ => render::Show::default(),
            };
            let out = render::render(&small, &m, &tpl, &self.ctx_render);
            self.ctx_render.show = self.show.clone();
            let lb = letterbox(&out, if self.dark { [26, 27, 30] } else { [240, 241, 244] });
            let color = egui::ColorImage::from_rgb([THUMB_W as usize, THUMB_H as usize], lb.as_raw());
            let tex = ctx.load_texture(format!("t_{}", key), color, egui::TextureOptions::LINEAR);
            self.thumbs.insert(key, tex);
            budget -= 1;
        }
    }

    fn rebuild_preview(&mut self, ctx: &egui::Context, fast: bool) {
        let perf_t0 = std::time::Instant::now();
        let Some(path) = self.files.get(self.file_idx).cloned() else { return };
        // 只解码/缩放一次，之后复用（预览固定 1500px）
        let cached = matches!(&self.preview_src, Some((i, _, _)) if *i == self.file_idx);
        if !cached {
            let Some(full) = load_rgb(&path) else {
                self.status = "读不出这张图".into();
                self.dirty = false;
                return;
            };
            // 1500px 高清档 + 720px 交互档各缩放一次；之后每帧只 clone Arc，不再整图拷贝
            self.src_w = full.width();
            self.src_h = full.height();
            let big = std::sync::Arc::new(fit_max(&full, self.preview_max_side.max(720)));
            let quick = std::sync::Arc::new(fit_max(&full, 720));
            self.preview_src = Some((self.file_idx, big, path.to_string_lossy().to_string()));
            self.preview_fast = Some((self.file_idx, quick));
        }
        let hi_src = match &self.preview_src {
            Some((_, im, _)) => im.clone(),
            None => {
                self.dirty = false;
                return;
            }
        };
        let img = if fast {
            match &self.preview_fast {
                Some((i, im)) if *i == self.file_idx => im.clone(),
                _ => hi_src,
            }
        } else {
            hi_src
        };
        let Some(tpl) = self.template_at(self.tpl_idx) else { return };
        let tpl = self.apply_overrides(&tpl);
        let m = self.meta_for(&path);
        self.ctx_render.show = self.show.clone();
        // float 版式：底图（背景模糊 + 投影 + 圆角照片）按 key 缓存，拖文字只重画文字层
        let mut float_hit = false;
        let out = if tpl.mode == "float" {
            let g = render::float_geom(&img, &m, &tpl, &self.ctx_render);
            let fk = format!(
                "{}|{}|{}",
                self.file_idx,
                self.tpl_idx,
                render::float_key(&img, &m, &tpl, &self.ctx_render)
            );
            let slot = if fast {
                &mut self.float_cache_fast
            } else {
                &mut self.float_cache
            };
            float_hit = matches!(slot.as_ref(), Some((k, _, _)) if *k == fk);
            let base = if float_hit {
                slot.as_ref().map(|(_, b, _)| b.clone()).unwrap()
            } else {
                let b = std::sync::Arc::new(render::float_base(&img, &tpl, &g));
                *slot = Some((fk, b.clone(), g.clone()));
                b
            };
            let mut canvas = (*base).clone();
            render::float_text(&mut canvas, &m, &tpl, &self.ctx_render, &g);
            canvas
        } else {
            render::render(&img, &m, &tpl, &self.ctx_render)
        };

        let max = if fast { 900.0f32 } else { 1500.0f32 };
        let (w, h) = (out.width() as f32, out.height() as f32);
        let k = (max / w).min(max / h).min(1.0);
        // resize_fast 是双线性近似，比 imageops::resize 的 Triangle 快数倍；不超限直接 move
        let disp = if k < 1.0 {
            render::resize_fast(&out, (w * k) as u32, (h * k) as u32)
        } else {
            out
        };
        let color = egui::ColorImage::from_rgb(
            [disp.width() as usize, disp.height() as usize], disp.as_raw());
        match self.preview.as_mut() {
            Some(t) => t.set(color, egui::TextureOptions::LINEAR),
            None => self.preview = Some(ctx.load_texture("preview", color, egui::TextureOptions::LINEAR)),
        }
        self.orient_label = match render::orient_of(img.width(), img.height()) {
            "portrait" => "竖图",
            "square" => "方图",
            _ => "横图",
        }.to_string();
        // 状态栏报原图尺寸：竖图（Orientation 已转正）按转后的宽高显示
        let (mut dw, mut dh) = (self.src_w, self.src_h);
        if dw != 0 && dh != 0 {
            let want_portrait = self.orient_label == "竖图";
            if want_portrait != (dh > dw) {
                std::mem::swap(&mut dw, &mut dh);
            }
        }
        self.status = format!("{}  ·  {}  ·  {}×{}",
                              path.file_name().unwrap_or_default().to_string_lossy(),
                              self.orient_label, dw, dh);
        self.dirty = false;
        if std::env::var("YK_PERF").is_ok() {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(std::env::temp_dir().join("gleam_perf.txt"))
            {
                use std::io::Write as _;
                let _ = writeln!(
                    f,
                    "{} {} {}",
                    if fast { "fast" } else { "hi" },
                    perf_t0.elapsed().as_millis(),
                    if float_hit { "hit" } else { "miss" }
                );
            }
        }
        self.auto_fit_orientation();
    }


    /// 轮询后台线程完成的高清预览帧：版本号过期直接丢弃，不卡 UI 主线程
    fn poll_hi_preview(&mut self, ctx: &egui::Context) {
        let mut latest: Option<(u64, RgbImage, String, String)> = None;
        let mut disconnected = false;
        if let Some(rx) = &self.preview_rx {
            loop {
                match rx.try_recv() {
                    Ok(item) => latest = Some(item),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint();
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.preview_rx = None;
        }
        if let Some((gen, disp, orient_label, status)) = latest {
            if gen == self.preview_gen {
                let color = egui::ColorImage::from_rgb(
                    [disp.width() as usize, disp.height() as usize],
                    disp.as_raw(),
                );
                match self.preview.as_mut() {
                    Some(t) => t.set(color, egui::TextureOptions::LINEAR),
                    None => {
                        self.preview = Some(ctx.load_texture("preview", color, egui::TextureOptions::LINEAR));
                    }
                }
                self.orient_label = orient_label;
                self.status = status;
                self.auto_fit_orientation();
            }
        }
    }

    /// 将 1500px 高清相框预览移交后台线程渲染（UI 主线程保持零阻塞，拖动期间过期帧自动丢弃）
    fn spawn_hi_preview(&mut self, ctx: &egui::Context) {
        let Some(path) = self.files.get(self.file_idx).cloned() else { return };
        let cached = matches!(&self.preview_src, Some((i, _, _)) if *i == self.file_idx);
        if !cached {
            let Some(full) = load_rgb(&path) else {
                self.status = "读不出这张图".into();
                self.dirty = false;
                return;
            };
            self.src_w = full.width();
            self.src_h = full.height();
            let big = std::sync::Arc::new(fit_max(&full, self.preview_max_side.max(720)));
            let quick = std::sync::Arc::new(fit_max(&full, 720));
            self.preview_src = Some((self.file_idx, big, path.to_string_lossy().to_string()));
            self.preview_fast = Some((self.file_idx, quick));
        }
        let Some((_, img, _)) = self.preview_src.as_ref().cloned() else {
            self.dirty = false;
            return;
        };
        let Some(tpl_base) = self.template_at(self.tpl_idx) else { return };
        let tpl = self.apply_overrides(&tpl_base);
        let m = self.meta_for(&path);
        let render_ctx = render::Ctx {
            bold: self.ctx_render.bold.clone(),
            reg: self.ctx_render.reg.clone(),
            logo_dir: self.ctx_render.logo_dir.clone(),
            show: self.show.clone(),
        };
        let src_w = self.src_w;
        let src_h = self.src_h;
        let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.preview_gen = self.preview_gen.wrapping_add(1);
        let gen = self.preview_gen;
        let (tx, rx) = std::sync::mpsc::channel();
        self.preview_rx = Some(rx);
        self.dirty = false;
        let ctx2 = ctx.clone();

        std::thread::spawn(move || {
            let out = render::render(&img, &m, &tpl, &render_ctx);
            let max = 1500.0f32;
            let (w, h) = (out.width() as f32, out.height() as f32);
            let k = (max / w).min(max / h).min(1.0);
            let disp = if k < 1.0 {
                render::resize_fast(&out, (w * k) as u32, (h * k) as u32)
            } else {
                out
            };
            let orient_label = match render::orient_of(img.width(), img.height()) {
                "portrait" => "竖图",
                "square" => "方图",
                _ => "横图",
            }
            .to_string();
            let (mut dw, mut dh) = (src_w, src_h);
            if dw != 0 && dh != 0 {
                let want_portrait = orient_label == "竖图";
                if want_portrait != (dh > dw) {
                    std::mem::swap(&mut dw, &mut dh);
                }
            }
            let status = format!("{}  ·  {}  ·  {}×{}", fname, orient_label, dw, dh);
            let _ = tx.send((gen, disp, orient_label, status));
            ctx2.request_repaint();
        });
    }

    fn ensure_film(&mut self, ctx: &egui::Context) {
        // 后台线程并行解码（大目录也不会卡主线程）；主线程每帧收几个结果
        if self.film_rx.is_none() && self.film.len() < self.files.len() {
            // 提交批次前把「任务位置 → 真实索引」固定下来：
            // 后台跑的过程中用户可能换图/换目录，不能再用实时的 file_idx 反推。
            let mut files = self.files.clone();
            let mut map: Vec<usize> = (0..files.len()).collect();
            if self.file_idx < files.len() {
                let cur = files.remove(self.file_idx);
                files.insert(0, cur);
                let c = map.remove(self.file_idx);
                map.insert(0, c);
            }
            let gen = self.film_gen;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                use rayon::prelude::*;
                files.par_iter().enumerate().for_each(|(pos, f)| {
                    if let Some(img) = load_rgb(f) {
                        let t = fit_max(&img, 144);
                        let real = map.get(pos).copied().unwrap_or(pos);
                        let _ = tx.send((gen, real, t));
                    }
                });
            });
            self.film_rx = Some(rx);
        }
        if let Some(rx) = &self.film_rx {
            let mut got = 0;
            loop {
                match rx.try_recv() {
                    Ok((gen, real, img)) => {
                        if gen != self.film_gen {
                            continue;
                        }
                        if real >= self.files.len() {
                            continue;
                        }
                        let color = egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
                        let tex = ctx.load_texture(format!("film{}-{}", gen, real), color,
                                                   egui::TextureOptions::LINEAR);
                        self.film.insert(real, tex);
                        got += 1;
                        if got >= 8 { break; }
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
    }

}

/// 占位样片：文件优先，缺文件时用内嵌字节（单文件 exe）
fn sample_rgb() -> Option<RgbImage> {
    if let Some(p) = find_sample() {
        return load_rgb(&p);
    }
    image::load_from_memory(gleam_core::embedded::SAMPLE)
        .ok()
        .map(|i| i.to_rgb8())
}
