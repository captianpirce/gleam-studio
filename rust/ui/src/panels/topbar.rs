// 自绘顶栏（原 main.rs::update 内联，纯移动）

impl App {
    fn ui_topbar(&mut self, ctx: &egui::Context, p: Pal) {
        // ---------------- 自绘顶栏 ----------------
        egui::TopBottomPanel::top("top")
            .exact_height(62.0)
            .frame(egui::Frame::NONE.fill(p.surface))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                // 拖动整条顶栏移动窗口
                let drag = ui.interact(full, ui.id().with("dragbar"), egui::Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                // 双击标题栏 = 最大化 / 还原（补回无边框窗口缺失的原生习惯）
                if drag.double_clicked() {
                    let px = ctx
                        .input(|i| i.pointer.interact_pos().map(|q| q.x).unwrap_or(0.0));
                    if px < full.max.x - 520.0 {
                        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                    }
                }

                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            full.min + egui::vec2(24.0, 16.0),
                            egui::vec2(full.width() - 200.0, 30.0)))
                        .layout(*ui.layout()));
                child.horizontal_centered(|ui| {
                    ui.label(egui::RichText::new("映框TT").size(17.0).strong().color(p.txt));
                    ui.add_space(3.0);
                    ui.label(egui::RichText::new("FRAME STUDIO").size(9.0).color(p.mute));
                });

                // 中央：相框 / 拼图 工作台切换（Ctrl+1 / Ctrl+2）
                let seg = egui::vec2(148.0, 28.0);
                let mut mid = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_center_size(
                            egui::pos2(full.center().x, full.min.y + 31.0),
                            seg))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)));
                mid.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                    if chip_btn(ui, p, "相框", self.mode == WorkspaceMode::Frame, 11.0,
                                egui::vec2(66.0, 26.0))
                        .on_hover_text("单图相框（Ctrl+1）")
                        .clicked()
                    {
                        self.mode = WorkspaceMode::Frame;
                    }
                    if chip_btn(ui, p, "拼图", self.mode == WorkspaceMode::Collage, 11.0,
                                egui::vec2(66.0, 26.0))
                        .on_hover_text("多图拼图（Ctrl+2）")
                        .clicked()
                    {
                        self.mode = WorkspaceMode::Collage;
                    }
                });

                // 右侧：功能按钮 + 窗口按钮
                let mut right = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(full.max.x - 520.0, full.min.y + 16.0),
                            egui::vec2(520.0, 30.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)));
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
                    let icon = if self.dark { "日" } else { "夜" };
                    if ui.add(egui::Button::new(egui::RichText::new(icon).size(11.5).color(p.dim))
                        .fill(p.card).corner_radius(7.0).min_size(egui::vec2(30.0, 26.0)))
                        .on_hover_text(if self.dark { "切换到日间模式（白底）" } else { "切换到夜间模式（黑底）" })
                        .clicked() {
                        self.dark = !self.dark;
                        self.settings_dirty = true;
                    }
                    ui.add_space(6.0);
                    if self.mode == WorkspaceMode::Collage {
                        if pill(ui, p, "导出拼图", true, 88.0).clicked() {
                            self.do_export_collage(ctx);
                        }
                    } else if pill(ui, p, "导出全部", true, 88.0).clicked() {
                        self.do_export(false);
                    }
                    if pill(ui, p, "打开文件夹", false, 88.0).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.files = scan_dir(&dir);
                            self.file_idx = 0;
                            self.reset_caches();
                            self.status = format!("{} 张照片", self.files.len());
                            self.dirty = true; self.settings_dirty = true;
                        }
                    }
                });
            });
    }
}
