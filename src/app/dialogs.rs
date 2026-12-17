//! Pop-up windows: add download, progress, options, delete, properties.

use super::closing::BackgroundMode;
use super::*;
use crate::engine;
use crate::icons::Icon;
use crate::theme::ThemeMode;
use crate::widgets::{
    button, button_width, card, check_row, disclosure, dropdown, field, field_full, form_field, hint, icon_button, kv, kv_text, message, notice, number_field, plain_button, primary_button,
    secondary_button, section_title, segment_bar, segmented, segmented_width, sheet, small_button, stepper, switch, ButtonKind, ButtonSize,
    FlowChannel, FlowState,
};
use eframe::egui::RichText;

fn browse_folder(current: &mut String) {
    if let Some(p) = rfd::FileDialog::new().set_directory(current.as_str()).pick_folder() {
        *current = p.display().to_string();
    }
}

/// A folder field with a Browse button at its right end. True when the path changed.
pub(super) fn path_field(ui: &mut egui::Ui, text: &mut String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let bw = button_width(ui, ButtonSize::Regular, false, "浏览…");
        let w = (ui.available_width() - bw - ui.spacing().item_spacing.x).max(80.0);
        changed |= ui.add(field(text).desired_width(w)).changed();
        if button(ui, ButtonKind::Outline, "浏览…").clicked() {
            browse_folder(text);
            changed = true;
        }
    });
    changed
}

/// The names of the queues or categories as options for a drop-down.
pub(super) fn options_of(names: &[String]) -> Vec<(String, String)> {
    names.iter().map(|n| (n.clone(), display_name(n))).collect()
}

