// 胶片条 / 存模板弹窗 / 预览画布

impl App {
    fn ui_bottom(&mut self, ctx: &egui::Context, p: Pal) {
        if self.mode == WorkspaceMode::Collage {
            return self.ui_bottom_collage(ctx, p);
        }
        if self.mode == WorkspaceMode::Develop {
            return self.ui_bottom_develop(ctx, p);
        }
        // ---------------- 底部：胶片条 ----------------
        if !self.files.is_empty() {
            egui::TopBottomPanel::bottom("film")
                .exact_height(92.0)
                .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(16, 10)))
                .show(ctx, |ui| {
                    self.ensure_film(ctx);
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for i in 0..self.files.len() {
                                let selected = i == self.file_idx;
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(72.0, 54.0), egui::Sense::click());
                                if !ui.is_rect_visible(rect) { continue; }
                                ui.painter().rect_filled(rect, 6.0, p.card);
                                if let Some(tex) = self.film.get(&i) {
                                    draw_thumb_contain(ui.painter(), tex, rect.shrink(2.0));
                                }
                                let st = if selected { egui::Stroke::new(2.0_f32, ACCENT) }
                                         else if resp.hovered() { egui::Stroke::new(1.0_f32, p.border_hi) }
                                         else { egui::Stroke::new(1.0_f32, p.border) };
                                ui.painter().rect_stroke(rect, 6.0, st, egui::StrokeKind::Inside);
                                if resp.clicked() { self.file_idx = i; self.dirty = true; self.settings_dirty = true; }
                            }
                        });
                    });
                });
        }

        // ---------------- 存模板弹窗 ----------------
        if self.dlg_save {
            let mut open = true;
            let mut do_save = false;
            egui::Window::new(if self.pending_rename.is_some() { "重命名模板" } else { "存为我的模板" })
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_width(240.0);
                    ui.label(egui::RichText::new("模板名").size(11.0).color(p.dim));
                    let resp = ui.add_sized([220.0, 24.0],
                        egui::TextEdit::singleline(&mut self.dlg_name)
                            .hint_text("例如：我的白条"));
                    resp.request_focus();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(egui::RichText::new(
                                if self.pending_rename.is_some() { "重命名" } else { "保存" }).size(11.0)
                                .color(ON_ACCENT))
                            .fill(ACCENT).corner_radius(10.0)
                            .min_size(egui::vec2(96.0, 26.0))).clicked() {
                            do_save = true;
                        }
                        if ui.add(egui::Button::new(egui::RichText::new("取消").size(11.0).color(p.dim))
                            .fill(p.card_hi).corner_radius(10.0)
                            .min_size(egui::vec2(96.0, 26.0))).clicked() {
                            self.dlg_save = false;
                        }
                    });
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        do_save = true;
                    }
                });
            if do_save {
                if let Some(old) = self.pending_rename.clone() {
                    self.rename_template(&old);
                    self.pending_rename = None;
                } else {
                    self.save_current_as_template();
                }
                self.dlg_save = false;
            }
            if !open {
                self.pending_rename = None;
                self.dlg_save = false;
            }
        }
    }
}

