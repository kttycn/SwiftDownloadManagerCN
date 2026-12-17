//! The first start: a short welcome in six steps (what it does, the look, how it should behave, the browser,
//! updates and privacy, and a few tips). Every choice is applied at once, so the window behind shows the theme as
//! it is picked, and every step can be skipped. Shown once; `--show onboarding` shows it again for pictures.

use super::*;
use super::closing::BackgroundMode;
use crate::icons::Icon;
use crate::widgets::{anim, card, hint, plain_button, primary_button, secondary_button, segmented, segmented_width, sheet, stepper, FlowChannel, FlowState};
use eframe::egui::{Color32, ColorImage, RichText, TextureHandle, TextureOptions};
use std::collections::HashMap;

/// How many steps there are.
pub const STEPS: usize = 6;

const THEMES_PNG: &[u8] = include_bytes!("../../assets/onboarding/themes.png");
const BROWSER_PNG: &[u8] = include_bytes!("../../assets/onboarding/browser.png");
const NETWORKS_PNG: &[u8] = include_bytes!("../../assets/onboarding/networks.png");
const AI_PNG: &[u8] = include_bytes!("../../assets/onboarding/ai.png");

pub struct Onboarding {
    pub step: usize,
    /// When the step began (seconds of the window's clock), for the way it comes in.
    at: Option<f64>,
    /// The pictures, loaded when first needed and dropped with the welcome.
    textures: HashMap<&'static str, TextureHandle>,
}

impl Onboarding {
    pub fn at_step(step: usize) -> Self {
        Onboarding { step: step.min(STEPS - 1), at: None, textures: HashMap::new() }
    }
}

/// One of the pictures, decoded and uploaded the first time it is asked for.
fn picture<'a>(textures: &'a mut HashMap<&'static str, TextureHandle>, ctx: &egui::Context, name: &'static str, bytes: &[u8]) -> Option<&'a TextureHandle> {
    if !textures.contains_key(name) {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        textures.insert(name, ctx.load_texture(name, ColorImage::from_rgba_unmultiplied(size, img.as_raw()), TextureOptions::LINEAR));
    }
    textures.get(name)
}

/// A picture as wide as the room (never wider than it is), in a rounded frame.
fn show_picture(ui: &mut egui::Ui, tex: &TextureHandle, max_w: f32) {
    let pal = theme::current(ui.ctx());
    let [w, h] = tex.size();
    let width = ui.available_width().min(max_w).min(w as f32);
    let size = egui::vec2(width, width * h as f32 / w as f32);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let radius = egui::CornerRadius::same(theme::design(ui.ctx()).radius_md);
        ui.painter().rect_filled(rect.expand(1.0), radius, pal.separator_strong);
        egui::Image::new((tex.id(), size)).corner_radius(radius).paint_at(ui, rect);
    });
}

/// 0 to 1 as step content comes in: `delay` seconds after the step began, over a quarter of a second.
fn arrive(ctx: &egui::Context, at: f64, delay: f32) -> f32 {
    let t = (ctx.input(|i| i.time) - at) as f32 - delay;
    let k = anim::ease_out((t / 0.28).clamp(0.0, 1.0));
    if k < 1.0 {
        ctx.request_repaint();
    }
    k
}

