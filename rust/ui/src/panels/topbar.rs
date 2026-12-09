// 自绘顶栏：左侧品牌与打开目录 + 中央三工作台切换 + 右侧跨工作台联动 / 主题 / 设置 / 窗口控制

impl App {
    fn open_folder_for_current_mode(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("选择照片文件夹")
            .pick_folder()
        {
            let fs = scan_dir(&dir);
            let n = fs.len();
            if self.mode == WorkspaceMode::Collage {
                self.collage.set_files(fs);
                if n == 0 {
                    self.show_toast("拼图目录中没有支持的照片格式");
                } else {
                    self.show_toast(format!("拼图工作台已载入 {} 张照片", n));
                }
            } else if self.mode == WorkspaceMode::Develop {
                self.develop.set_files(fs);
                if n == 0 {
                    self.show_toast("修图目录中没有支持的照片或 NEF/RAW");
                } else {
                    self.show_toast(format!("修图工作台已载入 {} 张照片", n));
                }
            } else {
                self.files = fs;
                self.file_idx = 0;
                self.zoom = 1.0;
                self.reset_caches();
                if n == 0 {
                    self.show_toast("该文件夹中没有支持的照片格式");
                } else {
                    self.show_toast(format!("相框工作台已载入 {} 张照片", n));
                }
                self.dirty = true;
                self.settings_dirty = true;
            }
        }
    }

    fn ui_topbar(&mut self, ctx: &egui::Context, p: Pal) {
        egui::TopBottomPanel::top("top")
            .exact_height(56.0)
            .frame(egui::Frame::NONE.fill(p.surface))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                // 底部 1px 极细分割线
                ui.painter().line_segment(
                    [egui::pos2(full.left(), full.bottom()), egui::pos2(full.right(), full.bottom())],
                    egui::Stroke::new(1.0_f32, p.line),
                );
                // 拖动整条顶栏移动窗口
                let drag = ui.interact(full, ui.id().with("dragbar"), egui::Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                // 双击标题栏空白处 = 最大化 / 还原
                if drag.double_clicked() {
                    let px = ctx
                        .input(|i| i.pointer.interact_pos().map(|q| q.x).unwrap_or(0.0));
                    if px > full.min.x + 310.0 && px < full.max.x - 420.0 {
                        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                    }
                }

                // 左侧：品牌名 + 打开文件夹（给中央三工作台切换留出充足呼吸空间）
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            full.min + egui::vec2(20.0, 13.0),
                            egui::vec2(310.0, 30.0),
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.horizontal_centered(|ui| {
                    ui.label(egui::RichText::new("拾光室").size(16.5).strong().color(p.txt));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("GLEAM STUDIO").size(9.0).color(p.mute));
                    ui.add_space(12.0);
                    if pill(ui, p, "打开文件夹", false, 84.0)
                        .on_hover_text(format!("打开照片文件夹（{}）", self.shortcuts.open_folder.display()))
                        .clicked()
                    {
                        self.open_folder_for_current_mode();
                    }
                });

                // 中央：三工作台滑动切换「相框 | 拼图 | 修图」
                let seg = egui::vec2(216.0, 30.0);
                let mut mid = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_center_size(
                            egui::pos2(full.center().x, full.center().y),
                            seg,
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                mid.horizontal_centered(|ui| {
                    let cur = match self.mode {
                        WorkspaceMode::Frame => 0,
                        WorkspaceMode::Collage => 1,
                        WorkspaceMode::Develop => 2,
                    };
                    if let Some(pick) = segmented_switch_3(
                        ui,
                        p,
                        "workspace_mode_switch_3",
                        ["相框", "拼图", "修图"],
                        cur,
                        216.0,
                        30.0,
                    ) {
                        self.mode = match pick {
                            0 => WorkspaceMode::Frame,
                            1 => WorkspaceMode::Collage,
                            _ => WorkspaceMode::Develop,
                        };
                    }
                });

                // 右侧：双向工作台联动 + 主题 / 设置 / 窗口控制（导出按钮统一收归右栏，避免重复拥挤）
                let mut right = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(full.max.x - 420.0, full.min.y + 13.0),
                            egui::vec2(408.0, 30.0),
                        ))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                right.horizontal_centered(|ui| {
                    if win_btn(ui, p, 2).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if win_btn(ui, p, 1).clicked() {
                        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                    }
                    if win_btn(ui, p, 0).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    ui.add_space(6.0);
                    if settings_btn(ui, p, self.dlg_settings).clicked() {
                        self.dlg_settings = !self.dlg_settings;
                    }
                    if theme_toggle_btn(ui, p, self.dark).clicked() {
                        self.dark = !self.dark;
                        self.settings_dirty = true;
                    }
                    ui.add_space(6.0);
                    match self.mode {
                        WorkspaceMode::Collage => {
                            if pill(ui, p, "发往相框", false, 78.0)
                                .on_hover_text("将当前拼图（含文字与贴纸）送入相框工作台继续套外框")
                                .clicked()
                            {
                                self.send_collage_to_frame();
                            }
                            if pill(ui, p, "发往修图", false, 78.0)
                                .on_hover_text("将当前拼图成品送入修图工作台调色或裁剪")
                                .clicked()
                            {
                                self.send_collage_to_develop();
                            }
                        }
                        WorkspaceMode::Develop => {
                            if pill(ui, p, "发往相框", false, 78.0)
                                .on_hover_text("将当前修图成品（含 EXIF 与 ICC）送入相框工作台")
                                .clicked()
                            {
                                self.send_develop_to_frame();
                            }
                            if pill(ui, p, "发往拼图", false, 78.0)
                                .on_hover_text("将当前修图成品送入拼图工作台")
                                .clicked()
                            {
                                self.send_develop_to_collage();
                            }
                        }
                        WorkspaceMode::Frame => {
                            if pill(ui, p, "发往拼图", false, 78.0)
                                .on_hover_text("将当前带相框的成品直接送入拼图工作台")
                                .clicked()
                            {
                                self.send_frame_to_collage();
                            }
                            if pill(ui, p, "发往修图", false, 78.0)
                                .on_hover_text("将当前照片送入修图工作台调色或裁剪")
                                .clicked()
                            {
                                self.send_frame_to_develop();
                            }
                        }
                    }
                });
            });
    }
}
