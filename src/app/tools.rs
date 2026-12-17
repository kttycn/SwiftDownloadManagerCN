//! More windows: batch download, scheduler, queues, download complete, browser integration, AI assistants, about.

use super::actions::{expand_pattern, normalize_time};
use super::dialogs::{options_of, path_field};
use super::mcp_cmds::AiState;
use super::*;
use crate::icons::{self, Icon};
use crate::widgets::{
    button, card, check_row, dropdown, field, field_full, field_multiline, form_field, icon_button, message, number_field, plain_button, primary_button, secondary_button, segmented, segmented_width, sheet,
    small_button, stepper, time_wheels, ButtonKind, truncated,
};
use eframe::egui::{FontId, RichText, Sense};

const ADDON_FILES: [(&str, &[u8]); 9] = [
    ("manifest.json", include_bytes!("../../browser-extension/manifest.json")),
    ("background.js", include_bytes!("../../browser-extension/background.js")),
    ("popup.html", include_bytes!("../../browser-extension/popup.html")),
    ("popup.js", include_bytes!("../../browser-extension/popup.js")),
    ("README.txt", include_bytes!("../../browser-extension/README.txt")),
    ("icons/icon-16.png", include_bytes!("../../browser-extension/icons/icon-16.png")),
    ("icons/icon-32.png", include_bytes!("../../browser-extension/icons/icon-32.png")),
    ("icons/icon-48.png", include_bytes!("../../browser-extension/icons/icon-48.png")),
    ("icons/icon-128.png", include_bytes!("../../browser-extension/icons/icon-128.png")),
];

/// Write the browser add-on into `dir/swift-download-manager-addon`.
pub fn save_addon(dir: &std::path::Path) -> std::io::Result<PathBuf> {
    let out = dir.join("swift-download-manager-addon");
    std::fs::create_dir_all(out.join("icons"))?;
    for (name, text) in ADDON_FILES {
        std::fs::write(out.join(name), text)?;
    }
    Ok(out)
}