impl App {
    /// The welcome window, while it is open. Returns nothing: it changes the settings as it goes.
    pub(super) fn onboarding_window(&mut self, ctx: &egui::Context) {
        let Some(mut ob) = self.onboarding.take() else { return };
        let (pal, d) = (theme::current(ctx), theme::design(ctx));
        let now = ctx.input(|i| i.time);
        let at = *ob.at.get_or_insert(now);
        let step = ob.step;
        let go = std::cell::Cell::new(None::<isize>);
        let finish = std::cell::Cell::new(false);
        let mut open_browser = false;
        let was_autostart = self.settings.launch_at_login;

        let title = ["欢迎使用", "个性化设置", "使用方式", "浏览器", "更新与隐私", "小技巧"][step];
        let out = sheet("welcome", title).width(720.0).show(ctx, |s| {
            s.body(|ui| {
                ui.set_min_height(360.0);
                let mode_w = segmented_width(ui, &["自动", "浅色", "深色"]);
                let close_w = segmented_width(ui, &["询问", "继续运行", "退出"]);
                let k = arrive(ctx, at, 0.0);
                ui.set_opacity(k);
                ui.add_space((1.0 - k) * 12.0);
                match step {
                    0 => {
                        // Eight channels running into one file: the program's picture.
                        let t = now as f32;
                        let channels: Vec<FlowChannel> = (0..8).map(|i| FlowChannel { rate: (0.55 + 0.45 * (t * 0.9 + i as f32 * 1.3).sin()).clamp(0.1, 1.0), done: false }).collect();
                        crate::widgets::flow(ui, "welcome_flow", &channels, (t * 0.12).fract(), FlowState::Running, 124.0);
                        ui.add_space(10.0);
                        ui.label(RichText::new("加速下载。").size(d.heading).family(theme::semibold()).color(pal.label));
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new("Swift 下载管理器会把每个文件拆分为多个连接，某条连接中断时继续，重启后从断点继续。设置只需一分钟，之后可在选项中更改一切。").size(d.body).color(pal.secondary)).wrap());
                        ui.add_space(12.0);
                        for (icon, text) in [
                            (Icon::Speed, "每个文件最多 32 个连接，同时使用 Wi-Fi、以太网和手机网络"),
                            (Icon::Queue, "队列与计划任务、暂停与续传、浏览器链接、AI 助手和网页"),
                            (Icon::CheckCircle, "免费开源。只与你要下载的服务器通信。"),
                        ] {
                            ui.horizontal_top(|ui| {
                                icon_here(ui, icon, 22.0, pal.accent_ink);
                                ui.add(egui::Label::new(RichText::new(text).color(pal.label)).wrap());
                            });
                            ui.add_space(4.0);
                        }
                    }
                    1 => {
                        card(ui, |g| {
                            g.row("模式", Some("自动模式跟随你的系统。"), mode_w, |ui| segmented(ui, &[(ThemeMode::System, "自动"), (ThemeMode::Light, "浅色"), (ThemeMode::Dark, "深色")], &mut self.settings.theme));
                            g.free(|ui| {
                                ui.label(RichText::new("主题").size(d.body).color(pal.label));
                                ui.add_space(10.0);
                                crate::widgets::theme_picker(ui, &mut self.settings.color_theme);
                            });
                        });
                        ui.add_space(6.0);
                        hint(ui, "整个窗口会随你的选择变化。十五种主题，各有浅色和深色；WinUI 3 会跟随 Windows 11 的强调色、材质和明暗设置。");
                        if let Some(tex) = picture(&mut ob.textures, ctx, "themes", THEMES_PNG) {
                            ui.add_space(8.0);
                            show_picture(ui, tex, 560.0);
                        }
                    }
                    2 => {
                        card(ui, |g| {
                            g.free(|ui| {
                                ui.label(RichText::new("下载保存位置").color(pal.label));
                                ui.add_space(6.0);
                                let mut f = self.settings.folder.display().to_string();
                                if super::dialogs::path_field(ui, &mut f) {
                                    self.settings.folder = PathBuf::from(f);
                                }
                            });
                            g.row("每个下载的连接数", Some("每个文件会分成这么多部分。8 是一个不错的起点。"), 130.0, |ui| stepper(ui, &mut self.settings.connections, 1..=32));
                            g.row("关闭窗口时", Some("继续运行：下载继续，并在系统托盘显示图标。"), close_w, |ui| {
                                segmented(ui, &[(BackgroundMode::Ask, "询问"), (BackgroundMode::Keep, "继续运行"), (BackgroundMode::Quit, "退出")], &mut self.settings.background)
                            });
                            g.toggle("开机自启动，并在后台运行", Some("像下载管理器应有的样子：登录后即可使用。"), &mut self.settings.launch_at_login);
                            g.toggle("监视剪贴板", Some("对复制的文件链接提示下载。"), &mut self.settings.watch_clipboard);
                        });
                    }
                    3 => {
                        ui.add(egui::Label::new(RichText::new("适用于 Chrome、Edge、Brave、Opera 和 Firefox 的插件会捕获你在浏览器中发起的下载，传递你的登录信息，并找出页面中的视频和音频。").color(pal.secondary)).wrap());
                        ui.add_space(8.0);
                        if let Some(tex) = picture(&mut ob.textures, ctx, "browser", BROWSER_PNG) {
                            show_picture(ui, tex, 640.0);
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if secondary_button(ui, "如何安装插件").clicked() {
                                open_browser = true;
                            }
                            ui.label(RichText::new("你之后也可以设置：帮助 > 浏览器集成。").size(d.caption).color(pal.tertiary));
                        });
                    }
                    4 => {
                        card(ui, |g| {
                            g.toggle("自动检查更新", Some("每天一次。仅获取版本列表，不发送任何关于你的信息。"), &mut self.settings.update_check);
                            g.toggle("在后台下载更新", Some("之后只需等待你重启进入新版本。"), &mut self.settings.update_download);
                            g.toggle("允许 AI 助手添加、暂停和移除下载", Some("它们不能删除文件或选择文件夹，你可以设置它们可执行的操作（帮助 > AI 助手）。"), &mut self.settings.mcp_enabled);
                        });
                        ui.add_space(8.0);
                        if let Some(tex) = picture(&mut ob.textures, ctx, "ai", AI_PNG) {
                            show_picture(ui, tex, 300.0);
                            ui.add_space(6.0);
                        }
                        hint(ui, "没有广告，没有账号，没有使用数据。“帮助 > 检查更新”也会列出所有版本，方便你回退到旧版本。");
                    }
                    _ => {
                        let tips = [
                            (Icon::AddUrl, "拖放链接到窗口", "将包含链接的文本文件或保存的网页拖到窗口上。"),
                            (Icon::Copy, "复制链接", "剪贴板中的下载链接会被识别并提示下载。"),
                            (Icon::Options, "右键下载项", "移动到队列、刷新过期链接、校验其 SHA-256。"),
                            (Icon::Search, "指向长文件名", "悬停时会显示被截断的完整文件名。"),
                            (Icon::Minus, "缩小进度窗口", "点击减号按钮，它会变成角落的一个小条。"),
                            (Icon::Queue, "关闭到托盘", "下载继续进行；托盘图标列出它们并提供控制。"),
                        ];
                        let col_w = ((ui.available_width() - 12.0) / 2.0).floor();
                        for (row, pair) in tips.chunks(2).enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                for (col, (icon, head, text)) in pair.iter().enumerate() {
                                    let k = arrive(ctx, at, 0.1 + (row * 2 + col) as f32 * 0.09);
                                    ui.allocate_ui(egui::vec2(col_w, 0.0), |ui| {
                                        ui.set_opacity(k);
                                        ui.add_space((1.0 - k) * 10.0);
                                        egui::Frame::NONE.fill(pal.surface2).corner_radius(egui::CornerRadius::same(d.radius_md)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                                            ui.set_width(col_w - 24.0);
                                            ui.set_min_height(54.0);
                                            ui.horizontal_top(|ui| {
                                                icon_here(ui, *icon, 24.0, pal.accent_ink);
                                                ui.vertical(|ui| {
                                                    ui.label(RichText::new(*head).family(theme::semibold()).color(pal.label));
                                                    ui.add(egui::Label::new(RichText::new(*text).size(d.caption + 0.5).color(pal.secondary)).wrap());
                                                });
                                            });
                                        });
                                    });
                                }
                            });
                            ui.add_space(12.0);
                        }
                        ui.add_space(10.0);
                        if let Some(tex) = picture(&mut ob.textures, ctx, "networks", NETWORKS_PNG) {
                            ui.label(RichText::new("还有一项：选项 > 网络可让一个下载同时使用 Wi-Fi、以太网和手机。").size(d.caption + 0.5).color(pal.secondary));
                            ui.add_space(6.0);
                            show_picture(ui, tex, 440.0);
                        }
                    }
                }
            });
            s.footer_split(
                |ui| {
                    // Where we are: one dot per step, the current one wider and in the accent colour.
                    for n in 0..STEPS {
                        let (w, col) = if n == step { (22.0, pal.accent) } else if n < step { (8.0, pal.accent.gamma_multiply(0.45)) } else { (8.0, pal.separator_strong) };
                        let wk = anim::smooth(ctx, egui::Id::unique(("welcome_dot", n)), w, 0.12);
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(wk, 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), col);
                    }
                    ui.add_space(8.0);
                    if step + 1 < STEPS && plain_button(ui, "跳过").clicked() {
                        finish.set(true);
                    }
                },
                |ui| {
                    if step + 1 == STEPS {
                        if primary_button(ui, "开始下载").clicked() {
                            finish.set(true);
                        }
                    } else if primary_button(ui, "下一步").clicked() {
                        go.set(Some(1));
                    }
                    if step > 0 && secondary_button(ui, "上一步").clicked() {
                        go.set(Some(-1));
                    }
                },
            );
        });
        if out.close {
            finish.set(true);
        }
        if open_browser {
            self.browser_open = true;
        }
        if finish.get() {
            self.finish_onboarding(was_autostart);
            return;
        }
        if let Some(delta) = go.get() {
            ob.step = (step as isize + delta).clamp(0, STEPS as isize - 1) as usize;
            ob.at = None;
        }
        self.onboarding = Some(ob);
    }

    /// The welcome is over: keep what was chosen, and do what the choices ask of the system.
    pub(super) fn finish_onboarding(&mut self, was_autostart: bool) {
        self.onboarding = None;
        if self.settings.launch_at_login != was_autostart && !self.demo {
            let done = if self.settings.launch_at_login { crate::autostart::enable() } else { crate::autostart::disable() };
            if let Err(e) = done {
                self.settings.launch_at_login = was_autostart;
                self.toast(format!("无法更改开机自启动设置：{e}"));
            }
        }
        // An odd folder or count from the steps is put right like any other settings change.
        self.fix_settings();
        self.apply_settings();
        if !self.demo {
            self.settings.onboarded = true;
            self.dirty = true;
        }
    }
}