impl App {
    pub(super) fn add_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.add.take() else { return };
        let cat_names: Vec<String> = self.settings.categories.iter().map(|c| c.name.clone()).collect();
        let queue_names: Vec<String> = self.settings.queues.iter().map(|q| q.name.clone()).collect();
        let (cats, queues) = (options_of(&cat_names), options_of(&queue_names));
        let pal = theme::current(ctx);
        let mut result: Option<bool> = None;
        let mut cancel = false;
        let out = sheet("add", "新建下载").width(580.0).show(ctx, |s| {
            s.body(|ui| {
                if let Some(src) = &d.from_outside {
                    notice(ui, Icon::Info, src, pal.blue_tint, pal.blue_ink);
                    ui.add_space(10.0);
                }
                form_field(ui, "网址", |ui| {
                    let r = field_full(ui, &mut d.url, "https://…");
                    if !d.focused {
                        r.request_focus();
                        d.focused = true;
                    }
                    if r.changed() && !d.name_edited {
                        d.name = engine::file_name_from_url(d.url.trim());
                        d.category = self.cat_of(&d.name);
                        d.folder = self.folder_for(&d.category).display().to_string();
                    }
                });
                form_field(ui, "另存为", |ui| {
                    if field_full(ui, &mut d.name, "文件名").changed() {
                        d.name_edited = true;
                    }
                });
                ui.columns(2, |cols| {
                    form_field(&mut cols[0], "分类", |ui| {
                        let before = d.category.clone();
                        let w = ui.available_width();
                        dropdown(ui, "add_cat", w, &cats, &mut d.category);
                        if before != d.category {
                            d.folder = self.folder_for(&d.category).display().to_string();
                        }
                    });
                    form_field(&mut cols[1], "加入队列", |ui| {
                        let w = ui.available_width();
                        dropdown(ui, "add_queue", w, &queues, &mut d.queue).on_hover_text("“稍后下载”将把它放入的位置");
                    });
                });
                form_field(ui, "保存到", |ui| {
                    path_field(ui, &mut d.folder);
                });
                form_field(ui, "描述", |ui| {
                    field_full(ui, &mut d.description, "可选备注");
                });
                disclosure(ui, "add_more", "更多选项（登录、来源页、校验值）", |ui| {
                    ui.add_space(4.0);
                    form_field(ui, "来源页面", |ui| {
                        field_full(ui, &mut d.referer, "链接来源的页面（部分站点需要）");
                    });
                    ui.columns(2, |cols| {
                        form_field(&mut cols[0], "用户名", |ui| {
                            field_full(ui, &mut d.user, "");
                        });
                        form_field(&mut cols[1], "密码", |ui| {
                            let w = ui.available_width();
                            ui.add(field(&mut d.pass).password(true).desired_width(w));
                        });
                    });
                    form_field(ui, "SHA-256 校验值", |ui| {
                        field_full(ui, &mut d.expected_sha, "可选：下载完成后校验");
                    });
                });
                if let Some(e) = &d.error {
                    ui.add_space(4.0);
                    message(ui, e, true);
                }
            });
            s.footer_split(
                |ui| {
                    if plain_button(ui, "取消").clicked() {
                        cancel = true;
                    }
                },
                |ui| {
                    let start = primary_button(ui, "开始下载");
                    if start.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        result = Some(true);
                    }
                    if secondary_button(ui, "稍后下载").on_hover_text("加入上方所选的队列").clicked() {
                        result = Some(false);
                    }
                },
            );
        });
        if out.close || cancel {
            return;
        }
        if let Some(now) = result {
            d.error = None;
            match self.add_download(&d, now) {
                Ok(_) => return,
                Err(e) => d.error = Some(e),
            }
        }
        self.add = Some(d);
    }

    pub(super) fn progress_windows(&mut self, ctx: &egui::Context) {
        let ids: Vec<u64> = self.progress_open.iter().copied().collect();
        for id in ids {
            let Some(idx) = self.items.iter().position(|i| i.id == id) else {
                self.progress_open.remove(&id);
                continue;
            };
            if self.progress_mini.contains(&id) {
                self.mini_progress(ctx, id);
                continue;
            }
            let mut act: Option<&str> = None;
            let mut details = self.details_open.contains(&id);
            let mut lim_on = self.items[idx].limit_kbps > 0;
            let mut lim_val: u64 = if lim_on { self.items[idx].limit_kbps } else { 256 };
            let (mut close, minimize) = {
                let item = &self.items[idx];
                let st = item.status();
                let pal = theme::current(ctx);
                let title = format!("{:.0}% {}", item.progress() * 100.0, item.name);
                let pos = egui::pos2(280.0 + (id % 5) as f32 * 24.0, 120.0 + (id % 5) as f32 * 24.0);
                // The parts of the file as channels that run into it, with how fast each one goes.
                let segs = item.live.segments.lock().unwrap().clone();
                let channels = {
                    let key = egui::Id::unique(("flow_rates", id));
                    let mut rates = ctx.data(|d| d.get_temp::<crate::widgets::flow::Rates>(key)).unwrap_or_default();
                    let parts: Vec<(u64, bool)> = segs.iter().map(|s| (s.done.min(s.len()), s.finished())).collect();
                    let list = if parts.is_empty() {
                        // One connection (or not known yet): a single channel.
                        vec![FlowChannel { rate: 1.0, done: st == Status::Complete }]
                    } else {
                        rates.update(ctx.input(|i| i.time), &parts)
                    };
                    ctx.data_mut(|d| d.insert_temp(key, rates));
                    list
                };
                let flow_state = match st {
                    Status::Connecting | Status::Downloading => FlowState::Running,
                    Status::Complete => FlowState::Complete,
                    Status::Error => FlowState::Failed,
                    Status::Queued | Status::Paused => FlowState::Waiting,
                };
                let out = sheet(("progress", id), title).width(500.0).floating(pos).minimizable().show(ctx, |s| {
                    s.body(|ui| {
                        crate::widgets::flow(ui, ("progress", id), &channels, item.progress(), flow_state, 112.0);
                        ui.add_space(12.0);
                        kv(ui, "地址", |ui| {
                            ui.add(egui::Label::new(RichText::new(&item.url).color(pal.blue_ink)).truncate());
                        });
                        kv(ui, "状态", |ui| {
                            let text = match st {
                                Status::Error => item.live.error.lock().unwrap().clone().unwrap_or_else(|| "出错".into()),
                                s => item.live.note().unwrap_or_else(|| s.label().to_string()),
                            };
                            let col = if st == Status::Error { pal.red_ink } else { pal.label };
                            ui.add(egui::Label::new(RichText::new(text).family(theme::semibold()).color(col)).truncate());
                        });
                        kv_text(ui, "文件大小", &if item.total() > 0 { human_size(item.total()) } else { "未知".into() });
                        kv_text(
                            ui,
                            "已下载",
                            &if item.total() > 0 { format!("{} ({:.2} %)", human_size(item.done()), item.progress() * 100.0) } else { human_size(item.done()) },
                        );
                        kv_text(ui, "传输速率", &human_speed(item.speed()));
                        kv_text(ui, "剩余时间", &item.time_left());
                        kv_text(ui, "连接数", &item.live.connections.load(Ordering::Relaxed).to_string());
                        // With several networks chosen: what each one is carrying.
                        let nets = item.live.router.lock().unwrap().as_ref().map(|r| r.status());
                        for n in nets.into_iter().flatten() {
                            let text = if n.gone { "未连接".to_string() } else if n.resting { "暂未工作，休息中".to_string() } else { format!("{} · {} 个连接", human_speed(n.bytes_per_sec), n.connections) };
                            kv_text(ui, &format!("网络 {}", n.name), &text);
                        }
                        kv_text(
                            ui,
                            "续传能力",
                            if item.live.resumable.load(Ordering::Relaxed) {
                                "是"
                            } else if item.total() == 0 && st != Status::Complete {
                                "未知"
                            } else {
                                "否"
                            },
                        );
                        ui.add_space(10.0);
                        segment_bar(ui, item.progress(), item.total(), &segs);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label("限制此下载的速度");
                            ui.add_space(4.0);
                            switch(ui, &mut lim_on);
                            ui.add_space(4.0);
                            ui.add_enabled_ui(lim_on, |ui| number_field(ui, &mut lim_val, 1..=1_000_000, "KB/s", 130.0));
                        });
                        if details {
                            ui.add_space(6.0);
                            if segs.is_empty() {
                            message(ui, "单连接（服务器不允许分片）。", false);
                            } else {
                                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                                    egui::Grid::new(("segs", id)).num_columns(3).spacing([28.0, 6.0]).show(ui, |ui| {
                                        for h in ["分片", "已下载", "状态"] {
                                            ui.label(RichText::new(h).size(12.0).family(theme::semibold()).color(pal.tertiary));
                                        }
                                        ui.end_row();
                                        for (k, s) in segs.iter().enumerate() {
                                            ui.label((k + 1).to_string());
                                            ui.label(format!("{} / {}", human_size(s.done.min(s.len())), human_size(s.len())));
                                            ui.label(if s.finished() {
                                                "完成".to_string()
                                            } else if st == Status::Downloading {
                                                "正在接收数据…".to_string()
                                            } else {
                                                format!("{:.0}%", s.done as f64 / s.len().max(1) as f64 * 100.0)
                                            });
                                            ui.end_row();
                                        }
                                    });
                                });
                            }
                        }
                    });
                    s.footer_split(
                        |ui| {
                            if small_button(ui, ButtonKind::Secondary, if details { "隐藏详情" } else { "显示详情" }).clicked() {
                                details = !details;
                            }
                        },
                        |ui| {
                            if st.is_active() {
                                 if primary_button(ui, "暂停").clicked() {
                                    act = Some("pause");
                                }
                            } else if st == Status::Complete {
                                 if primary_button(ui, "打开").clicked() {
                                    act = Some("open");
                                }
                                 if secondary_button(ui, "打开文件夹").clicked() {
                                    act = Some("folder");
                                }
                             } else if primary_button(ui, "继续").clicked() {
                                act = Some("resume");
                            }
                            if st == Status::Complete {
                                 if plain_button(ui, "关闭").clicked() {
                                    act = Some("close");
                                }
                             } else if plain_button(ui, "取消下载").on_hover_text("停止并从列表移除（已下载的内容会被删除）").clicked() {
                                act = Some("cancel");
                            }
                        },
                    );
                });
                (out.close, out.minimize)
            };
            let new_limit = if lim_on { lim_val.max(1) } else { 0 };
            if new_limit != self.items[idx].limit_kbps {
                self.items[idx].set_limit(new_limit);
                self.dirty = true;
            }
            if details {
                self.details_open.insert(id);
            } else {
                self.details_open.remove(&id);
            }
            match act {
                Some("pause") => self.stop_item(id),
                Some("resume") => self.start_item(id),
                // Cancel: stop it and ask to take it off the list (the question also deletes what was fetched).
                Some("cancel") => {
                    self.stop_item(id);
                    close = true;
                    self.ask_delete(vec![id]);
                }
                Some("close") => close = true,
                Some("open") => open_path(&self.items[idx].path()),
                Some("folder") => open_path(&self.items[idx].folder),
                _ => {}
            }
            if minimize && !close {
                self.progress_mini.insert(id);
            }
            if close {
                self.progress_open.remove(&id);
                self.progress_mini.remove(&id);
            }
        }
    }

    /// A progress window shrunk to a small bar: the name, how far it is, the speed, and the buttons that matter.
    /// Several of them stack up in the bottom right corner; they can be dragged anywhere.
    fn mini_progress(&mut self, ctx: &egui::Context, id: u64) {
        use crate::icons;
        use crate::widgets::{capsule_bar, elided_tooltip, icon_button_at, indeterminate_bar, truncated};
        use eframe::egui::{CornerRadius, FontId, Frame, Rect, Sense, Stroke, UiBuilder, Vec2};
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            self.progress_mini.remove(&id);
            return;
        };
        let (pal, d) = (theme::current(ctx), theme::design(ctx));
        let st = item.status();
        let n = self.progress_mini.iter().position(|m| *m == id).unwrap_or(0) as f32;
        let edge = if ctx.global_style().visuals.dark_mode { pal.separator_strong } else { pal.separator };
        let frame = Frame::NONE.fill(pal.raised).corner_radius(CornerRadius::same(d.radius_lg)).stroke(Stroke::new(1.0, edge)).shadow(theme::shadow(ctx, crate::theme::Elevation::Dialog));
        let mut act: Option<&str> = None;
        egui::Window::new(format!("mini progress {id}"))
            .id(egui::Id::unique(("sdm_mini_progress", id)))
            .title_bar(false)
            .frame(frame)
            .resizable(false)
            .collapsible(false)
            .constrain(true)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -(40.0 + n * 90.0)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(340.0, 78.0), Sense::hover());
                let p = ui.painter().clone();
                icons::file_tile(&p, Rect::from_min_size(rect.min + Vec2::new(12.0, 10.0), Vec2::splat(32.0)), &item.category);
                let left = rect.left() + 12.0 + 32.0 + 10.0;
                let buttons = 3.0 * 28.0 + 8.0;
                let name = truncated(&p, &item.name, FontId::new(d.body, theme::semibold()), pal.label, (rect.right() - left - buttons - 6.0).max(40.0));
                let name_pos = egui::pos2(left, rect.top() + 11.0);
                elided_tooltip(ui, &name, name_pos, &item.name, ("mini_name", id));
                p.galley(name_pos, name, pal.label);
                let (line, colour) = match st {
                    Status::Downloading => (format!("{:.0}%  ·  {}  ·  {}", item.progress() * 100.0, human_speed(item.speed()), item.time_left()), pal.secondary),
                    Status::Paused if item.total() > 0 => (format!("{:.0}%  ·  已暂停", item.progress() * 100.0), pal.secondary),
                    Status::Paused => ("已暂停".to_string(), pal.secondary),
                    Status::Connecting => ("连接中…".to_string(), pal.secondary),
                    Status::Queued => ("等待中".to_string(), pal.secondary),
                    Status::Complete => ("已完成".to_string(), pal.green_ink),
                    Status::Error => (item.live.error.lock().unwrap().clone().unwrap_or_else(|| "出错了".into()), pal.red_ink),
                };
                let line_text = line.clone();
                let line = truncated(&p, &line, FontId::proportional(d.caption), colour, (rect.right() - left - 12.0).max(40.0));
                let line_pos = egui::pos2(left, rect.top() + 33.0);
                elided_tooltip(ui, &line, line_pos, &line_text, ("mini_line", id));
                p.galley(line_pos, line, colour);
                // The bar along the bottom.
                let bar = Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.bottom() - 18.0), Vec2::new(rect.width() - 24.0, 6.0));
                let mut child = ui.new_child(UiBuilder::new().max_rect(bar));
                let colour = match st {
                    Status::Complete => pal.green,
                    Status::Error => pal.red,
                    Status::Downloading => pal.accent,
                    _ => pal.orange,
                };
                if st == Status::Connecting || (st == Status::Downloading && item.total() == 0) {
                    indeterminate_bar(&mut child, 6.0);
                } else {
                    capsule_bar(&mut child, egui::Id::unique(("mini_bar", id)), if st == Status::Complete { 1.0 } else { item.progress() }, colour, 6.0, None);
                }
                // Buttons: pause or resume (or open), back to the full window, close.
                let primary = match st {
                    Status::Downloading | Status::Connecting => (Icon::Pause, "暂停", "pause"),
                    Status::Complete => (Icon::File, "打开文件", "open"),
                    _ => (Icon::Resume, "继续", "resume"),
                };
                let right = rect.right() - 10.0;
        for (k, (icon, tip, key)) in [primary, (Icon::CaretUp, "返回完整窗口", "expand"), (Icon::Close, "关闭（下载继续）", "close")].into_iter().enumerate() {
                    let r = Rect::from_center_size(egui::pos2(right - 14.0 - (2 - k) as f32 * 28.0 + 0.0, rect.top() + 24.0), Vec2::splat(28.0));
                    if icon_button_at(ui, r, icon, tip, egui::Id::unique(("mini_btn", id, key))).clicked() {
                        act = Some(key);
                    }
                }
            });
        match act {
            Some("pause") => self.stop_item(id),
            Some("resume") => self.start_item(id),
            Some("open") => {
                if let Some(i) = self.items.iter().find(|i| i.id == id) {
                    open_path(&i.path());
                }
            }
            Some("expand") => {
                self.progress_mini.remove(&id);
            }
            Some("close") => {
                self.progress_mini.remove(&id);
                self.progress_open.remove(&id);
            }
            _ => {}
        }
    }

    pub(super) fn options_window(&mut self, ctx: &egui::Context) {
        let Some(mut s) = self.options.take() else { return };
        // Both footer closures report here, so it is a Cell rather than two mutable borrows.
        let chosen = std::cell::Cell::new(None::<bool>);
        let link = self.web_link();
        let out = sheet("options", "选项").width(620.0).show(ctx, |sh| {
            sh.body(|ui| options_body(ui, &mut s, link.as_deref()));
            sh.footer_split(
                |ui| {
                    if plain_button(ui, "取消").clicked() {
                        chosen.set(Some(false));
                    }
                },
                |ui| {
                    if primary_button(ui, "保存").clicked() {
                        chosen.set(Some(true));
                    }
                },
            );
        });
        let mut result = chosen.get();
        if out.close && result.is_none() {
            result = Some(false);
        }
        match result {
            Some(true) => {
                // Queues and schedules have their own windows; keep their current state.
                s.queues = self.settings.queues.clone();
                s.schedule = self.settings.schedule.clone();
                s.site_logins.retain(|l| !l.site.trim().is_empty());
                let mut seen = Vec::new();
                for c in &mut s.categories {
                    c.name = c.name.trim().to_string();
                    while seen.contains(&c.name) {
                        c.name.push_str(" 2");
                    }
                    seen.push(c.name.clone());
                }
                if s.launch_at_login != self.settings.launch_at_login {
                    let done = if s.launch_at_login { crate::autostart::enable() } else { crate::autostart::disable() };
                    if let Err(e) = done {
                        self.toast(format!("无法更改开机自启动设置：{e}"));
                        s.launch_at_login = self.settings.launch_at_login;
                    }
                }
                self.settings = s;
                self.fix_settings();
                self.apply_settings();
                self.dirty = true;
            }
            Some(false) => {}
            None => self.options = Some(s),
        }
    }

    pub(super) fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.delete.take() else { return };
        let chosen = std::cell::Cell::new(None::<bool>);
        let any_done = d.ids.iter().any(|id| self.items.iter().any(|i| i.id == *id && i.status() == Status::Complete));
        // Unfinished downloads: how much of them is on the disk and goes with them.
        let partial: u64 = d.ids.iter().filter_map(|id| self.items.iter().find(|i| i.id == *id)).filter(|i| i.status() != Status::Complete).map(|i| i.done()).sum();
        let out = sheet("delete", "从列表移除？").width(440.0).show(ctx, |s| {
            s.body(|ui| {
                ui.label(if d.ids.len() == 1 { "此下载将被从列表移除。".to_string() } else { format!("这 {} 个下载将被从列表移除。", d.ids.len()) });
                if partial > 0 {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("已下载的部分（{}）也会被删除。", human_size(partial))).color(theme::current(ui.ctx()).secondary));
                }
                if any_done {
                    ui.add_space(8.0);
                    check_row(ui, &mut d.delete_files, "同时从磁盘删除已下载的文件");
                }
            });
            s.footer_split(
                |ui| {
                    if plain_button(ui, "取消").clicked() {
                        chosen.set(Some(false));
                    }
                },
                |ui| {
                    if button(ui, ButtonKind::Danger, "移除").clicked() {
                        chosen.set(Some(true));
                    }
                },
            );
        });
        let mut result = chosen.get();
        if out.close && result.is_none() {
            result = Some(false);
        }
        match result {
            Some(true) => {
                let ids = d.ids.clone();
                self.remove_items(&ids, d.delete_files);
            }
            Some(false) => {}
            None => self.delete = Some(d),
        }
    }

    pub(super) fn properties_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.properties else { return };
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            self.properties = None;
            return;
        };
        let pal = theme::current(ctx);
        let mut close = false;
        let mut verify = false;
        let out = sheet("properties", "文件属性").width(580.0).show(ctx, |s| {
            s.body(|ui| {
                kv_text(ui, "文件名", &item.name);
                kv_text(ui, "分类", &display_name(&item.category));
                kv_text(ui, "保存到", &item.folder.display().to_string());
                kv_text(ui, "地址", &item.url);
                if !item.referer.is_empty() {
                    kv_text(ui, "来源页面", &item.referer);
                }
                kv_text(ui, "大小", &human_size(item.total()));
                kv_text(ui, "状态", item.status().label());
                kv_text(ui, "添加时间", &item.added);
                ui.add_space(8.0);
                form_field(ui, "描述", |ui| {
                    field_full(ui, &mut item.description, "可选备注");
                });
                form_field(ui, "期望的 SHA-256", |ui| {
                    field_full(ui, &mut item.expected_sha, "粘贴来自网站的校验值");
                });
                let done = item.status() == Status::Complete;
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(done && !item.is_checking, |ui| {
                        if button(ui, ButtonKind::Outline, "校验 SHA-256").clicked() {
                            verify = true;
                        }
                    });
                    if item.is_checking {
                        crate::widgets::arc_loader(ui, 18.0);
                        ui.label(RichText::new("正在校验…").color(pal.secondary));
                    }
                    if let Some(c) = &item.check {
                        let col = match item.check_state {
                            CheckState::Match => pal.green_ink,
                            CheckState::Mismatch => pal.red_ink,
                            _ => pal.secondary,
                        };
                        let r = ui.add(egui::Label::new(RichText::new(c).color(col)).truncate().sense(egui::Sense::click()));
                        if r.on_hover_text("点击复制").clicked() {
                            ui.ctx().copy_text(c.trim_start_matches("SHA-256: ").to_string());
                        }
                    }
                });
            });
            s.footer_split(
                |ui| {
                    if plain_button(ui, "关闭").clicked() {
                        close = true;
                    }
                },
                |ui| {
                    ui.add_enabled_ui(item.status() == Status::Complete, |ui| {
                        if primary_button(ui, "打开").clicked() {
                            open_path(&item.path());
                        }
                    });
                    if secondary_button(ui, "打开文件夹").clicked() {
                        open_path(&item.folder);
                    }
                },
            );
        });
        item.expected_sha = item.expected_sha.trim().to_ascii_lowercase();
        if verify {
            self.verify(id);
        }
        if out.close || close {
            self.properties = None;
            self.dirty = true;
        }
    }
}