impl App {
    pub(super) fn batch_window(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.batch.take() else { return };
        let queue_names: Vec<String> = self.settings.queues.iter().map(|q| q.name.clone()).collect();
        if !queue_names.contains(&b.queue) {
            b.queue = MAIN_QUEUE.to_string();
        }
        let queues = options_of(&queue_names);
        let pal = theme::current(ctx);
        let mut cancel = false;
        let mut result: Option<bool> = None;
        let urls: Result<Vec<String>, String> = if b.pattern_mode {
            expand_pattern(b.pattern.trim(), b.from, b.to, b.width)
        } else {
            Ok(b.links.split_whitespace().map(|s| s.to_string()).collect())
        };
        let ok = urls.as_ref().is_ok_and(|l| !l.is_empty());
        let out = sheet("batch", "批量下载").width(600.0).show(ctx, |s| {
            s.body(|ui| {
                let w = segmented_width(ui, &["链接列表", "编号链接（模式）"]);
                ui.horizontal(|ui| {
                    ui.set_width(w);
                    segmented(ui, &[(false, "链接列表"), (true, "编号链接（模式）")], &mut b.pattern_mode);
                });
                ui.add_space(12.0);
                if b.pattern_mode {
                    form_field(ui, "带 * 的地址（* 处填入编号）", |ui| {
                        field_full(ui, &mut b.pattern, "https://example.com/photos/img*.jpg");
                    });
                    ui.columns(3, |cols| {
                        form_field(&mut cols[0], "从", |ui| {
                            let w = ui.available_width();
                            number_field(ui, &mut b.from, 0..=1_000_000, "", w);
                        });
                        form_field(&mut cols[1], "到", |ui| {
                            let w = ui.available_width();
                            number_field(ui, &mut b.to, 0..=1_000_000, "", w);
                        });
                        form_field(&mut cols[2], "位数", |ui| {
                            let w = ui.available_width();
                            number_field(ui, &mut b.width, 1..=8, "", w).on_hover_text("两位数字会把 1 变成 01");
                        });
                    });
                } else {
                    form_field(ui, "粘贴链接，每行一个", |ui| {
                        let w = ui.available_width();
                        ui.add(field_multiline(&mut b.links, 8).desired_width(w).hint_text("https://example.com/file1.zip\nhttps://example.com/file2.zip"));
                    });
                }
                form_field(ui, "保存到", |ui| {
                    path_field(ui, &mut b.folder);
                });
                form_field(ui, "加入队列", |ui| {
                    let w = ui.available_width();
                    dropdown(ui, "batch_queue", w, &queues, &mut b.queue);
                });
                ui.add_space(4.0);
                match &urls {
                    Ok(list) if !list.is_empty() => {
                        ui.label(RichText::new(format!("{} 个链接", list.len())).family(theme::semibold()));
                        for u in list.iter().take(3) {
                            ui.add(egui::Label::new(RichText::new(u).size(12.5).color(pal.secondary)).truncate());
                        }
                        if list.len() > 3 {
                            ui.label(RichText::new("…").color(pal.secondary));
                        }
                    }
                    Ok(_) => message(ui, "还没有链接。", false),
                    Err(e) => message(ui, e, true),
                }
                if let Some(e) = &b.error {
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
                    ui.add_enabled_ui(ok, |ui| {
                        if primary_button(ui, "现在下载全部").clicked() {
                            result = Some(true);
                        }
                        if secondary_button(ui, "加入队列").clicked() {
                            result = Some(false);
                        }
                    });
                },
            );
        });
        if out.close || cancel {
            return;
        }
        if let (Some(start), Ok(list)) = (result, &urls) {
            let folder = (!b.folder.trim().is_empty()).then(|| PathBuf::from(b.folder.trim()));
            let q = b.queue.clone();
            match self.add_many(list, folder, start, &q, "") {
                Ok(n) => {
                    self.toast(format!("已添加 {n} 个下载"));
                    return;
                }
                Err(e) => b.error = Some(e),
            }
        }
        self.batch = Some(b);
    }

    pub(super) fn scheduler_window(&mut self, ctx: &egui::Context) {
        let Some((qname, mut s)) = self.scheduler.take() else { return };
        let mut result = None;
        let mut switch_to: Option<String> = None;
        let mut start_now = false;
        let names: Vec<String> = self.settings.queues.iter().map(|q| q.name.clone()).collect();
        let options = options_of(&names);
        let queued = self.items.iter().filter(|i| i.status() == Status::Queued && i.queue.as_deref() == Some(qname.as_str())).count();
        let pal = theme::current(ctx);
        let bad = (s.start_on && normalize_time(&s.start_time).is_empty()) || (s.stop_on && normalize_time(&s.stop_time).is_empty());
        let out = sheet("scheduler", "计划任务").width(540.0).show(ctx, |sh| {
            sh.body(|ui| {
                ui.horizontal(|ui| {
                    let mut chosen = qname.clone();
                    dropdown(ui, "sched_q", 200.0, &options, &mut chosen);
                    if chosen != qname {
                        switch_to = Some(chosen);
                    }
                    ui.label(RichText::new(format!("{queued} 个下载等待中")).color(pal.secondary));
                });
                ui.add_space(10.0);
                let repeat_w = segmented_width(ui, &["每天", "仅一次"]);
                let done_w = segmented_width(ui, &["不操作", "关闭应用"]);
                card(ui, |g| {
                    g.toggle("在以下时间启动队列", None, &mut s.start_on);
                    if s.start_on {
                        g.custom(104.0, |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| time_wheels(ui, egui::Id::unique(("sched_start", &qname)), &mut s.start_time));
                        });
                    }
                    g.toggle("在以下时间停止队列", None, &mut s.stop_on);
                    if s.stop_on {
                        g.custom(104.0, |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| time_wheels(ui, egui::Id::unique(("sched_stop", &qname)), &mut s.stop_time));
                        });
                    }
                    g.row("重复", None, repeat_w, |ui| segmented(ui, &[(true, "每天"), (false, "仅一次")], &mut s.daily));
                    g.row("队列完成后", None, done_w, |ui| segmented(ui, &[(WhenDone::Nothing, "不操作"), (WhenDone::ExitApp, "关闭应用")], &mut s.when_done));
                });
                ui.add_space(8.0);
                if bad {
                    message(ui, "请按小时和分钟填写时间，例如 02:30 或 23:15。", true);
                }
                message(ui, &format!("当前时间：{}", chrono::Local::now().format("%H:%M")), false);
            });
            sh.footer_split(
                |ui| {
                    if small_button(ui, ButtonKind::Secondary, "立即启动队列").clicked() {
                        start_now = true;
                    }
                },
                |ui| {
                    ui.add_enabled_ui(!bad, |ui| {
                        if primary_button(ui, "保存").clicked() {
                            result = Some(true);
                        }
                    });
                    if plain_button(ui, "取消").clicked() {
                        result = Some(false);
                    }
                },
            );
        });
        if out.close && result.is_none() {
            result = Some(false);
        }
        if start_now {
            self.start_queue(&qname);
        }
        if let Some(n) = switch_to {
            self.open_scheduler(&n);
            return;
        }
        match result {
            Some(true) => {
                s.start_time = normalize_time(&s.start_time).max("00:00".into());
                s.stop_time = normalize_time(&s.stop_time).max("00:00".into());
                // Allow a time set for later today to fire today.
                s.last_start.clear();
                s.last_stop.clear();
                if let Some(q) = self.settings.queues.iter_mut().find(|q| q.name == qname) {
                    q.schedule = s;
                }
                self.dirty = true;
                self.toast(format!("已保存队列 {qname} 的计划"));
            }
            Some(false) => {}
            None => self.scheduler = Some((qname, s)),
        }
    }

    /// Create, rename and remove queues, and set how many downloads each runs at once.
    pub(super) fn queues_window(&mut self, ctx: &egui::Context) {
        if !self.queues_open {
            return;
        }
        let mut remove: Option<String> = None;
        let mut renames: Vec<(String, String)> = Vec::new();
        let mut add = false;
        let mut sched: Option<String> = None;
        let mut new_name = std::mem::take(&mut self.new_queue);
        let mut changed = false;
        let pal = theme::current(ctx);
        let out = sheet("queues", "队列").width(560.0).show(ctx, |s| {
            s.body(|ui| {
                ui.label(RichText::new("每个队列一次下载若干个文件，并可以有自己的计划。").color(pal.secondary));
                ui.add_space(10.0);
                let sched_w = crate::widgets::button_width(ui, crate::widgets::ButtonSize::Small, false, "计划任务");
                card(ui, |g| {
                    for q in self.settings.queues.iter_mut() {
                        g.custom(64.0, |ui| {
                            let main = q.name == MAIN_QUEUE;
                            let total = ui.available_width();
                            let stepper_w = 128.0;
                            let name_w = (total - stepper_w - sched_w - 36.0 - 3.0 * 8.0).max(80.0);
                            let mut name = q.name.clone();
                            if ui.add_enabled(!main, field(&mut name).desired_width(name_w)).changed() {
                                renames.push((q.name.clone(), name.clone()));
                            }
                            changed |= stepper(ui, &mut q.max_parallel, 1..=8).on_hover_text("此队列一次运行多少个下载").changed();
                            if small_button(ui, ButtonKind::Secondary, "计划任务").clicked() {
                                sched = Some(q.name.clone());
                            }
                            ui.add_enabled_ui(!main, |ui| {
                                if icon_button(ui, Icon::Delete, "删除（其下载保留在列表中）").clicked() {
                                    remove = Some(q.name.clone());
                                }
                            });
                        });
                    }
                });
                ui.add_space(14.0);
                form_field(ui, "新建队列", |ui| {
                    ui.horizontal(|ui| {
                        let bw = crate::widgets::button_width(ui, crate::widgets::ButtonSize::Regular, false, "添加队列");
                        let w = (ui.available_width() - bw - ui.spacing().item_spacing.x).max(80.0);
                        ui.add(field(&mut new_name).hint_text("队列名称").desired_width(w));
                        ui.add_enabled_ui(!new_name.trim().is_empty(), |ui| {
                            if button(ui, ButtonKind::Secondary, "添加队列").clicked() {
                                add = true;
                            }
                        });
                    });
                });
            });
        });
        for (old, new) in renames {
            let new = new.trim().to_string();
            if new.is_empty() || self.settings.queues.iter().any(|q| q.name == new) {
                continue;
            }
            if let Some(q) = self.settings.queues.iter_mut().find(|q| q.name == old) {
                q.name = new.clone();
            }
            for i in &mut self.items {
                if i.queue.as_deref() == Some(old.as_str()) {
                    i.queue = Some(new.clone());
                }
            }
            if self.running.remove(&old) {
                self.running.insert(new.clone());
            }
            if self.filter == Filter::Queue(old.clone()) {
                self.filter = Filter::Queue(new);
            }
            self.dirty = true;
        }
        if let Some(name) = remove {
            self.stop_queue(&name);
            self.settings.queues.retain(|q| q.name != name);
            for i in &mut self.items {
                if i.queue.as_deref() == Some(name.as_str()) {
                    i.queue = None;
                    if i.status() == Status::Queued {
                        *i.live.status.lock().unwrap() = Status::Paused;
                    }
                }
            }
            if self.filter == Filter::Queue(name) {
                self.filter = Filter::All;
            }
            self.dirty = true;
        }
        if add {
            let n = new_name.trim().to_string();
            if self.settings.queues.iter().any(|q| q.name == n) {
                self.toast("已存在同名队列");
            } else {
                self.settings.queues.push(QueueDef { name: n, ..Default::default() });
                new_name.clear();
                self.dirty = true;
            }
        }
        self.new_queue = new_name;
        if let Some(q) = sched {
            self.open_scheduler(&q);
        }
        if out.close {
            self.queues_open = false;
        }
        if changed {
            self.dirty = true;
        }
    }

    /// Paste a fresh link for a download whose old link stopped working.
    pub(super) fn refresh_window(&mut self, ctx: &egui::Context) {
        let Some(mut r) = self.refresh.take() else { return };
        let Some(item) = self.items.iter().find(|i| i.id == r.id) else { return };
        let name = item.name.clone();
        let mut ok = false;
        let mut cancel = false;
        let pal = theme::current(ctx);
        let out = sheet("refresh", "刷新下载地址").width(560.0).show(ctx, |s| {
            s.body(|ui| {
                ui.label(RichText::new(&name).family(theme::semibold()));
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new("如果链接失效（许多站点的链接会过期），请重新打开下载页面，复制同一文件的新链接并粘贴到这里。下载将从停止处继续。").color(pal.secondary)).wrap());
                ui.add_space(10.0);
                form_field(ui, "新地址", |ui| {
                    field_full(ui, &mut r.url, "https://…");
                });
                if let Some(e) = &r.error {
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
                    if primary_button(ui, "使用此链接").clicked() {
                        ok = true;
                    }
                },
            );
        });
        if out.close || cancel {
            return;
        }
        if ok {
            let url = r.url.clone();
            match self.refresh_address(r.id, &url) {
                Ok(()) => {
                    self.toast("地址已更新");
                    return;
                }
                Err(e) => r.error = Some(e),
            }
        }
        self.refresh = Some(r);
    }

    pub(super) fn complete_windows(&mut self, ctx: &egui::Context) {
        let ids = self.completed.clone();
        for id in ids {
            let Some(item) = self.items.iter().find(|i| i.id == id) else {
                self.completed.retain(|c| *c != id);
                continue;
            };
            let act = std::cell::Cell::new(None::<&str>);
            let mut dont_show = !self.settings.show_complete;
            let pal = theme::current(ctx);
            let pos = egui::pos2(360.0 + (id % 4) as f32 * 20.0, 160.0 + (id % 4) as f32 * 20.0);
            let out = sheet(("complete", id), "下载完成").width(480.0).floating(pos).show(ctx, |s| {
                s.body(|ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), Sense::hover());
                        icons::file_tile(ui.painter(), r, &item.category);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let w = ui.available_width();
                            let g = truncated(ui.painter(), &item.name, FontId::new(16.0, theme::semibold()), pal.label, w);
                            let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                            crate::widgets::elided_tooltip(ui, &g, rect.min, &item.name, ("done_name", id));
                            ui.painter().galley(rect.min, g, pal.label);
                            ui.add(egui::Label::new(RichText::new(format!("{}  ·  {}", human_size(item.total()), item.folder.display())).size(12.5).color(pal.tertiary)).truncate());
                        });
                    });
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(&item.url).color(pal.blue_ink)).truncate());
                    if let Some(c) = &item.check {
                        let col = match item.check_state {
                            CheckState::Match => pal.green_ink,
                            CheckState::Mismatch => pal.red_ink,
                            _ => pal.secondary,
                        };
                        ui.label(RichText::new(c).color(col));
                    }
                    ui.add_space(6.0);
                    check_row(ui, &mut dont_show, "不再显示此窗口");
                });
                s.footer_split(
                    |ui| {
                        if plain_button(ui, "关闭").clicked() {
                            act.set(Some("close"));
                        }
                    },
                    |ui| {
                        if primary_button(ui, "打开").clicked() {
                            act.set(Some("open"));
                        }
                        if secondary_button(ui, "打开文件夹").clicked() {
                            act.set(Some("folder"));
                        }
                    },
                );
            });
            if dont_show == self.settings.show_complete {
                self.settings.show_complete = !dont_show;
                self.dirty = true;
            }
            match act.get() {
                Some("open") => open_path(&item.path()),
                Some("folder") => open_path(&item.folder),
                _ => {}
            }
            if out.close || act.get().is_some() {
                self.completed.retain(|c| *c != id);
            }
        }
    }

    pub(super) fn browser_window(&mut self, ctx: &egui::Context) {
        if !self.browser_open {
            return;
        }
        let pal = theme::current(ctx);
        let mut saved: Option<std::path::PathBuf> = None;
        let mut save_error: Option<String> = None;
        let mut close = false;
        let out = sheet("browser", "浏览器集成").width(560.0).backdrop_closes().show(ctx, |s| {
            s.body(|ui| {
                let (icon, tint, ink, text) = match (&self.listener, self.settings.browser_listen) {
                    (Ok(()), _) => (Icon::CheckCircle, pal.green_tint, pal.green_ink, format!("已就绪：应用可接收来自浏览器的下载（端口 {}）。", bridge::PORT)),
                    (Err(_), false) => (Icon::Info, pal.surface2, pal.secondary, "已在选项中关闭。".to_string()),
                    (Err(e), true) => (Icon::WarningCircle, pal.red_tint, pal.red_ink, format!("不可用：{e}。可能有另一份应用正在运行。")),
                };
                crate::widgets::notice(ui, icon, &text, tint, ink);
                ui.add_space(12.0);
                ui.add(egui::Label::new(RichText::new("浏览器插件会把你从 Chrome、Edge、Brave 或 Firefox 发起的下载发送到此应用，并在右键链接时添加“使用 Swift 下载管理器下载”。").color(pal.secondary)).wrap());
                ui.add_space(12.0);
                ui.label(RichText::new("安装方法").size(15.0).family(theme::semibold()));
                ui.add_space(4.0);
                step(ui, 1, "点击下方的“保存插件…”并选择一个文件夹。");
                step(ui, 2, "Chrome 或 Edge：打开扩展页面，开启开发者模式，点击“加载已解压的扩展程序”并选择保存的文件夹。");
                step(ui, 3, "Firefox：打开 about:debugging，选择“此 Firefox”，点击“临时载入附加组件”并选择保存文件夹中的 manifest.json。");
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new("没有插件时：复制下载链接，应用会提示下载（监视剪贴板），或直接带链接启动应用。").size(12.5).color(pal.tertiary)).wrap());
                ui.add_space(6.0);
                if check_row(ui, &mut self.settings.watch_clipboard, "监视剪贴板中的链接").changed() {
                    self.apply_settings();
                    self.dirty = true;
                }
            });
            s.footer_split(
                |ui| {
                    if plain_button(ui, "关闭").clicked() {
                        close = true;
                    }
                },
                |ui| {
                    if primary_button(ui, "保存插件…").clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        match save_addon(&dir) {
                            Ok(p) => saved = Some(p),
                            Err(e) => save_error = Some(format!("保存失败：{e}")),
                        }
                    }
                },
            );
        });
        if let Some(p) = saved {
            open_path(&p);
            self.toast(format!("已保存到 {}", p.display()));
        }
        if let Some(e) = save_error {
            self.toast(e);
        }
        if out.close || close {
            self.browser_open = false;
        }
    }

    /// Help > AI assistants: the switch, what assistants may do, the limits, what they did, and setup text to copy.
    pub(super) fn ai_window(&mut self, ctx: &egui::Context) {
        if !self.ai_open {
            self.ai_sites_text = None;
            return;
        }
        use crate::mcp::policy::{parse_sites, Level};
        // The sample window (--demo, screenshots) shows a placeholder instead of this machine's path.
        let exe = if self.demo { "/path/to/swift_download_manager".to_string() } else { std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "swift_download_manager".into()) };
        let (state, mut on) = (self.ai_state(), self.settings.mcp_enabled);
        let (code, desktop) = (crate::mcp::setup::claude_code_command(&exe), crate::mcp::setup::desktop_config(&exe));
        let mut copied = None;
        let mut close = false;
        let (pal, d) = (theme::current(ctx), theme::design(ctx));
        // The lists of sites are typed as text, one per line, and kept (cleaned up) as the text changes.
        let (mut allow_text, mut block_text) = self.ai_sites_text.take().unwrap_or_else(|| (self.settings.mcp_allow_hosts.join("\n"), self.settings.mcp_block_hosts.join("\n")));
        let mut level = self.settings.mcp_level;
        let (mut block_private, mut hold, mut keep_log, mut per_hour) = (self.settings.mcp_block_private, self.settings.mcp_hold, self.settings.mcp_audit, self.settings.mcp_adds_per_hour);
        let recent: Vec<crate::mcp::audit::Entry> = self.ai_log.recent(8).into_iter().cloned().collect();
        let out = sheet("ai", "AI 助手（MCP）").width(640.0).backdrop_closes().show(ctx, |s| {
            s.body(|ui| {
                ui.add(egui::Label::new(RichText::new("让 Claude 等 AI 助手查看并管理你的下载。它们无法删除磁盘上的文件或选择文件保存的文件夹。以下所有限制均由本应用强制执行，与助手被告知的内容无关。").color(pal.secondary)).wrap());
                ui.add_space(12.0);
                let (icon, tint, ink, text) = match state {
                    AiState::Off => (Icon::Info, pal.surface2, pal.secondary, "已关闭：拒绝助手访问"),
                    AiState::Unavailable => (Icon::WarningCircle, pal.orange_tint, pal.orange_ink, "下载由另一份应用占用，此窗口无法控制"),
                    AiState::Ready => (Icon::CheckCircle, pal.green_tint, pal.green_ink, "已就绪：在下方连接助手"),
                    AiState::Active => (Icon::Robot, pal.blue_tint, pal.blue_ink, "助手正在使用中"),
                };
                card(ui, |g| {
                    g.toggle("允许 AI 助手", None, &mut on);
                });
                ui.add_space(8.0);
                crate::widgets::notice(ui, icon, text, tint, ink);

                // What a first-time user needs comes first; the settings follow.
                for (title, snippet) in [("Claude Code：运行一次", &code), ("Claude Desktop 及其他应用：将其添加到 MCP 设置", &desktop)] {
                    crate::widgets::section_title(ui, title);
                    code_box(ui, snippet);
                    ui.add_space(6.0);
                    if crate::widgets::small_icon_label_button(ui, ButtonKind::Secondary, Icon::Copy, "复制").clicked() {
                        copied = Some(snippet.clone());
                    }
                }
                crate::widgets::hint(ui, "助手会自行启动本程序并共享你的窗口，或在窗口关闭时在无窗口模式下运行下载。在 --mcp 后添加 --read-only，可将某个连接限制为仅查看，无论下方如何设置。除非告知客户端不要询问，否则每个操作前客户端都会先征求你的同意。");

                crate::widgets::section_title(ui, "它们可以做什么");
                let level_w = segmented_width(ui, &["仅查看", "标准", "完全"]);
                card(ui, |g| {
                    g.enable(on);
                    let about = match level {
                        Level::ReadOnly => "它们可以查看下载、队列和设置，并检查链接。不能做任何更改。",
                        Level::Standard => "它们还可以添加、暂停、继续、移动和移除下载，并运行队列。",
                        Level::Full => "它们还可以设置速度限制、查看你的网络，并一次性清除已完成的下载。",
                    };
                    g.row("访问级别", Some(about), level_w, |ui| segmented(ui, &[(Level::ReadOnly, "仅查看"), (Level::Standard, "标准"), (Level::Full, "完全")], &mut level));
                });

                crate::widgets::section_title(ui, "安全");
                card(ui, |g| {
                    g.enable(on);
                    g.toggle("拒绝指向私有网络和本机的链接", Some("助手读取的页面可能诱导其从你的路由器或本机获取内容。除非确有需要，否则请保持开启。"), &mut block_private);
                    g.toggle("它们添加的下载等我来启动", Some("助手添加的下载会排队，不会自行开始。"), &mut hold);
                    g.row("每小时最多可添加的下载数", Some("0 表示不限制。"), 140.0, |ui| number_field(ui, &mut per_hour, 0..=1000, "每小时", 140.0));
                    g.toggle("记录它们的所有操作", Some("写入设置文件夹中的 mcp-audit.log，不含密码或密钥。"), &mut keep_log);
                });

                crate::widgets::section_title(ui, "站点");
                ui.add_enabled_ui(on, |ui| {
                    ui.label(RichText::new("仅允许这些站点（及其子域名），每行一个。留空表示任何公开站点。").color(pal.secondary));
                    ui.add_space(4.0);
                    ui.add(field_multiline(&mut allow_text, 2).desired_width(f32::INFINITY).hint_text("example.com"));
                    ui.add_space(10.0);
                    ui.label(RichText::new("永不访问这些站点，每行一个。").color(pal.secondary));
                    ui.add_space(4.0);
                    ui.add(field_multiline(&mut block_text, 2).desired_width(f32::INFINITY).hint_text("ads.example.net"));
                });

                crate::widgets::section_title(ui, "最近活动");
                card(ui, |g| {
                    if recent.is_empty() {
                        g.free(|ui| {
                            ui.label(RichText::new("暂无记录。更改、被查看的链接和被拒绝的操作都会列在这里。").color(pal.tertiary));
                        });
                    }
                    for e in &recent {
                        g.free(|ui| {
                            let colour = if e.ok { pal.secondary } else { pal.orange_ink };
                            let time = e.at.get(11..).unwrap_or(&e.at);
                            let outcome = e.error.as_deref().map(|k| format!("  ({})", k.replace('_', " "))).unwrap_or_default();
                            ui.add(egui::Label::new(RichText::new(format!("{time}  {}  {}{outcome}", e.tool, e.detail)).size(d.caption + 1.0).color(colour)).truncate());
                        });
                    }
                });

            });
            s.footer(|ui| {
                if primary_button(ui, "完成").clicked() {
                    close = true;
                }
            });
        });
        let mut changed = false;
        if on != self.settings.mcp_enabled {
            self.settings.mcp_enabled = on;
            changed = true;
        }
        if level != self.settings.mcp_level {
            self.settings.mcp_level = level;
            changed = true;
        }
        if block_private != self.settings.mcp_block_private {
            self.settings.mcp_block_private = block_private;
            changed = true;
        }
        if hold != self.settings.mcp_hold {
            self.settings.mcp_hold = hold;
            changed = true;
        }
        if keep_log != self.settings.mcp_audit {
            self.settings.mcp_audit = keep_log;
            changed = true;
        }
        if per_hour != self.settings.mcp_adds_per_hour {
            self.settings.mcp_adds_per_hour = per_hour;
            changed = true;
        }
        let (allow, block) = (parse_sites(&allow_text), parse_sites(&block_text));
        if allow != self.settings.mcp_allow_hosts {
            self.settings.mcp_allow_hosts = allow;
            changed = true;
        }
        if block != self.settings.mcp_block_hosts {
            self.settings.mcp_block_hosts = block;
            changed = true;
        }
        if changed {
            self.dirty = true;
        }
        self.ai_sites_text = Some((allow_text, block_text));
        if let Some(text) = copied {
            ctx.copy_text(text);
            self.toast("已复制");
        }
        if out.close || close {
            self.ai_open = false;
            self.ai_sites_text = None;
        }
    }

    pub(super) fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let pal = theme::current(ctx);
        let mut about_icon = self.about_icon.take();
        let out = sheet("about", "关于").width(420.0).backdrop_closes().show(ctx, |s| {
            s.body(|ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(6.0);
                    let icon = about_icon.get_or_insert_with(|| ctx.load_texture("about-icon", egui::ColorImage::from_rgba_unmultiplied([128, 128], &crate::appicon::rgba(128)), egui::TextureOptions::LINEAR));
                    ui.add(egui::Image::new((icon.id(), egui::vec2(80.0, 80.0))));
                    ui.add_space(8.0);
                    ui.label(RichText::new(APP_NAME).size(theme::design(ctx).heading - 2.0).family(theme::semibold()).color(pal.label));
                    ui.label(RichText::new(format!("版本 {}，使用 Rust 编写", env!("CARGO_PKG_VERSION"))).color(pal.tertiary));
                    ui.add_space(10.0);
                    ui.add(egui::Label::new(RichText::new("将每个下载拆分为多个连接，分片完成后重新拆分，重试中断的连接，支持暂停与续传，维护计划队列，并可与浏览器和剪贴板协同工作。").color(pal.secondary)).wrap());
                    ui.add_space(6.0);
                });
            });
        });
        self.about_icon = about_icon;
        if out.close {
            self.about_open = false;
        }
    }
}