impl App {
    fn ui_canvas(&mut self, ctx: &egui::Context, p: Pal) {
        if self.mode == WorkspaceMode::Collage {
            return self.ui_canvas_collage(ctx, p);
        }
        if self.mode == WorkspaceMode::Develop {
            return self.ui_canvas_develop(ctx, p);
        }
        // ---------------- 中间：预览 + 状态行 ----------------
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                let status_h = 22.0;
                let avail = egui::vec2(ui.available_width(), ui.available_height() - status_h);
                // 拖动文字块 / 拖滑条 / 滚轮缩放期间算「交互中」：
                // 用 720px 快速档 + 16ms 节流保证跟手；松手 120ms 后自动补一帧 1500px 高清
                let dragging_now = ctx.dragged_id().is_some();
                let zooming_now =
                    self.last_zoom.elapsed().as_millis() < 200;
                let now_interacting = dragging_now || zooming_now;
                if now_interacting && !self.interacting {
                    self.hi_at = None;
                }
                self.interacting = now_interacting;
                self.poll_hi_preview(ctx);
                if self.preview.is_none() {
                    if self.preview_rx.is_none() {
                        // 首次出图：同步给 720px 秒开，再后台补 1500px 高清
                        self.rebuild_preview(ctx, true);
                        self.spawn_hi_preview(ctx);
                        self.last_preview = std::time::Instant::now();
                    }
                } else if self.interacting {
                    if self.dirty && self.last_preview.elapsed().as_millis() >= 16 {
                        self.preview_gen = self.preview_gen.wrapping_add(1);
                        self.rebuild_preview(ctx, true);
                        self.last_preview = std::time::Instant::now();
                        self.need_hi_res = true;
                    }
                    ctx.request_repaint();
                } else if self.need_hi_res {
                    match self.hi_at {
                        Some(t) if t.elapsed().as_millis() >= 120 => {
                            self.spawn_hi_preview(ctx);
                            self.last_preview = std::time::Instant::now();
                            self.need_hi_res = false;
                            self.hi_at = None;
                        }
                        Some(_) => {
                            ctx.request_repaint_after(std::time::Duration::from_millis(24));
                        }
                        None => {
                            self.hi_at = Some(std::time::Instant::now());
                            ctx.request_repaint_after(std::time::Duration::from_millis(24));
                        }
                    }
                } else if self.dirty && self.last_preview.elapsed().as_millis() > 80 {
                    self.spawn_hi_preview(ctx);
                    self.last_preview = std::time::Instant::now();
                } else if self.dirty {
                    ctx.request_repaint();
                }
                // 空格对比原图：按需上传原图纹理（每张照片只传一次）
                if self.show_raw && self.raw_for != Some(self.file_idx) {
                    if let Some((idx, img, _)) = self.preview_src.as_ref() {
                        let color = egui::ColorImage::from_rgb(
                            [img.width() as usize, img.height() as usize], img.as_raw());
                        match self.raw_tex.as_mut() {
                            Some(t) => t.set(color, egui::TextureOptions::LINEAR),
                            None => {
                                self.raw_tex = Some(
                                    ctx.load_texture("raw", color, egui::TextureOptions::LINEAR))
                            }
                        }
                        self.raw_for = Some(*idx);
                    }
                }
                // 拖动排版只对吃 off_* 的版式有效（side / corner / inset 不吃，拖了也不该有假反馈）
                let caps = self.caps();
                let shown = if self.show_raw {
                    self.raw_tex.as_ref().or(self.preview.as_ref())
                } else {
                    self.preview.as_ref()
                };
                let shown_geom = shown.map(|t| (t.id(), t.size_vec2()));
                if let Some((tid, size)) = shown_geom {
                    // 滚轮缩放（以面板中心为基准），双击还原
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll.abs() > 0.5 && ui.rect_contains_pointer(ui.max_rect()) {
                        self.zoom = (self.zoom * (1.0 + scroll * 0.0015)).clamp(0.2, 4.0);
                        self.last_zoom = std::time::Instant::now();
                    }
                    let k = (avail.x / size.x).min(avail.y / size.y).min(1.0) * self.zoom;
                    let draw = size * k;
                    let rect = egui::Rect::from_center_size(
                        ui.max_rect().center() - egui::vec2(0.0, status_h / 2.0), draw)
                        .translate(self.pan);
                    // 裁剪到预览区（不含状态行）：平移/放大时不覆盖状态栏文字
                    let clip = egui::Rect::from_min_max(
                        ui.max_rect().min,
                        egui::pos2(ui.max_rect().max.x, ui.max_rect().max.y - status_h));
                    let pv = ui.painter().with_clip_rect(clip);
                    pv.rect_filled(
                        rect.translate(egui::vec2(0.0, 6.0)).expand(2.0), 4.0,
                        egui::Color32::from_black_alpha(if self.dark { 90 } else { 24 }));
                    pv.image(tid, rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE);
                    if (self.zoom - 1.0).abs() > 0.01 {
                        let lbl = format!("{}%", (self.zoom * 100.0).round() as i32);
                        let tag = egui::Rect::from_min_size(
                            rect.max - egui::vec2(70.0, 26.0), egui::vec2(60.0, 20.0));
                        pv.rect_filled(tag, 10.0, egui::Color32::from_black_alpha(150));
                        pv.text(tag.center(), egui::Align2::CENTER_CENTER, lbl,
                                egui::FontId::proportional(10.0), egui::Color32::WHITE);
                    }
                    if self.show_raw {
                        let tag = egui::Rect::from_min_size(
                            rect.min + egui::vec2(10.0, 10.0), egui::vec2(62.0, 20.0));
                        pv.rect_filled(tag, 10.0, egui::Color32::from_black_alpha(160));
                        pv.text(tag.center(), egui::Align2::CENTER_CENTER, "原图",
                                egui::FontId::proportional(11.0), egui::Color32::WHITE);
                    }
                    // 左下角常驻模式胶囊：一眼看出左键拖动会做什么
                    if !self.show_raw {
                        let who = match self.edit_target {
                            0 => "机型",
                            1 => "参数",
                            2 => "副行",
                            _ => "图标",
                        };
                        let (txt, bg, fg) = if self.lock_layout {
                            (
                                "浏览模式 · 左键拖动平移画布".to_string(),
                                if self.dark { egui::Color32::from_black_alpha(140) } else { p.badge },
                                if self.dark { egui::Color32::WHITE } else { p.dim },
                            )
                        } else if !caps.off {
                            (
                                "当前版式不支持拖动排版 · 左键拖动平移画布".to_string(),
                                if self.dark { egui::Color32::from_black_alpha(140) } else { p.badge },
                                if self.dark { egui::Color32::WHITE } else { p.dim },
                            )
                        } else {
                            (
                                format!("排版模式 · 拖动移动「{who}」"),
                                ACCENT,
                                ON_ACCENT,
                            )
                        };
                        // 用真实字形度量算宽度（按字数估算会溢出，中文每字宽于西文）
                        let font = egui::FontId::proportional(10.0);
                        let tw = pv.layout_no_wrap(txt.clone(), font.clone(), fg).size().x + 20.0;
                        let tag = egui::Rect::from_min_size(
                            egui::pos2(clip.min.x + 14.0, clip.max.y - 34.0),
                            egui::vec2(tw, 22.0),
                        );
                        let tag_resp = ui.interact(
                            tag,
                            ui.id().with("frame_lock_toggle"),
                            egui::Sense::click(),
                        );
                        pv.rect_filled(tag, 11.0, bg);
                        pv.text(tag.center(), egui::Align2::CENTER_CENTER, txt, font, fg);
                        if tag_resp.clicked() && caps.off {
                            self.lock_layout = !self.lock_layout;
                        }
                        if caps.off && !self.lock_layout {
                            let mut bx = tag.right() + 6.0;
                            for (idx, lbl) in [(0u8, "机型"), (1, "参数"), (2, "副行"), (3, "图标")] {
                                let br = egui::Rect::from_min_size(
                                    egui::pos2(bx, tag.top()),
                                    egui::vec2(36.0, 22.0),
                                );
                                let bresp = ui.interact(
                                    br,
                                    ui.id().with(("frame_drag_target", idx)),
                                    egui::Sense::click(),
                                );
                                let sel = self.edit_target == idx;
                                pv.rect_filled(
                                    br,
                                    11.0,
                                    if sel { ACCENT } else { p.card.gamma_multiply(0.9) },
                                );
                                pv.text(
                                    br.center(),
                                    egui::Align2::CENTER_CENTER,
                                    lbl,
                                    egui::FontId::proportional(9.5),
                                    if sel { ON_ACCENT } else { p.dim },
                                );
                                if bresp.clicked() {
                                    self.edit_target = idx;
                                }
                                bx += 40.0;
                            }
                        }
                    }
                    // 左键拖动：锁定时 = 平移画布（防误触拖歪文字），解锁才移动文字块
                    let drag = ui.interact(rect, ui.id().with("preview_drag"), egui::Sense::drag());
                    if drag.hovered() {
                        ui.ctx().set_cursor_icon(if self.lock_layout || self.show_raw || !caps.off {
                            egui::CursorIcon::Grab
                        } else {
                            egui::CursorIcon::Move
                        });
                    }
                    if drag.double_clicked() {
                        self.zoom = 1.0;
                        self.pan = egui::Vec2::ZERO;
                    }
                    // 中键 / 右键拖动 = 平移画布（放大后看细节）
                    if ui.input(|i| i.pointer.middle_down() || i.pointer.secondary_down())
                        && ui.rect_contains_pointer(ui.max_rect()) {
                        let d = ui.input(|i| i.pointer.delta());
                        self.pan += d;
                    }
                    if drag.dragged() && !self.show_raw {
                        let d = drag.drag_delta();
                        if self.lock_layout || !caps.off {
                            self.pan += d;
                        } else {
                            let dx = d.x / draw.x.max(1.0) * 100.0;
                            let dy = d.y / draw.y.max(1.0) * 100.0;
                            let off = match self.edit_target {
                                0 => &mut self.off_model,
                                1 => &mut self.off_param,
                                2 => &mut self.off_sub,
                                _ => &mut self.off_logo,
                            };
                            let mut nx = (off[0] + dx).clamp(-50.0, 50.0);
                            // 水平居中磁吸：接近 0% 时直接吸附
                            if nx.abs() < 1.2 {
                                nx = 0.0;
                            }
                            off[0] = nx;
                            off[1] = (off[1] + dy).clamp(-50.0, 50.0);
                            self.dirty = true;
                            self.settings_dirty = true;
                        }
                    }
                    // 拖动中的反馈：顶部提示 + 居中参考线
                    if drag.dragged() && !self.show_raw && !self.lock_layout && caps.off {
                        let ovv = match self.edit_target {
                            0 => self.off_model,
                            1 => self.off_param,
                            2 => self.off_sub,
                            _ => self.off_logo,
                        };
                        let (ox, oy) = (ovv[0], ovv[1]);
                        let name = match self.edit_target {
                            0 => "机型",
                            1 => "参数",
                            2 => "副行",
                            _ => "图标",
                        };
                        if ox.abs() < 1.2 {
                            let x = rect.center().x;
                            pv.line_segment(
                                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                                egui::Stroke::new(1.0_f32, ACCENT));
                        }
                        let txt = format!("正在移动：{}   X {:+.1}%   Y {:+.1}%", name, ox, oy);
                        let tw = txt.chars().count() as f32 * 6.6 + 22.0;
                        let ty = (rect.top() - 30.0).max(pv.clip_rect().top() + 6.0);
                        let tr = egui::Rect::from_center_size(
                            egui::pos2(rect.center().x, ty + 11.0), egui::vec2(tw, 22.0));
                        pv.rect_filled(tr, 9.0, egui::Color32::from_black_alpha(200));
                        pv.text(tr.center(), egui::Align2::CENTER_CENTER, txt,
                                egui::FontId::proportional(11.0), egui::Color32::WHITE);
                    }
                } else {
                    let c = ui.max_rect().center() - egui::vec2(0.0, status_h / 2.0);
                    // 相框图标
                    let ic = egui::Rect::from_center_size(c - egui::vec2(0.0, 120.0),
                                                          egui::vec2(92.0, 68.0));
                    ui.painter().rect_stroke(ic, 10.0,
                        egui::Stroke::new(2.0_f32, p.border),
                        egui::StrokeKind::Inside);
                    let m = ic.min;
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            egui::pos2(m.x + 9.0, m.y + 56.0),
                            egui::pos2(m.x + 33.0, m.y + 26.0),
                            egui::pos2(m.x + 53.0, m.y + 45.0),
                            egui::pos2(m.x + 66.0, m.y + 34.0),
                            egui::pos2(m.x + 83.0, m.y + 56.0),
                        ],
                        p.badge,
                        egui::Stroke::NONE));
                    ui.painter().circle_filled(
                        egui::pos2(m.x + 66.0, m.y + 17.0), 5.0, ACCENT);

                    ui.painter().text(c + egui::vec2(0.0, -20.0), egui::Align2::CENTER_CENTER,
                                      "拾光室", egui::FontId::proportional(30.0), p.txt);
                    ui.painter().text(c + egui::vec2(0.0, 8.0), egui::Align2::CENTER_CENTER,
                                      "GLEAM STUDIO · 本地摄影工作台",
                                      egui::FontId::proportional(11.0), p.mute);
                    // 主按钮
                    let b1 = egui::Rect::from_center_size(c + egui::vec2(-82.0, 52.0),
                                                          egui::vec2(152.0, 42.0));
                    let r1 = ui.interact(b1, ui.id().with("pick_dir"), egui::Sense::click());
                    let h1 = ui.ctx().animate_bool(r1.id, r1.hovered());
                    ui.painter().rect_filled(b1, 21.0,
                        egui::Color32::from_rgb(255, (105.0 - 18.0 * h1) as u8, 0));
                    ui.painter().text(b1.center(), egui::Align2::CENTER_CENTER, "选择文件夹",
                                      egui::FontId::proportional(13.0),
                                      ON_ACCENT);
                    if r1.clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.files = scan_dir(&dir);
                            self.file_idx = 0;
                            self.reset_caches();
                            self.status = format!("{} 张照片", self.files.len());
                            self.dirty = true; self.settings_dirty = true;
                        }
                    }
                    // 次按钮
                    let b2 = egui::Rect::from_center_size(c + egui::vec2(82.0, 52.0),
                                                          egui::vec2(152.0, 42.0));
                    let r2 = ui.interact(b2, ui.id().with("pick_files"), egui::Sense::click());
                    let h2 = ui.ctx().animate_bool(r2.id, r2.hovered());
                    let c2 = p.card;
                    ui.painter().rect_filled(b2, 21.0,
                        egui::Color32::from_rgb(
                            (c2.r() as f32 + 10.0 * h2) as u8,
                            (c2.g() as f32 + 10.0 * h2) as u8,
                            (c2.b() as f32 + 12.0 * h2) as u8));
                    ui.painter().rect_stroke(b2, 21.0,
                        egui::Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
                    ui.painter().text(b2.center(), egui::Align2::CENTER_CENTER, "选择图片",
                                      egui::FontId::proportional(13.0), p.dim);
                    if r2.clicked() {
                        if let Some(fs) = rfd::FileDialog::new()
                            .add_filter("图片", &["jpg", "jpeg", "png", "webp", "tif", "tiff"])
                            .pick_files() {
                            self.files = fs;
                            self.file_idx = 0;
                            self.reset_caches();
                            self.status = format!("{} 张照片", self.files.len());
                            self.dirty = true; self.settings_dirty = true;
                        }
                    }
                    // 「继续上次」：次级入口，点了才加载，避免大目录拖慢启动
                    let mut hint_y = 96.0;
                    if let Some(lp) = resolve_dir(&self.last_dir) {
                        let name = lp
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("上次的文件夹")
                            .to_string();
                        let shown = if name.chars().count() > 16 {
                            format!("{}…", name.chars().take(15).collect::<String>())
                        } else {
                            name
                        };
                        let b3 = egui::Rect::from_center_size(
                            c + egui::vec2(0.0, 96.0), egui::vec2(300.0, 30.0));
                        let r3 = ui.interact(b3, ui.id().with("resume_dir"), egui::Sense::click());
                        let h3 = ui.ctx().animate_bool(r3.id, r3.hovered());
                        let c3 = p.card;
                        ui.painter().rect_filled(b3, 15.0,
                            egui::Color32::from_rgb(
                                (c3.r() as f32 + 9.0 * h3) as u8,
                                (c3.g() as f32 + 9.0 * h3) as u8,
                                (c3.b() as f32 + 11.0 * h3) as u8));
                        ui.painter().rect_stroke(b3, 15.0,
                            egui::Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
                        ui.painter().text(b3.center(), egui::Align2::CENTER_CENTER,
                            format!("继续上次：{}", shown),
                            egui::FontId::proportional(11.5), p.dim);
                        if r3.clicked() {
                            self.files = scan_dir(&lp);
                            self.file_idx = 0;
                            self.reset_caches();
                            self.status = format!("{} 张照片", self.files.len());
                            self.dirty = true; self.settings_dirty = true;
                        }
                        hint_y = 140.0;
                    }
                    ui.painter().text(c + egui::vec2(0.0, hint_y), egui::Align2::CENTER_CENTER,
                                      "也可以把文件夹 / 图片 / 字体（.ttf .otf）拖进窗口 · Ctrl+O 打开 · Ctrl+E 导出",
                                      egui::FontId::proportional(10.0),
                                      p.mute);
                }
                // 状态行
                let sr = egui::Rect::from_min_size(
                    egui::pos2(ui.max_rect().min.x, ui.max_rect().max.y - status_h),
                    egui::vec2(ui.max_rect().width(), status_h));
                let mut want_cancel = false;
                let exporting = self.export_job.is_some();
                if let Some(job) = &self.export_job {
                    let total = self.files.len().max(1);
                    let frac = (job.done as f32 / total as f32).clamp(0.0, 1.0);
                    let lc = sr.left_center();
                    let bw = 150.0f32;
                    let br = egui::Rect::from_min_size(lc - egui::vec2(0.0, 2.0), egui::vec2(bw, 4.0));
                    ui.painter().rect_filled(br, 2.0, p.bar_track);
                    if frac > 0.0 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(br.min, egui::vec2((bw * frac).max(3.0), 4.0)),
                            2.0, ACCENT);
                    }
                    ui.painter().text(lc + egui::vec2(bw + 12.0, 0.0), egui::Align2::LEFT_CENTER,
                                      format!("{}/{}  {}", job.done, total, job.cur),
                                      egui::FontId::proportional(11.0), p.mute);
                    let btn = egui::Rect::from_min_size(
                        egui::pos2(sr.right() - 62.0, sr.center().y - 9.0), egui::vec2(54.0, 18.0));
                    let resp = ui.interact(btn, ui.id().with("cancel_export"), egui::Sense::click());
                    ui.painter().rect_filled(
                        btn, 9.0,
                        if resp.hovered() { p.btn_hi }
                        else { p.btn });
                    ui.painter().text(btn.center(), egui::Align2::CENTER_CENTER, "取消",
                                      egui::FontId::proportional(11.0), p.mute);
                    want_cancel = resp.clicked();
                } else {
                    ui.painter().text(sr.left_center(), egui::Align2::LEFT_CENTER,
                                      &self.status, egui::FontId::proportional(11.0), p.mute);
                }
                if want_cancel {
                    if let Some(j) = &self.export_job {
                        j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                // 导出时右侧被进度与取消占满，快捷键提示隐藏，避免文字压叠
                if !exporting {
                    // 窄窗口自动退回短提示，避免文字被面板边界截断
                    let sc = &self.shortcuts;
                    let full = format!(
                        "{} 原图 · {} {} 照片 · {} {} 模板 · {} 撤销 · {} 导出",
                        sc.compare_orig.display(),
                        sc.prev_photo.display(),
                        sc.next_photo.display(),
                        sc.prev_tpl.display(),
                        sc.next_tpl.display(),
                        sc.undo.display(),
                        sc.export.display(),
                    );
                    let short = format!(
                        "{} 原图 · {} {} 照片 · {} {} 模板",
                        sc.compare_orig.display(),
                        sc.prev_photo.display(),
                        sc.next_photo.display(),
                        sc.prev_tpl.display(),
                        sc.next_tpl.display(),
                    );
                    let font = egui::FontId::proportional(10.0);
                    let c = p.hint;
                    let w = ui
                        .painter()
                        .layout_no_wrap(full.clone(), font.clone(), c)
                        .rect
                        .width();
                    let txt = if w < sr.width() * 0.62 { full } else { short };
                    ui.painter()
                        .text(sr.right_center(), egui::Align2::RIGHT_CENTER, txt, font, c);
                }
            });
    }
}
