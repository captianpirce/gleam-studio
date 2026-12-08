// 右栏参数分组

impl App {
    fn ui_right(&mut self, ctx: &egui::Context, p: Pal) {
        if self.mode == WorkspaceMode::Collage {
            return self.ui_right_collage(ctx, p);
        }
        // ---------------- 右栏：分组卡片 ----------------
        egui::SidePanel::right("params")
            .exact_width(300.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                ui.spacing_mut().slider_width = 120.0;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    // 当前版式下哪些控件真的生效（side / corner / inset 有大量不吃的参数）
                    let tpl_now = self.template_at(self.tpl_idx).unwrap_or_default();
                    let caps = caps_of(&tpl_now);

                    group(ui, p, "尺寸", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(bar_label(&tpl_now)).size(11.0).color(p.dim));
                            if ui.add_enabled(caps.bar, egui::Slider::new(&mut self.bar, 0.0..=40.0).suffix("%")).changed() {
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(ratio_label(&tpl_now)).size(11.0).color(p.dim));
                            // side 的 ratio 是侧栏宽度占比（20~34）；沿用 0..=12 会被 egui 每帧钳回 12
                            if ui.add_enabled(caps.ratio, egui::Slider::new(&mut self.ratio, 0.0..=caps.ratio_max).suffix("%")).changed() {
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("圆角").size(11.0).color(p.dim));
                            if ui.add_enabled(caps.radius, egui::Slider::new(&mut self.radius, 0.0..=12.0).suffix("%")).changed() {
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                        if !(caps.bar && caps.ratio && caps.radius) {
                            ui.label(egui::RichText::new("置灰项当前版式不生效").size(9.5).color(p.mute));
                        }
                    });

                    // 色卡参数：只对带 palette_n 的模板出现
                    if tpl_now.palette_n.is_some() {
                        group(ui, p, "色卡", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("取色数").size(11.0).color(p.dim));
                                for n in [3usize, 5, 6, 8] {
                                    let sel = self.palette_n == n;
                                    if chip_btn(ui, p, &n.to_string(), sel, 10.0, egui::vec2(34.0, 22.0)).clicked() {
                                        self.palette_n = n;
                                        self.dirty = true; self.settings_dirty = true;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("形状").size(11.0).color(p.dim));
                                for (label, v) in [("圆点", "dot"), ("方块", "square")] {
                                    let sel = self.palette_shape == v;
                                    if chip_btn(ui, p, label, sel, 10.0, egui::vec2(42.0, 22.0)).clicked() {
                                        self.palette_shape = v.to_string();
                                        self.dirty = true; self.settings_dirty = true;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("色值").size(11.0).color(p.dim));
                                for (label, v) in [("HEX", "hex"), ("无", "none")] {
                                    let sel = self.palette_label == v;
                                    if chip_btn(ui, p, label, sel, 10.0, egui::vec2(42.0, 22.0)).clicked() {
                                        self.palette_label = v.to_string();
                                        self.dirty = true; self.settings_dirty = true;
                                    }
                                }
                            });
                        });
                    }

                    // 海报文案与装饰：只对海报模板出现
                    if tpl_now.poster_layout.is_some() {
                        group(ui, p, "海报", |ui| {
                            let mut ch = false;
                            for (label, hint, key) in [
                                ("标题", "例如 WEEKLY", 0u8),
                                ("副标题", "例如 周记", 1),
                                ("落款", "例如 2026.06", 2),
                            ] {
                                let buf = match key {
                                    0 => &mut self.poster_title,
                                    1 => &mut self.poster_subtitle,
                                    _ => &mut self.poster_footer,
                                };
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(label).size(10.0).color(p.dim));
                                    let w = (ui.available_width() - 4.0).max(60.0);
                                    ch |= ui.add_sized([w, 21.0],
                                        egui::TextEdit::singleline(buf)
                                            .hint_text(egui::RichText::new(hint).size(9.5))
                                            .font(egui::TextStyle::Small)).changed();
                                });
                            }
                            if ch {
                                self.dirty = true; self.settings_dirty = true;
                            }
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("装饰").size(10.0).color(p.dim));
                                for (label, v) in [("无", "none"), ("条码", "barcode"),
                                                   ("细线", "lines"), ("圆点", "dots")] {
                                    let sel = self.poster_deco == v;
                                    if chip_btn(ui, p, label, sel, 10.0, egui::vec2(40.0, 22.0)).clicked() {
                                        self.poster_deco = v.to_string();
                                        self.dirty = true; self.settings_dirty = true;
                                    }
                                }
                            });
                        });
                    }

                    group(ui, p, "标识位置", |ui| {
                        if !caps.brand {
                            ui.label(egui::RichText::new("当前版式不画品牌标识").size(9.5).color(p.mute));
                            return;
                        }
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("品牌").size(11.0).color(p.dim));
                            let cur = BRANDS.iter().find(|(k, _)| *k == self.brand.as_str())
                                .map(|(_, l)| *l).unwrap_or("自动");
                            egui::ComboBox::from_id_salt("brand")
                                .selected_text(egui::RichText::new(cur).size(11.0))
                                .width(96.0)
                                .show_ui(ui, |ui| {
                                    for (k, l) in BRANDS {
                                        if ui.selectable_value(&mut self.brand, k.to_string(), *l).changed() {
                                            self.dirty = true; self.settings_dirty = true;
                                        }
                                    }
                                });
                        });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("样式").size(11.0).color(p.dim));
                            for (label, st) in [("自动", "auto"), ("徽章", "badge"),
                                                ("字标", "word"), ("红点", "dot")] {
                                let sel = self.logo_style == st;
                                let clicked = ui.add_enabled_ui(caps.logo_style, |ui| {
                                    chip_btn(ui, p, label, sel, 10.0, egui::vec2(42.0, 22.0))
                                        .on_hover_text("徽章=官方方块 / 字标=品牌字 / 红点=LEICA 圆点")
                                        .clicked()
                                }).inner;
                                if clicked {
                                    self.logo_style = st.to_string();
                                    self.dirty = true; self.settings_dirty = true;
                                }
                            }
                        });
                        ui.add_space(2.0);
                        if caps.logo_pos {
                            ui.horizontal(|ui| {
                                for (label, pos) in [("左", "left"), ("右", "right"), ("居中", "center")] {
                                    let sel = self.logo_pos == pos;
                                    if chip_btn(ui, p, label, sel, 11.0, egui::vec2(52.0, 26.0))
                                        .clicked() {
                                        self.logo_pos = pos.to_string();
                                        self.dirty = true; self.settings_dirty = true;
                                    }
                                }
                            });
                        } else {
                            ui.label(egui::RichText::new("标识位置由版式决定").size(9.5).color(p.mute));
                        }
                    });

                    group(ui, p, "底色", |ui| {
                        if !caps.color {
                            ui.label(egui::RichText::new("当前版式不铺底色（文字直接压照片）").size(9.5).color(p.mute));
                            return;
                        }
                        ui.horizontal(|ui| {
                            for c in [[255u8, 255, 255], [247, 244, 238], [232, 232, 232], [20, 20, 20]] {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(26.0, 26.0), egui::Sense::click());
                                if ui.is_rect_visible(rect) {
                                    ui.painter().rect_filled(rect, 7.0,
                                        egui::Color32::from_rgb(c[0], c[1], c[2]));
                                    let st = if self.color == c { egui::Stroke::new(2.0_f32, ACCENT) }
                                             else { egui::Stroke::new(1.0_f32, p.border) };
                                    ui.painter().rect_stroke(rect, 7.0, st, egui::StrokeKind::Inside);
                                }
                                if resp.clicked() { self.color = c; self.dirty = true; self.settings_dirty = true; }
                            }
                            if ui.color_edit_button_srgb(&mut self.color).changed() {
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                    });

                    group(ui, p, "显示内容", |ui| {
                        let mut ch = false;
                        ui.horizontal_wrapped(|ui| {
                            ch |= ui.add_enabled(caps.show_model, egui::Checkbox::new(&mut self.show.model,
                                egui::RichText::new("机型").size(10.5))).changed();
                            ch |= ui.add_enabled(caps.show_logo, egui::Checkbox::new(&mut self.show.logo,
                                egui::RichText::new("图标").size(10.5))).changed();
                            ch |= ui.add_enabled(caps.show_params, egui::Checkbox::new(&mut self.show.params,
                                egui::RichText::new("参数").size(10.5))).changed();
                            ch |= ui.add_enabled(caps.show_sub, egui::Checkbox::new(&mut self.show.lens,
                                egui::RichText::new("镜头").size(10.5))).changed();
                            ch |= ui.add_enabled(caps.show_sub, egui::Checkbox::new(&mut self.show.author,
                                egui::RichText::new("作者").size(10.5))).changed();
                            ch |= ui.add_enabled(caps.show_sub, egui::Checkbox::new(&mut self.show.date,
                                egui::RichText::new("时间").size(10.5))).changed();
                            ch |= ui.add_enabled(caps.show_sub, egui::Checkbox::new(&mut self.show.gps,
                                egui::RichText::new("位置").size(10.5))).changed();
                        });
                        // 缩略图按模板自带的 show 渲染，不跟随这里，所以不必重建
                        if ch {
                            self.dirty = true; self.settings_dirty = true;
                        }
                        if !(caps.show_model && caps.show_logo && caps.show_params && caps.show_sub) {
                            ui.label(egui::RichText::new("置灰项当前版式不显示").size(9.5).color(p.mute));
                        }
                        ui.add_space(4.0);
                        if ui.add(egui::Button::new(egui::RichText::new("存为我的模板").size(10.5))
                            .fill(p.card_hi).corner_radius(10.0)
                            .min_size(egui::vec2((ui.available_width() - 8.0).max(80.0), 26.0)))
                            .on_hover_text("把当前配色/尺寸/样式/显示项存成一个新模板")
                            .clicked() {
                            self.dlg_save = true;
                            self.dlg_name.clear();
                        }
                    });

                    egui::CollapsingHeader::new(hdr("文字覆写", "机型 · 参数 · 作者 · 位置", p))
                        .default_open(false)
                        .show_background(true)
                        .show(ui, |ui| {
                    group(ui, p, "文字覆写", |ui| {
                        ui.label(egui::RichText::new("留空 = 用照片 EXIF；填了则覆盖显示").size(9.5).color(p.mute));
                        let mut ch = false;
                        for (label, hint, key) in [
                            ("机型", "例如 Leica Q3", 0u8),
                            ("参数", "75mm f/2.8 1/200s ISO 100", 1),
                            ("作者", "例如 YG", 2),
                            ("位置", "例如 31.23°N 121.47°E", 3),
                        ] {
                            let buf = match key {
                                0 => &mut self.ov_model,
                                1 => &mut self.ov_params,
                                2 => &mut self.ov_artist,
                                _ => &mut self.ov_gps,
                            };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(label).size(10.0).color(p.dim));
                                let w = (ui.available_width() - 4.0).max(60.0);
                                ch |= ui.add_sized([w, 21.0],
                                    egui::TextEdit::singleline(buf)
                                        .hint_text(egui::RichText::new(hint).size(9.5))
                                        .font(egui::TextStyle::Small)).changed();
                            });
                        }
                        if ch { self.dirty = true; self.settings_dirty = true; }
                        ui.add_space(3.0);
                        if ui.add(egui::Button::new(egui::RichText::new("清空覆写").size(10.5))
                            .fill(p.card_hi).corner_radius(10.0)
                            .min_size(egui::vec2((ui.available_width() - 8.0).max(80.0), 24.0))).clicked() {
                            self.ov_model.clear();
                            self.ov_params.clear();
                            self.ov_artist.clear();
                            self.ov_gps.clear();
                            self.dirty = true; self.settings_dirty = true;
                        }
                    });
                    });

                    egui::CollapsingHeader::new(hdr("排版", "位置 · 字号 · 字体", p))
                        .default_open(std::env::var("YK_PANEL").is_ok())
                        .show_background(true)
                        .show(ui, |ui| {
                    group(ui, p, "排版", |ui| {
                        // 锁定排版：默认锁定，左键拖动只平移画布，避免切窗口时把字拖歪
                        let mut locked = self.lock_layout;
                        if ui
                            .add(egui::Checkbox::new(
                                &mut locked,
                                egui::RichText::new("锁定排版（左键拖动 = 平移画布）").size(10.0).color(p.dim),
                            ))
                            .on_hover_text("勾选后左键拖动只平移预览，不会移动文字块；取消勾选才能拖动文字。中键/右键始终平移。")
                            .changed()
                        {
                            self.lock_layout = locked;
                            self.settings_dirty = true;
                        }
                        ui.add_space(2.0);
                        ui.label(egui::RichText::new(if self.lock_layout {
                            "编辑对象（先取消锁定，再在预览上拖动）"
                        } else {
                            "编辑对象（在预览上拖动可移动）"
                        }).size(10.0).color(p.mute));
                        ui.horizontal(|ui| {
                            for (i, label) in [(0u8, "机型"), (1, "参数"), (2, "副行"), (3, "图标")] {
                                let sel = self.edit_target == i;
                                let clicked = ui.add_enabled_ui(caps.off, |ui| {
                                    chip_btn(ui, p, label, sel, 10.0, egui::vec2(48.0, 22.0)).clicked()
                                }).inner;
                                if clicked {
                                    self.edit_target = i;
                                    self.settings_dirty = true;
                                }
                            }
                        });
                        if !caps.off {
                            ui.label(egui::RichText::new("当前版式不支持拖动/偏移，置灰项不生效").size(9.5).color(p.mute));
                        }
                        ui.add_space(2.0);
                        let (ox, oy) = match self.edit_target {
                            0 => (self.off_model[0], self.off_model[1]),
                            1 => (self.off_param[0], self.off_param[1]),
                            2 => (self.off_sub[0], self.off_sub[1]),
                            _ => (self.off_logo[0], self.off_logo[1]),
                        };
                        let mut nx = ox;
                        let mut ny = oy;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("X").size(10.0).color(p.dim));
                            if ui.add_enabled(caps.off, egui::Slider::new(&mut nx, -40.0..=40.0).suffix("%")).changed() {
                                self.set_offset(0, nx);
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Y").size(10.0).color(p.dim));
                            if ui.add_enabled(caps.off, egui::Slider::new(&mut ny, -40.0..=40.0).suffix("%")).changed() {
                                self.set_offset(1, ny);
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                        if ui.add_enabled(caps.off, egui::Button::new(egui::RichText::new("位置归零").size(10.0))
                            .fill(p.card_hi).corner_radius(10.0)
                            .min_size(egui::vec2((ui.available_width() - 8.0).max(60.0), 22.0))).clicked() {
                            match self.edit_target {
                                0 => self.off_model = [0.0, 0.0],
                                1 => self.off_param = [0.0, 0.0],
                                2 => self.off_sub = [0.0, 0.0],
                                _ => self.off_logo = [0.0, 0.0],
                            }
                            self.dirty = true; self.settings_dirty = true;
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("图标大小").size(10.0).color(p.dim));
                            if ui.add_enabled(caps.scale_logo, egui::Slider::new(&mut self.scale_logo, 0.3..=3.0).suffix("×")).changed() {
                                self.dirty = true; self.settings_dirty = true;
                            }
                        });
                        for (label, key) in [("机型字号", 0u8), ("参数字号", 1), ("副行字号", 2)] {
                            let mut v = match key { 0 => self.scale_model, 1 => self.scale_param, _ => self.scale_sub };
                            let en = match key { 0 => caps.scale_model, 1 => caps.scale_param, _ => caps.scale_sub };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(label).size(10.0).color(p.dim));
                                if ui.add_enabled(en, egui::Slider::new(&mut v, 0.4..=2.5).suffix("×")).changed() {
                                    match key {
                                        0 => self.scale_model = v,
                                        1 => self.scale_param = v,
                                        _ => self.scale_sub = v,
                                    }
                                    self.dirty = true; self.settings_dirty = true;
                                }
                            });
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("字体").size(10.0).color(p.dim));
                            // 先克隆名字列表，避免与后续 &mut self 冲突
                            let names: Vec<String> =
                                self.fonts.iter().map(|f| f.name.clone()).collect();
                            let mut pick: Option<String> = None;
                            egui::ComboBox::from_id_salt("font")
                                .selected_text(egui::RichText::new(&self.font_name).size(10.0))
                                .width(100.0)
                                .show_ui(ui, |ui| {
                                    for n in &names {
                                        if ui
                                            .selectable_label(self.font_name == *n, n.as_str())
                                            .clicked()
                                        {
                                            pick = Some(n.clone());
                                        }
                                    }
                                });
                            if let Some(n) = pick {
                                self.font_name = n;
                                self.apply_font();
                            }
                            if ui.add(egui::Button::new(egui::RichText::new("＋导入").size(9.5).color(p.dim))
                                    .fill(p.card_hi).corner_radius(9.0).min_size(egui::vec2(46.0, 20.0)))
                                .on_hover_text("导入 .ttf / .otf 到 exe 同级 fonts/ 目录，立即出现在下拉里")
                                .clicked() {
                                self.import_fonts();
                            }
                            if ui.add(egui::Button::new(egui::RichText::new("目录").size(9.5).color(p.mute))
                                    .fill(p.card).corner_radius(9.0).min_size(egui::vec2(36.0, 20.0)))
                                .on_hover_text(if self.fonts.len() > FONTS.len() {
                                    format!("打开 fonts/ 目录（已加载 {} 个自定义字体）", self.fonts.len() - FONTS.len())
                                } else {
                                    "打开 fonts/ 目录：把字体文件丢进去，重启即可选".to_string()
                                })
                                .clicked() {
                                let _ = std::process::Command::new("explorer").arg(fonts_dir()).spawn();
                            }
                        });
                    });
                        });

                    egui::CollapsingHeader::new(hdr("输出", "格式 · 画质 · 尺寸 · 可恢复", p))
                        .default_open(false)
                        .show_background(true)
                        .show(ui, |ui| {
                    group(ui, p, "输出", |ui| {
                        let can_crop = {
                            let tpl = self.template_at(self.tpl_idx).unwrap_or_default();
                            // 纯加边模板才能裁切还原；成品被缩放后索引会失配
                            matches!(tpl.mode.as_str(), "mat" | "strip") && tpl.shape.is_none()
                                && self.max_side == 0
                        };
                        ui.label(egui::RichText::new("可恢复方式").size(10.0).color(p.mute));
                        ui.horizontal(|ui| {
                            for (v, label, tip) in [
                                (0u8, "纯成品", "不留任何恢复信息，最干净"),
                                (1u8, "裁切", "只记裁切参数（+100 字节），裁掉边框拿回原图，PSNR≈60dB"),
                                (2u8, "内嵌", "附原图原始字节，可字节级还原，体积约翻倍"),
                            ] {
                                let enabled = v != 1 || can_crop;
                                let sel = self.restore_mode == v;
                                let txt = egui::RichText::new(label).size(10.0)
                                    .color(if sel { ON_ACCENT }
                                           else if enabled { p.dim } else { p.mute });
                                let mut btn = egui::Button::new(txt)
                                    .fill(if sel { ACCENT } else { p.card_hi })
                                    .corner_radius(11.0)
                                    .min_size(egui::vec2(52.0, 22.0));
                                if !enabled { btn = btn.fill(p.card).stroke(egui::Stroke::new(1.0_f32, p.line)); }
                                let resp = ui.add_enabled(enabled, btn);
                                let why = if self.max_side > 0 {
                                    "已选「最长边」缩放，裁切索引会失配；请改用内嵌"
                                } else {
                                    "该模板无法靠裁切还原（文字压在照片上或做过裁切），只能用内嵌模式"
                                };
                                let resp = if enabled { resp.on_hover_text(tip) }
                                           else { resp.on_disabled_hover_text(why) };
                                if resp.clicked() {
                                    self.restore_mode = v;
                                    self.settings_dirty = true;
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.add_space(2.0);
                        ui.label(egui::RichText::new("导出格式").size(10.0).color(p.mute));
                        ui.horizontal(|ui| {
                            for (v, label) in [("jpg", "JPG"), ("png", "PNG")] {
                                let sel = self.out_format == v;
                                if chip_btn(ui, p, label, sel, 10.0, egui::vec2(52.0, 22.0)).clicked() {
                                    self.out_format = v.to_string();
                                    self.settings_dirty = true;
                                }
                            }
                        });
                        if self.out_format == "jpg" {
                            let mut q = self.quality as i32;
                            if ui.add(egui::Slider::new(&mut q, 60..=100).text("画质")).changed() {
                                self.quality = q as u8;
                                self.settings_dirty = true;
                            }
                        }
                        ui.label(egui::RichText::new("最长边").size(10.0).color(p.mute));
                        ui.horizontal(|ui| {
                            for (v, label) in [(0u32, "原始"), (4096, "4096"), (2560, "2560"), (1920, "1920")] {
                                let sel = self.max_side == v;
                                if chip_btn(ui, p, label, sel, 10.0, egui::vec2(48.0, 22.0)).clicked() {
                                    self.max_side = v;
                                    // 缩放后裁切索引会失配，自动退回内嵌
                                    if v > 0 && self.restore_mode == 1 {
                                        self.restore_mode = 2;
                                        self.status = "已改用「内嵌」：缩放后无法用裁切还原".into();
                                    }
                                    self.settings_dirty = true;
                                }
                            }
                        });
                        ui.add_space(2.0);
                        if ui.add(egui::Button::new(egui::RichText::new("还原目录里的成品").size(11.0))
                            .fill(p.card_hi)
                            .corner_radius(10.0)
                            .min_size(egui::vec2(ui.available_width() - 8.0, 26.0)))
                            .clicked() {
                            self.restore_all();
                        }
                    });
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let bw = ((ui.available_width() - 8.0) / 2.0).max(60.0);
                        if ui.add(egui::Button::new(egui::RichText::new("导出当前").size(12.0)
                                .color(p.txt))
                            .fill(p.card_hi)
                            .corner_radius(12.0)
                            .min_size(egui::vec2(bw, 38.0))).clicked() {
                            self.do_export(true);
                        }
                        if ui.add(egui::Button::new(egui::RichText::new("导出全部")
                                .size(12.0).strong().color(ON_ACCENT))
                            .min_size(egui::vec2(bw, 38.0))
                            .corner_radius(12.0)
                            .fill(ACCENT)).clicked() {
                            self.do_export(false);
                        }
                    });
                });
            });

        // 参数有变化就记一条撤销点
        if self.dirty {
            self.track();
        }
    }
}