/// The network cards that are connected, looked up at most every 3 seconds.
fn connected_networks(ui: &egui::Ui) -> Vec<crate::netroute::Iface> {
    // The sample window (--screenshot) shows made-up networks instead of this computer's.
    if ui.data(|d| d.get_temp::<bool>(egui::Id::unique("sdm_demo_networks"))).unwrap_or(false) {
        use crate::netroute::{Iface, Kind};
        let sample = |name: &str, last: u8, kind| Iface { name: name.into(), addr: std::net::IpAddr::from([192, 168, 1, last]), index: None, kind };
        return vec![sample("Wi-Fi", 20, Kind::Wifi), sample("以太网", 21, Kind::Ethernet), sample("手机热点", 22, Kind::Phone)];
    }
    let id = egui::Id::unique("sdm_connected_networks");
    let now = ui.input(|i| i.time);
    if let Some((at, list)) = ui.data(|d| d.get_temp::<(f64, Vec<crate::netroute::Iface>)>(id))
        && now - at < 3.0
    {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
        return list;
    }
    let list = crate::netroute::interfaces();
    ui.data_mut(|d| d.insert_temp(id, (now, list.clone())));
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
    list
}

/// Options > Networks: spread each download over several network cards at once.
fn networks_card(ui: &mut egui::Ui, s: &mut Settings) {
    // Screenshots (--show networks) start with this card in view.
    if ui.data(|d| d.get_temp::<bool>(egui::Id::unique("sdm_scroll_networks"))).unwrap_or(false) {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    section_title(ui, "网络");
    let nets = connected_networks(ui);
    let switch_w = crate::widgets::switch::switch_size(ui.ctx()).x;
    card(ui, |g| {
        g.toggle("同时通过多个网络下载", Some("将 Wi-Fi、以太网、手机热点等合并为一个更快的下载。"), &mut s.multi_network);
        if !s.multi_network {
            return;
        }
        g.toggle("自动使用所有已连接的网络", Some("也包括之后插入的网络，例如 USB 联网的手机。VPN 连接时自动退让。"), &mut s.networks_auto);
        if nets.is_empty() {
            g.custom(48.0, |ui| {
                ui.label("未找到已连接的网络。");
            });
        }
        for n in &nets {
            // By hand the switch means "use it"; in automatic mode it means "do not leave it out".
            let mut on = if s.networks_auto { !s.networks_off.contains(&n.name) } else { s.networks.contains(&n.name) };
            let sub = format!("{} · {}", n.kind.label(), n.addr);
            if g.row(&n.name, Some(&sub), switch_w, |ui| switch(ui, &mut on)).changed() {
                let list = if s.networks_auto { &mut s.networks_off } else { &mut s.networks };
                list.retain(|x| x != &n.name);
                if on != s.networks_auto {
                    list.push(n.name.clone());
                }
            }
        }
    });
    if s.multi_network {
        let text = if s.networks_auto {
        "每个下载都会同时使用所有已连接的网络，速度相加。关闭某个网络即可将其排除（例如按流量计费的手机）。下载过程中插入或断开的网卡会在数秒内被采用或跳过。"
        } else {
            "选择两个或更多。每个下载将同时使用所选的所有网络，速度相加。下载过程中插入或断开的所选网卡会在数秒内被采用或跳过。"
        };
        hint(ui, text);
    }
}

/// Options > Web interface: use the downloads from a browser on this computer.
fn web_card(ui: &mut egui::Ui, s: &mut Settings, link: Option<&str>) {
    section_title(ui, "Web 界面");
    // The room the two buttons of the Link row need (measured before the card borrows the ui).
    let buttons_w = button_width(ui, ButtonSize::Regular, false, "打开") + button_width(ui, ButtonSize::Regular, false, "复制") + ui.spacing().item_spacing.x;
    card(ui, |g| {
        g.toggle("通过 Web 浏览器使用 Swift 下载管理器", Some("仅本机可以访问。"), &mut s.web_enabled);
        if !s.web_enabled {
            return;
        }
        g.row("端口", None, 130.0, |ui| number_field(ui, &mut s.web_port, 1024..=65535, "", 130.0));
        match link {
            Some(link) => {
                g.row("链接", Some("其中包含密钥：请像对待密码一样保管。"), buttons_w, |ui| {
                    if primary_button(ui, "打开").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                    }
                    if secondary_button(ui, "复制").clicked() {
                        ui.ctx().copy_text(link.to_string());
                    }
                });
            }
            None => {
                g.custom(52.0, |ui| {
                    ui.label(RichText::new("点击保存即可启动；链接会显示在这里。").color(theme::current(ui.ctx()).secondary));
                });
            }
        }
    });
    if s.web_enabled {
        hint(ui, "需要本程序（或其托盘图标）正在运行。");
    }
}