/// An icon of `size` points in the layout, drawn in `colour`.
fn icon_here(ui: &mut egui::Ui, icon: Icon, size: f32, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    crate::icons::draw_weight(ui.painter(), rect, icon, colour, true, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(app: &mut App, ctx: &egui::Context, time: f64) {
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 800.0))), ..Default::default() };
        raw.time = Some(time);
        let mut out = ctx.run_ui(raw, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    #[test]
    fn every_step_draws_in_both_modes_and_the_welcome_can_be_walked_to_the_end() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let ctx = egui::Context::default();
            let mut app = App::build(ctx.clone(), Launch { demo: true, theme: Some(mode), ..Default::default() });
            for step in 0..STEPS {
                app.onboarding = Some(Onboarding::at_step(step));
                for t in 0..3 {
                    frame(&mut app, &ctx, 1.0 + t as f64 * 0.2);
                }
                assert_eq!(app.onboarding.as_ref().map(|o| o.step), Some(step), "step {step} stays until a button is pressed");
            }
        }
        assert_eq!(Onboarding::at_step(99).step, STEPS - 1, "a step past the end is the last one");
    }

    #[test]
    fn finishing_keeps_the_choices_and_remembers_that_the_welcome_was_shown() {
        let dir = std::env::temp_dir().join(format!("sdm-welcome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::build(egui::Context::default(), Launch { headless: true, config_dir: Some(dir.clone()), ..Default::default() });
        assert!(!app.settings.onboarded, "a fresh install has not seen it");
        app.onboarding = Some(Onboarding::at_step(2));
        app.settings.connections = 12;
        app.settings.update_check = true;
        app.finish_onboarding(app.settings.launch_at_login);
        assert!(app.onboarding.is_none());
        assert!(app.settings.onboarded && app.settings.connections == 12 && app.settings.update_check);
        let _ = std::fs::remove_dir_all(dir);
    }
}
