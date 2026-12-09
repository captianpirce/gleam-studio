// 左栏模板卡片

impl App {
    fn ui_left(&mut self, ctx: &egui::Context, p: Pal) {
        // 拼图工作台有自己的左栏
        if self.mode == WorkspaceMode::Collage {
            return self.ui_left_collage(ctx, p);
        }
        if self.mode == WorkspaceMode::Develop {
            return self.ui_left_develop(ctx, p);
        }
        // ---------------- 左栏：模板卡片 ----------------
        egui::SidePanel::left("tpl")
            .exact_width(248.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.surface).inner_margin(egui::Margin::symmetric(14, 12)))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [egui::pos2(panel_rect.right() + 14.0, panel_rect.top() - 12.0),
                     egui::pos2(panel_rect.right() + 14.0, panel_rect.bottom() + 12.0)],
                    egui::Stroke::new(1.0_f32, p.line),
                );
                self.ensure_thumbs(ctx);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                    ui.label(egui::RichText::new("模板").size(11.0).color(p.dim));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let te = ui.add_sized([116.0, 22.0],
                                     egui::TextEdit::singleline(&mut self.filter)
                                         .hint_text("搜索模板").font(egui::FontId::proportional(10.5)));
                        if self.filter_focus {
                            te.request_focus();
                            self.filter_focus = false;
                        }
                    });
                });
                // 第一级：功能模块（多个模板归一个模块）；第二级才是模块内的分组与卡片
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for &m in MODULES {
                        let n = self.templates.iter().filter(|(k, _)| tpl_module(k) == m).count();
                        if n == 0 {
                            continue;
                        }
                        let sel = self.module == m;
                        let label = format!("{} {}", m, n);
                        if chip_btn(ui, p, &label, sel, 10.0, egui::vec2(0.0, 20.0)).clicked() && !sel {
                            // 换模块时清掉搜索，避免选中一个不在结果里的模板
                            self.filter.clear();
                            self.set_module(m);
                        }
                    }
                });
                ui.add_space(6.0);
                let items = self.tpl_filtered();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let mut last_group = "";
                    for (idx, cn) in items {
                        // 上一轮可能删掉了模板，items 里存的旧下标会越界
                        if idx >= self.templates.len() {
                            continue;
                        }
                        let grp = tpl_group(&self.templates[idx].0);
                        if grp != last_group {
                            last_group = grp;
                            let col = if grp.starts_with("我的") { ACCENT } else { p.mute };
                            ui.label(egui::RichText::new(grp).size(10.0).color(col));
                        }
                        let key = self.templates[idx].0.clone();
                        // 删除会重建 self.templates，本轮之后不能再按下标取
                        let desc = self.templates[idx].1.desc.clone().unwrap_or_default();
                        let selected = idx == self.tpl_idx;
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(CARD_W, CARD_H), egui::Sense::click());
                        if !ui.is_rect_visible(rect) { continue; }
                        let hover = ctx.animate_bool(resp.id, resp.hovered());
                        let bg = if selected { p.card_hi } else {
                            let c = p.card;
                            egui::Color32::from_rgb(
                                (c.r() as f32 + 9.0 * hover) as u8,
                                (c.g() as f32 + 9.0 * hover) as u8,
                                (c.b() as f32 + 11.0 * hover) as u8)
                        };
                        ui.painter().rect_filled(rect, 16.0, bg);
                        if selected {
                            ui.painter().rect_stroke(rect, 16.0,
                                egui::Stroke::new(1.0_f32, ACCENT), egui::StrokeKind::Inside);
                        }
                        // 缩略图
                        let img_rect = egui::Rect::from_min_size(
                            rect.min + egui::vec2(8.0, 8.0),
                            egui::vec2(THUMB_W as f32, THUMB_H as f32));
                        if let Some(t) = self.thumbs.get(&key) {
                            ui.painter().image(t.id(), img_rect,
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                egui::Color32::WHITE);
                        } else {
                            ui.painter().rect_filled(img_rect, 8.0, p.card_hi);
                        }
                        // 名字
                        ui.painter().text(rect.min + egui::vec2(11.0, CARD_H - 26.0),
                                          egui::Align2::LEFT_TOP, &cn,
                                          egui::FontId::proportional(12.0),
                                          if selected { p.txt } else { p.dim });
                        let is_user = key.starts_with("my:");
                        if is_user {
                            let xr = egui::Rect::from_center_size(
                                egui::pos2(rect.right() - 16.0, rect.top() + 16.0),
                                egui::vec2(22.0, 22.0));
                            let del = ui.interact(xr, ui.id().with(&key),
                                                  egui::Sense::click());
                            let hov = del.hovered();
                            ui.painter().circle_filled(xr.center(), 9.0,
                                if hov { RED.gamma_multiply(0.85) } else { p.card_hi });
                            ui.painter().text(xr.center(), egui::Align2::CENTER_CENTER, "×",
                                egui::FontId::proportional(13.0),
                                if hov { egui::Color32::WHITE } else { p.mute });
                            if del.clicked() {
                                self.delete_template(&key);
                                // 删除会重建并重排 templates，本帧剩余卡片的下标已失效
                                break;
                            }
                        }
                        if resp.clicked() && idx != self.tpl_idx {
                            self.set_tpl(idx);
                        }
                        // 右键菜单：存为我的模板 / 重命名 / 删除
                        let mut deleted = false;
                        resp.context_menu(|ui| {
                            ui.set_min_width(152.0);
                            if ui.button("存为我的模板…").clicked() {
                                if self.tpl_idx != idx {
                                    self.set_tpl(idx);
                                }
                                self.dlg_name = self.unique_tpl_name(&format!("{} 副本", cn));
                                self.pending_rename = None;
                                self.dlg_save = true;
                                ui.close_menu();
                            }
                            if is_user {
                                ui.separator();
                                if ui.button("重命名…").clicked() {
                                    self.dlg_name = cn.clone();
                                    self.pending_rename = Some(key.clone());
                                    self.dlg_save = true;
                                    ui.close_menu();
                                }
                                if ui.button("删除").clicked() {
                                    self.delete_template(&key);
                                    deleted = true;
                                    ui.close_menu();
                                }
                            }
                        });
                        if deleted {
                            break;
                        }
                        resp.on_hover_text(desc);
                    }
                });
            });
    }
}