/// Options for the WinUI 3 theme: the material behind the window, the accent and the transparency switch of Windows.
fn winui_card(ui: &mut egui::Ui, s: &mut Settings) {
    use crate::theme::winui::{runtime, Accent, Backdrop};
    /// The accent colours Windows itself offers (a selection of them).
    const PRESETS: [u32; 16] = [0xFFB900, 0xF7630C, 0xDA3B01, 0xE81123, 0xEA005E, 0xC239B3, 0x8764B8, 0x0078D4, 0x0063B1, 0x00B7C3, 0x038387, 0x10893E, 0x107C10, 0x7A7574, 0x68768A, 0x767676];
    section_title(ui, "WinUI 3");
    let material_w = segmented_width(ui, &["Mica", "Mica Alt", "Acrylic", "无"]);
    let now = runtime();
    card(ui, |g| {
        g.row(
            "窗口背景材质",
            Some("窗口由什么构成：壁纸经模糊和着色（Mica）、更强的着色（Mica Alt），或更薄、更鲜艳的材质（Acrylic）。"),
            material_w,
            |ui| segmented(ui, &[(Backdrop::Mica, "Mica"), (Backdrop::MicaAlt, "Mica Alt"), (Backdrop::Acrylic, "Acrylic"), (Backdrop::None, "无")], &mut s.winui_backdrop),
        );
        let mut system = s.winui_accent.is_none();
        g.toggle("使用 Windows 的强调色", Some("跟随“设置 > 个性化 > 颜色”，在应用运行时也会跟随。"), &mut system);
        if system != s.winui_accent.is_none() {
            s.winui_accent = if system { None } else { Some(u32::from_be_bytes([0, now.accent.base.r(), now.accent.base.g(), now.accent.base.b()])) };
        }
        if let Some(chosen) = s.winui_accent {
            g.free(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for preset in PRESETS {
                        let colour = egui::Color32::from_rgb((preset >> 16) as u8, (preset >> 8) as u8, preset as u8);
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                        let r = egui::CornerRadius::same(theme::design(ui.ctx()).radius_sm);
                        ui.painter().rect_filled(rect, r, colour);
                        if chosen == preset {
                            ui.painter().rect_stroke(rect.expand(2.0), r, egui::Stroke::new(2.0, theme::current(ui.ctx()).label), egui::StrokeKind::Outside);
                        }
                        if resp.on_hover_text(format!("#{preset:06X}")).clicked() {
                            s.winui_accent = Some(preset);
                        }
                    }
                });
                ui.add_space(8.0);
                // Any other colour, as #RRGGBB.
                let id = egui::Id::unique("winui_accent_hex");
                let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| format!("#{chosen:06X}"));
                let shown = format!("#{chosen:06X}");
                if !ui.memory(|m| m.has_focus(id.with("edit"))) && !text.eq_ignore_ascii_case(&shown) && Accent::parse_hex(&text).is_none_or(|v| v != chosen) {
                    text = shown;
                }
                ui.horizontal(|ui| {
                ui.label("其他颜色");
                    let edited = ui.add(field(&mut text).id(id.with("edit")).desired_width(110.0).hint_text("#0078D4")).changed();
                    if edited && let Some(v) = Accent::parse_hex(&text) {
                        s.winui_accent = Some(v);
                    }
                });
                ui.data_mut(|d| d.insert_temp(id, text));
            });
        }
        g.toggle("跟随 Windows 的透明效果设置", Some("当 Windows 关闭透明效果时，窗口变为不透明。"), &mut s.winui_follow_effects);
    });
    let in_use = match now.material {
        Backdrop::None if s.winui_backdrop != Backdrop::None => "当前未显示任何材质：Windows 已关闭透明效果、启用了高对比度主题，或当前不是 Windows。颜色为不透明。".to_string(),
        Backdrop::None => "窗口为不透明。".to_string(),
        m => format!("当前显示：{}。", m.name()),
    };
    hint(ui, &in_use);
}