/// A numbered step of instructions: a coral circle with the number, and the text beside it.
fn step(ui: &mut egui::Ui, n: usize, text: &str) {
    let (pal, d) = (theme::current(ui.ctx()), theme::design(ui.ctx()));
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 13.0, pal.accent_tint);
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, n.to_string(), FontId::new(d.caption + 1.0, theme::semibold()), pal.accent_ink);
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(text).color(pal.label)).wrap());
    });
    ui.add_space(4.0);
}

/// A rounded box with selectable monospace text, for commands and settings to copy.
fn code_box(ui: &mut egui::Ui, text: &str) {
    let (pal, d) = (theme::current(ui.ctx()), theme::design(ui.ctx()));
    egui::Frame::NONE.fill(pal.surface2).corner_radius(egui::CornerRadius::same(d.radius_md)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(text).monospace().size(12.0).color(pal.label)).selectable(true));
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn addon_is_complete() {
        let dir = std::env::temp_dir().join(format!("sdm-addon-{}", std::process::id()));
        let out = super::save_addon(&dir).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["manifest_version"], 3);
        assert_eq!(manifest["host_permissions"][0], "<all_urls>");
        let perms = manifest["permissions"].to_string();
        assert!(perms.contains("cookies") && perms.contains("webRequest") && perms.contains("downloads"));
        assert!(std::fs::read_to_string(out.join("background.js")).unwrap().contains("127.0.0.1:9614"));
        assert!(out.join("background.js").exists() && out.join("popup.js").exists());
        assert!(out.join("icons/icon-128.png").exists());
        assert!(out.join(manifest["icons"]["128"].as_str().unwrap()).exists());
    }
}