fn options_body(ui: &mut egui::Ui, s: &mut Settings, web_link: Option<&str>) {
    let pal = theme::current(ui.ctx());
    section_title(ui, "下载");
    form_field(ui, "下载文件夹", |ui| {
        let mut f = s.folder.display().to_string();
        if path_field(ui, &mut f) {
            s.folder = PathBuf::from(f);
        }
    });
    card(ui, |g| {
        g.toggle("为每个分类使用子文件夹", None, &mut s.per_category_folders);
        g.row("每个下载的连接数", Some("每个下载会被分成这么多部分。"), 130.0, |ui| stepper(ui, &mut s.connections, 1..=32));
        g.row("出错后的重试次数", None, 130.0, |ui| stepper(ui, &mut s.retries, 0..=20));
        g.row("速度限制", None, 51.0 + 8.0 + 150.0, |ui| {
            ui.add_enabled_ui(s.limit_on, |ui| number_field(ui, &mut s.limit_kbps, 1..=1_000_000, "KB/s", 150.0));
            switch(ui, &mut s.limit_on)
        });
        g.row("代理", None, 51.0 + 8.0 + 210.0, |ui| {
            let w = 210.0;
            ui.add_enabled(s.proxy_on, field(&mut s.proxy).hint_text("http://host:port").desired_width(w));
            switch(ui, &mut s.proxy_on)
        });
    });
    section_title(ui, "窗口");
    card(ui, |g| {
        g.toggle("下载开始时显示进度窗口", None, &mut s.show_progress);
        g.toggle("下载完成时显示窗口", None, &mut s.show_complete);
    });
    section_title(ui, "捕获链接");
    card(ui, |g| {
        g.toggle("监视剪贴板", Some("对复制的文件链接提示下载。"), &mut s.watch_clipboard);
        g.toggle("接受浏览器插件的下载", Some("需要重启应用才能生效。"), &mut s.browser_listen);
        g.enable(s.browser_listen);
        g.toggle("立即开始浏览器下载", Some("不再先询问。"), &mut s.browser_start_now);
    });
    // Screenshots (--show appearance) start with this card in view.
    if ui.data(|d| d.get_temp::<bool>(egui::Id::unique("sdm_scroll_appearance"))).unwrap_or(false) {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    section_title(ui, "外观");
    let mode_w = segmented_width(ui, &["自动", "浅色", "深色"]);
    card(ui, |g| {
        g.row("模式", None, mode_w, |ui| segmented(ui, &[(ThemeMode::System, "自动"), (ThemeMode::Light, "浅色"), (ThemeMode::Dark, "深色")], &mut s.theme));
        g.free(|ui| {
            ui.label(egui::RichText::new("主题").size(theme::design(ui.ctx()).body).color(theme::current(ui.ctx()).label));
            ui.add_space(10.0);
            crate::widgets::theme_picker(ui, &mut s.color_theme);
        });
    });
    if s.color_theme == crate::theme::ColorTheme::WinUi {
        // Screenshots (--show winui) start with this card in view.
        if ui.data(|d| d.get_temp::<bool>(egui::Id::unique("sdm_scroll_winui"))).unwrap_or(false) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        winui_card(ui, s);
    }
    networks_card(ui, s);
    web_card(ui, s, web_link);
    section_title(ui, "后台运行");
    let close_w = segmented_width(ui, &["询问", "继续运行", "退出"]);
    card(ui, |g| {
        g.row("关闭窗口时", None, close_w, |ui| segmented(ui, &[(BackgroundMode::Ask, "询问"), (BackgroundMode::Keep, "继续运行"), (BackgroundMode::Quit, "退出")], &mut s.background));
        g.toggle("开机自启动，并在后台运行", None, &mut s.launch_at_login);
    });
    hint(ui, "后台运行会保持下载、队列和浏览器插件继续工作，并在托盘显示图标。");
    section_title(ui, "更新");
    card(ui, |g| {
        g.toggle("自动检查更新", Some("每天一次。“帮助 > 检查更新”会列出所有版本，也包括可回退的旧版本。"), &mut s.update_check);
    });
    section_title(ui, "AI 助手");
    card(ui, |g| {
        g.toggle("允许 AI 助手添加、暂停和移除下载（MCP）", Some("它们不能删除文件或选择文件夹。可执行的操作、限制与设置见“帮助 > AI 助手…”"), &mut s.mcp_enabled);
    });
    ui.add_space(10.0);
    disclosure(ui, "opt_categories", "分类（文件类型和文件夹）", |ui| {
        ui.add_space(4.0);
        let mut remove = None;
        for (k, c) in s.categories.iter_mut().enumerate() {
            let general = c.name == "General";
            card(ui, |g| {
                g.free(|ui| {
                    ui.horizontal(|ui| {
                        let total = ui.available_width();
                        ui.add_enabled(!general, field(&mut c.name).desired_width(150.0).hint_text("名称"));
                        ui.add(field(&mut c.exts).desired_width((total - 150.0 - 36.0 - 16.0).max(60.0)).hint_text(if general { "其他所有类型" } else { "zip rar 7z" }));
                        ui.add_enabled_ui(!general, |ui| {
                            if icon_button(ui, Icon::Close, "删除此分类").clicked() {
                                remove = Some(k);
                            }
                        });
                    });
                    ui.add_space(2.0);
                    path_field(ui, &mut c.folder);
                });
            });
            ui.add_space(8.0);
        }
        if let Some(k) = remove {
            s.categories.remove(k);
        }
        if crate::widgets::small_icon_label_button(ui, ButtonKind::Secondary, Icon::Plus, "添加分类").clicked() {
            let pos = s.categories.iter().position(|c| c.name == "General").unwrap_or(s.categories.len());
            s.categories.insert(pos, CategoryDef { name: "新分类".into(), exts: String::new(), folder: String::new() });
        }
    });
    disclosure(ui, "opt_logins", "站点登录", |ui| {
        ui.add_space(4.0);
        ui.label(RichText::new("自动用于来自这些站点的下载。").color(pal.secondary));
        ui.add_space(6.0);
        let mut remove = None;
        for (k, l) in s.site_logins.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let total = ui.available_width();
                let each = ((total - 36.0 - 3.0 * 8.0) / 3.0).max(60.0);
                ui.add(field(&mut l.site).hint_text("example.com").desired_width(each));
                ui.add(field(&mut l.user).hint_text("用户名").desired_width(each));
                ui.add(field(&mut l.pass).hint_text("密码").password(true).desired_width(each));
                if icon_button(ui, Icon::Close, "删除此登录").clicked() {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            s.site_logins.remove(k);
        }
        if crate::widgets::small_icon_label_button(ui, ButtonKind::Secondary, Icon::Plus, "添加登录").clicked() {
            s.site_logins.push(SiteLogin::default());
        }
    });
    ui.add_space(8.0);
}
