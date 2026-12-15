use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder};

use super::icons::{
    draw_about_icon, draw_app_emblem, draw_battery_icon, draw_dashboard_icon, draw_logs_icon,
    draw_settings_icon, draw_theme_icon, paint_svg, EYE_SVG, ALERT_CIRCLE_SVG, ARROW_UP_RIGHT_SVG,
    CHECK_CIRCLE_SVG, GITHUB_SVG, KEY_SVG, MONITOR_SVG, RADIO_SVG, SEARCH_SVG, SLIDERS_SVG,
    TERMINAL_SVG, TRASH_SVG, UNPLUG_SVG, X_SVG, YOUTUBE_SVG, ZAP_SVG,
};
use super::protocol::{ConnectedClient, DeviceRecord, LogEntry, NotePayload, PluginItem, PromptPayload, PushMessage, SettingsPayload, UiCommand};
use super::theme::{apply_egui_style, bold_text, lerp_color, setup_fonts, with_alpha, Palette};
use super::widgets::{card_frame, icon_secondary_button, native_combo, primary_button, secondary_button, setting_row, setting_row_warn, styled_text_input, toggle_switch, hover_t};

const MAX_LOG_LINES: usize = 4000;
const GITHUB_URL: &str = "https://github.com/duyanh243-dev";
const YOUTUBE_URL: &str = "https://www.youtube.com/@hoangduyanh952";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Settings,
    Logs,
    About,
}

impl NavTab {
    fn title(self) -> &'static str {
        match self {
            NavTab::Dashboard => "Dashboard",
            NavTab::Settings => "Settings",
            NavTab::Logs => "Logs",
            NavTab::About => "About",
        }
    }
}

struct ToastState {
    note: NotePayload,
    expires_at: Instant,
    restarting: bool,
}

struct PromptState {
    prompt: PromptPayload,
    deadline: Option<Instant>,
}

/// Bề rộng chung của ô nhập, menu mở rộng và nút ở trang Settings.
const CONTROL_W: f32 = 168.0;

pub struct DeviceExtendApp {
    tab: NavTab,
    tab_changed_at: Instant,
    nav_pill_y: Option<f32>,
    dark: bool,
    applied_theme_t: f32,

    host_os: String,
    app_version: String,
    app_description: String,
    encoder_active: String,

    server_state: String,
    resolution: String,
    uptime: String,

    settings: SettingsPayload,
    output_idx_draft: String,
    idd_url_draft: String,
    scale_threads_draft: String,

    plugins: Vec<PluginItem>,
    plugin_anim: HashMap<String, f32>,
    logs: VecDeque<LogEntry>,
    log_filter: String,
    logs_dirty: bool,
    cached_log_filter: String,
    filtered_log_indices: Vec<usize>,
    devices: Vec<DeviceRecord>,
    clients: Vec<ConnectedClient>,

    pin_modal_open: bool,
    frames: u32,
    ffmpeg_confirm: bool,
    ffmpeg_banner_closed: bool,
    addon_confirm: Option<&'static str>,
    /// Đang ở bước thiết lập lần đầu (thay cho giao diện chính)
    setup: Option<super::setup::SetupWizardApp>,
    /// Giá trị Scale Threads đang chờ người dùng xác nhận (cao hơn 50% số luồng CPU)
    threads_confirm: Option<String>,
    pin_draft: String,
    pin_focus_pending: bool,
    pin_error: String,

    dev_modal_open: bool,
    toast: Option<ToastState>,
    prompt: Option<PromptState>,

    icon_texture: Option<egui::TextureHandle>,
    commands_out: Vec<UiCommand>,
    command_tx: Option<Sender<UiCommand>>,
    /// Tin nhắn từ backend (đã gộp); lấy ra ở đầu mỗi khung hình
    inbox: Option<super::Inbox>,
    pin_show: bool,
    push_rx: Option<Receiver<PushMessage>>,
}

impl DeviceExtendApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        setup_fonts(&cc.egui_ctx);

        let mut app = Self {
            tab: NavTab::Dashboard,
            tab_changed_at: Instant::now(),
            nav_pill_y: None,
            dark: false,
            applied_theme_t: 0.0,
            host_os: "—".into(),
            app_version: "—".into(),
            app_description: "—".into(),
            encoder_active: "—".into(),
            server_state: "—".into(),
            resolution: "—".into(),
            uptime: "—".into(),
            settings: SettingsPayload::default(),
            output_idx_draft: String::new(),
            idd_url_draft: String::new(),
            scale_threads_draft: String::new(),
            plugins: Vec::new(),
            plugin_anim: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: String::new(),
            logs_dirty: true,
            cached_log_filter: String::new(),
            filtered_log_indices: Vec::new(),
            devices: Vec::new(),
            clients: Vec::new(),
            pin_modal_open: false,
            frames: 0,
            ffmpeg_confirm: false,
            ffmpeg_banner_closed: false,
            addon_confirm: None,
            setup: None,
            threads_confirm: None,
            pin_draft: String::new(),
            pin_focus_pending: false,
            pin_error: String::new(),
            dev_modal_open: false,
            toast: None,
            prompt: None,
            icon_texture: None,
            commands_out: Vec::new(),
            command_tx: None,
            inbox: None,
            pin_show: false,
            push_rx: None,
        };
        apply_egui_style(&cc.egui_ctx, Palette::from_dark(app.dark));
        app.emit(UiCommand::Ready);
        app
    }

    pub fn begin_setup(&mut self, ctx: &egui::Context) {
        self.setup = Some(super::setup::SetupWizardApp::new(ctx));
    }

    #[allow(dead_code)]
    pub fn set_command_sender(&mut self, tx: Sender<UiCommand>) {
        // lệnh phát sinh trước khi có kênh gửi (vd. Ready) được chuyển đi ngay
        for c in std::mem::take(&mut self.commands_out) {
            let _ = tx.send(c);
        }
        self.command_tx = Some(tx);
    }

    #[allow(dead_code)]
    pub fn set_inbox(&mut self, inbox: super::Inbox) {
        self.inbox = Some(inbox);
    }

    pub fn set_push_receiver(&mut self, rx: Receiver<PushMessage>) {
        self.push_rx = Some(rx);
    }

    #[allow(dead_code)]
    pub fn push_sender(&mut self) -> Sender<PushMessage> {
        let (tx, rx) = mpsc::channel();
        self.push_rx = Some(rx);
        tx
    }

    #[allow(dead_code)]
    pub fn poll_commands(&mut self) -> Vec<UiCommand> {
        std::mem::take(&mut self.commands_out)
    }

    /// Optional: pass raw RGBA bytes for the About app icon (replaces `__ICON__`).
    #[allow(dead_code)]
    pub fn set_icon_rgba(&mut self, ctx: &egui::Context, size: [usize; 2], rgba: &[u8]) {
        let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba);
        self.icon_texture = Some(ctx.load_texture("deviceextend-icon", image, egui::TextureOptions::LINEAR));
    }

    fn emit(&mut self, cmd: UiCommand) {
        match &self.command_tx {
            Some(tx) => {
                let _ = tx.send(cmd);
            }
            None => self.commands_out.push(cmd),
        }
    }

    /// Exact Rust equivalent of `window.__de.push({...})`
    #[allow(dead_code)]
    pub fn apply_push(&mut self, msg: PushMessage) {
        if let Some(init) = msg.init {
            self.host_os = init.os;
            self.app_version = init.version;
            self.app_description = init.description;
            self.dark = init.dark;
            self.apply_settings(init.settings);
            self.logs.clear();
            self.logs_dirty = true;
        }
        if let Some(s) = msg.settings {
            self.apply_settings(s);
        }
        if let Some(st) = msg.status {
            let next_state = if st.state == "Connected" {
                if let Some(dev) = st.device.filter(|d| !d.is_empty()) {
                    format!("{} · {}", st.state, dev)
                } else {
                    st.state
                }
            } else {
                st.state
            };
            if self.server_state != next_state {
                self.server_state = next_state;
            }
            if self.resolution != st.resolution {
                self.resolution = st.resolution;
            }
            if self.uptime != st.uptime {
                self.uptime = st.uptime;
            }
        }
        if let Some(enc) = msg.encoder {
            self.encoder_active = enc;
        }
        if let Some(list) = msg.plugins {
            for p in list {
                if p.phase == "hidden" || (p.phase == "ready" && p.ready_ms >= 10_000) {
                    self.plugins.retain(|x| x.id != p.id);
                    self.plugin_anim.remove(&p.id);
                } else if let Some(slot) = self.plugins.iter_mut().find(|x| x.id == p.id) {
                    *slot = p;
                } else {
                    self.plugins.push(p);
                }
            }
        }
        if let Some(lines) = msg.logs {
            if !lines.is_empty() {
                for line in lines {
                    self.logs.push_back(line);
                    if self.logs.len() > MAX_LOG_LINES {
                        self.logs.pop_front();
                    }
                }
                self.logs_dirty = true;
            }
        }
        if let Some(devs) = msg.devices {
            self.devices = devs;
        }
        if let Some(cls) = msg.clients {
            self.clients = cls;
        }
        if let Some(note) = msg.note {
            let secs = if note.restart { 9 } else if note.err { 5 } else { 3 };
            self.toast = Some(ToastState {
                note,
                expires_at: Instant::now() + Duration::from_secs(secs),
                restarting: false,
            });
        }
        if let Some(prompt) = msg.prompt {
            if prompt.kind.as_deref() == Some("connect") {
                self.switch_tab(NavTab::Dashboard);
            }
            let deadline = prompt.ms.filter(|ms| *ms > 0).map(|ms| Instant::now() + Duration::from_millis(ms));
            self.prompt = Some(PromptState { prompt, deadline });
        }
        if msg.prompt_cancel {
            self.prompt = None;
        }
    }

    fn drain_push_channel(&mut self) {
        let mut drained = Vec::new();
        if let Some(rx) = &self.push_rx {
            for _ in 0..256 {
                match rx.try_recv() {
                    Ok(msg) => drained.push(msg),
                    Err(_) => break,
                }
            }
        }
        if drained.is_empty() {
            return;
        }
        // Coalesce bursty status updates inside the same frame
        let last_status_idx = drained.iter().rposition(|m| m.status.is_some());
        for (idx, mut msg) in drained.into_iter().enumerate() {
            if Some(idx) != last_status_idx {
                msg.status = None;
            }
            self.apply_push(msg);
        }
    }

    fn refresh_log_filter(&mut self) {
        if !self.logs_dirty && self.log_filter == self.cached_log_filter {
            return;
        }
        self.cached_log_filter.clear();
        self.cached_log_filter.push_str(&self.log_filter);
        self.logs_dirty = false;
        self.filtered_log_indices.clear();
        let q = self.cached_log_filter.trim().to_lowercase();
        if q.is_empty() {
            self.filtered_log_indices.extend(0..self.logs.len());
        } else {
            for (idx, l) in self.logs.iter().enumerate() {
                if l.tag.to_lowercase().contains(&q) || l.msg.to_lowercase().contains(&q) {
                    self.filtered_log_indices.push(idx);
                }
            }
        }
    }

    fn apply_settings(&mut self, s: SettingsPayload) {
        self.output_idx_draft = if s.output_idx == "auto" { String::new() } else { s.output_idx.clone() };
        self.idd_url_draft = s.idd_url.clone();
        self.scale_threads_draft = s.scale_threads.clone();
        if !s.security {
            self.pin_modal_open = false;
            self.dev_modal_open = false;
        }
        self.settings = s;
    }

    fn switch_tab(&mut self, next: NavTab) {
        if self.tab != next {
            self.tab = next;
            self.tab_changed_at = Instant::now();
        }
    }
}

impl eframe::App for DeviceExtendApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames = self.frames.saturating_add(1);
        if self.frames == 3 {
            super::main_ready(ctx);
        }
        if let Some(msg) = self.inbox.as_ref().and_then(|i| i.take()) {
            self.apply_push(msg);
        }
        self.drain_push_channel();
        // Bấm X: thu về khay hệ thống (nếu bật) thay vì thoát
        if self.setup.is_none() && ctx.input(|i| i.viewport().close_requested()) && super::keep_in_tray(self.settings.tray) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            super::hide_to_tray();
        }

        if let Some(w) = self.setup.as_mut() {
            w.show(ctx);
            if w.is_finished() {
                let sel = w.selection();
                // giao diện đã chọn ở bước Themes (System = theo hệ thống lúc này) áp cho giao diện chính và lưu vào [gui] theme
                let dark = w.resolved_dark();
                self.setup = None;
                self.dark = dark;
                super::finish_setup(&sel, dark, ctx);
                self.applied_theme_t = -1.0; // vẽ lại style của giao diện chính (thiết lập đã đổi visuals)
                ctx.request_repaint();
            }
            return;
        }

        if ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            return;
        }

        let theme_raw = ctx.animate_bool_with_time(Id::new("theme-fade-anim"), self.dark, 0.28);
        let theme_t = theme_raw * theme_raw * (3.0 - 2.0 * theme_raw);
        let p = Palette::lerp(theme_t);
        if (self.applied_theme_t - theme_t).abs() > 0.0005 {
            apply_egui_style(ctx, p);
            self.applied_theme_t = theme_t;
        }

        if let Some(t) = &self.toast {
            if Instant::now() >= t.expires_at {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        if let Some(pr) = &self.prompt {
            if let Some(dl) = pr.deadline {
                if Instant::now() >= dl {
                    self.prompt = None;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
        }

        let mut pending_hide = false;
        // Thanh nhắc trên cùng: chưa có ffmpeg (giao diện chưa nhận cài đặt thì cpu_threads còn 0 -> chưa hiện)
        let ffmpeg_busy = self.plugins.iter().any(|pl| pl.id == "ffmpeg" && (pl.phase == "downloading" || pl.phase == "busy"));
        if self.settings.cpu_threads > 0 && !self.settings.ffmpeg_present && !ffmpeg_busy && !self.ffmpeg_banner_closed && !self.settings.ffmpeg_banner_hide {
            egui::TopBottomPanel::top("ffmpeg-banner")
                .exact_height(38.0)
                .frame(Frame::new().fill(lerp_color(p.bg_surface, p.warn_low, 0.14)).stroke(Stroke::NONE))
                .show(ctx, |ui| {
                    let r = ui.max_rect();
                    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, with_alpha(p.warn_low, 0.45)));
                    Frame::new().inner_margin(Margin::symmetric(28, 0)).show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.label(
                                RichText::new("Image transmission performance may be reduced because FFmpeg 5.1 is not installed.")
                                    .size(12.5)
                                    .color(p.text_primary),
                            );
                            ui.add_space(6.0);
                            let btn = ui.add(egui::Button::new(bold_text("Install now", 12.5, p.accent)).frame(false));
                            if btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.ffmpeg_confirm = true;
                            }
                            // phải: nút đóng (chỉ ẩn lần này) và "Don't show again" (ẩn vĩnh viễn)
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (crect, close) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                let ch = hover_t(ui, close.id, close.hovered());
                                let cc = lerp_color(p.text_muted, p.text_primary, ch);
                                let c = crect.center();
                                let d = 4.5;
                                ui.painter().line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], Stroke::new(1.5_f32, cc));
                                ui.painter().line_segment([pos2(c.x - d, c.y + d), pos2(c.x + d, c.y - d)], Stroke::new(1.5_f32, cc));
                                if close.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.ffmpeg_banner_closed = true;
                                }
                                ui.add_space(10.0);
                                let never = ui.add(egui::Button::new(RichText::new("Don't show again").size(12.0).color(p.text_secondary)).frame(false));
                                if never.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.ffmpeg_banner_closed = true;
                                    self.settings.ffmpeg_banner_hide = true;
                                    pending_hide = true;
                                }
                            });
                        });
                    });
                });
        }

        if pending_hide {
            self.emit(UiCommand::HideFfmpegBanner);
        }

        // Left Mica Sidebar (stroke NONE on outer panel; single hairline right edge drawn explicitly)
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(228.0)
            .frame(Frame::new().fill(p.bg_mica).stroke(Stroke::NONE))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();

                let nav_region = Rect::from_min_max(
                    panel_rect.min,
                    pos2(panel_rect.right(), panel_rect.bottom() - 62.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(nav_region), |ui| {
                    Frame::new().inner_margin(Margin::symmetric(12, 16)).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            ui.label(bold_text("DeviceExtend", 16.0, p.text_primary));
                            ui.add_space(12.0);

                            let sep_y = ui.cursor().top();
                            let r = ui.max_rect();
                            ui.painter().line_segment(
                                [pos2(r.left(), sep_y), pos2(r.right(), sep_y)],
                                Stroke::new(1.0_f32, p.border),
                            );
                            ui.add_space(10.0);

                            let elapsed = self.tab_changed_at.elapsed().as_secs_f32();
                            let anim_t = (elapsed / 0.30).clamp(0.0, 1.0);
                            if anim_t < 1.0 {
                                ctx.request_repaint();
                            }

                            let nav_items = [
                                NavTab::Dashboard,
                                NavTab::Settings,
                                NavTab::Logs,
                                NavTab::About,
                            ];
                            let mut nav_rects = [Rect::NOTHING; 4];

                            for (idx, item) in nav_items.iter().enumerate() {
                                let active = self.tab == *item;
                                let (btn_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                                nav_rects[idx] = btn_rect;
                                if resp.clicked() {
                                    self.switch_tab(*item);
                                }

                                let hov = hover_t(ui, resp.id, resp.hovered());
                                let prs = ctx.animate_bool_with_time(resp.id.with("prs"), resp.is_pointer_button_down_on(), 0.08);
                                let fill = if active {
                                    p.bg_surface
                                } else {
                                    lerp_color(with_alpha(p.bg_hover, 0.0), p.bg_hover, hov)
                                };
                                let stroke = if active { Stroke::new(1.0_f32, p.border) } else { Stroke::NONE };

                                ui.painter().rect(btn_rect, CornerRadius::same(6), fill, stroke, StrokeKind::Inside);

                                let icon_col = if active { p.accent } else { lerp_color(p.text_muted, p.text_primary, hov) };
                                let label_col = if active { p.text_primary } else { lerp_color(p.text_secondary, p.text_primary, hov) };
                                let hovered = hov;
                                let pressed = prs;
                                let icon_center = pos2(btn_rect.left() + 20.0, btn_rect.center().y);

                                match item {
                                    NavTab::Dashboard => draw_dashboard_icon(ui, icon_center, icon_col, anim_t, active, hovered, pressed),
                                    NavTab::Settings => draw_settings_icon(ui, icon_center, icon_col, anim_t, active, hovered, pressed),
                                    NavTab::Logs => draw_logs_icon(ui, icon_center, icon_col, anim_t, active, hovered, pressed),
                                    NavTab::About => draw_about_icon(ui, icon_center, icon_col, anim_t, active, hovered, pressed),
                                }

                                let label_font = egui::FontId::new(
                                    13.5,
                                    if active { FontFamily::Name("Bold".into()) } else { FontFamily::Proportional },
                                );
                                ui.painter().text(
                                    pos2(btn_rect.left() + 38.0, btn_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    item.title(),
                                    label_font,
                                    label_col,
                                );
                                ui.add_space(4.0);
                            }

                            // Sliding vertical accent pill across nav items
                            let active_idx = nav_items.iter().position(|it| *it == self.tab).unwrap_or(0);
                            let target_y = nav_rects[active_idx].center().y;
                            let pill_x = nav_rects[active_idx].left() + 1.5;
                            let cur_y = match self.nav_pill_y {
                                Some(y) => {
                                    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);
                                    let next = y + (target_y - y) * (1.0 - (-18.0 * dt).exp());
                                    if (target_y - next).abs() > 0.25 {
                                        ctx.request_repaint();
                                        next
                                    } else {
                                        target_y
                                    }
                                }
                                None => target_y,
                            };
                            self.nav_pill_y = Some(cur_y);

                            let pill = Rect::from_center_size(
                                pos2(pill_x, cur_y),
                                vec2(3.0, 16.0),
                            );
                            ui.painter().rect_filled(pill, CornerRadius::same(2), p.accent);
                        });
                    });
                });

                // Sidebar footer: bounded exact rect so label & 36x34 button stay vertically centered cleanly
                let footer_div_y = panel_rect.bottom() - 62.0;
                ui.painter().line_segment(
                    [pos2(panel_rect.left() + 12.0, footer_div_y), pos2(panel_rect.right() - 12.0, footer_div_y)],
                    Stroke::new(1.0_f32, p.border),
                );
                let footer_rect = Rect::from_min_max(
                    pos2(panel_rect.left() + 16.0, footer_div_y + 10.0),
                    pos2(panel_rect.right() - 14.0, panel_rect.bottom() - 14.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            RichText::new(if self.dark { "Dark" } else { "Light" })
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 34.0), Sense::click());
                            if resp.clicked() {
                                self.dark = !self.dark;
                                self.emit(UiCommand::Theme { dark: self.dark });
                            }
                            let dark_t = ctx.animate_bool_with_time(Id::new("theme-btn-anim"), self.dark, 0.28);
                            let bg = lerp_color(p.bg_surface, p.bg_subtle, hover_t(ui, resp.id, resp.hovered()));
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(6),
                                bg,
                                Stroke::new(1.0_f32, p.border_strong),
                                StrokeKind::Inside,
                            );
                            draw_theme_icon(ui, rect.center(), 16.0, p.text_primary, dark_t);
                        });
                    });
                });

                // Single 1px right divider line
                ui.painter().line_segment(
                    [panel_rect.right_top(), panel_rect.right_bottom()],
                    Stroke::new(1.0_f32, p.border),
                );
            });

        // Top Bar (stroke NONE on outer panel; single hairline bottom edge drawn explicitly)
        egui::TopBottomPanel::top("topbar")
            .exact_height(54.0)
            .frame(Frame::new().fill(p.bg_surface).stroke(Stroke::NONE))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                Frame::new().inner_margin(Margin::symmetric(28, 0)).show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(bold_text(self.tab.title(), 15.5, p.text_primary));
                        ui.add_space(10.0);
                        ui.label(RichText::new(format!("OS: {}", self.host_os)).size(12.5).color(p.text_muted));
                        ui.label(RichText::new("·").size(12.5).color(p.text_muted));
                        ui.label(RichText::new(format!("Ver: {}", self.app_version)).size(12.5).color(p.text_muted));
                        if self.settings.debug {
                            ui.label(RichText::new("·").size(12.5).color(p.text_muted));
                            ui.label(
                                RichText::new(format!("Encoder: {}", self.encoder_active))
                                    .size(12.5)
                                    .monospace()
                                    .color(p.text_muted),
                            );
                        }
                    });
                });
                ui.painter().line_segment(
                    [panel_rect.left_bottom(), panel_rect.right_bottom()],
                    Stroke::new(1.0_f32, p.border),
                );
            });

        // Main Workspace
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg_canvas).stroke(Stroke::NONE))
            .show(ctx, |ui| {
                let panel_h = ui.available_height();
                if self.tab == NavTab::Logs {
                    let avail_w = ui.available_width();
                    let content_w = (avail_w - 56.0).clamp(320.0, 960.0);
                    let side_pad = ((avail_w - content_w) * 0.5).max(20.0);
                    ui.add_space(24.0);
                    ui.horizontal(|ui| {
                        ui.add_space(side_pad);
                        ui.vertical(|ui| {
                            ui.set_width(content_w);
                            self.render_logs(ui, p, content_w, panel_h);
                        });
                    });
                } else {
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        let avail_w = ui.available_width();
                        let content_w = (avail_w - 56.0).clamp(320.0, 960.0);
                        let side_pad = ((avail_w - content_w) * 0.5).max(20.0);

                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                match self.tab {
                                    NavTab::Dashboard => self.render_dashboard(ui, p, content_w),
                                    NavTab::Settings => self.render_settings(ui, p, content_w),
                                    NavTab::Logs => {}
                                    NavTab::About => self.render_about(ui, p, content_w),
                                }
                            });
                        });
                        ui.add_space(28.0);
                    });
                }
            });

        self.render_modals(ctx, p);
        self.render_toast(ctx, p);
    }
}

impl DeviceExtendApp {
    /// Dùng quá 50% số luồng CPU? (máy 1 luồng thì không cảnh báo vì không có lựa chọn nào khác)
    fn threads_high(n: usize, cpu: usize) -> bool {
        cpu > 1 && n > 0 && n * 2 > cpu
    }

    fn render_dashboard(&mut self, ui: &mut Ui, p: Palette, content_w: f32) {
        // Connect request card
        if let Some(pr) = &self.prompt {
            if pr.prompt.kind.as_deref() == Some("connect") {
                let title = pr.prompt.title.clone();
                let body = pr.prompt.body.clone();
                let buttons = pr.prompt.buttons.clone();
                let secs_left = pr
                    .deadline
                    .map(|d| d.saturating_duration_since(Instant::now()).as_secs())
                    .unwrap_or(0);
                let mut picked: Option<usize> = None;

                Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0_f32, p.accent))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_width((content_w - 36.0).max(160.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).size(14.0).color(p.text_primary));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{secs_left}s")).size(12.0).color(p.text_muted));
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(body).size(13.5).color(p.text_secondary));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            for (i, lbl) in buttons.iter().enumerate() {
                                let resp = if i == 0 {
                                    primary_button(ui, p, lbl)
                                } else {
                                    secondary_button(ui, p, lbl)
                                };
                                if resp.clicked() {
                                    picked = Some(i);
                                }
                            }
                        });
                    });

                if let Some(idx) = picked {
                    self.prompt = None;
                    self.emit(UiCommand::PromptChoice(idx));
                }
                ui.add_space(18.0);
            }
        }

        // 3-Column Stat Strip (bounded exact rect; vertical dividers strictly stay inside card)
        let (strip_rect, _) = ui.allocate_exact_size(vec2(content_w, 78.0), Sense::hover());
        ui.painter().rect(
            strip_rect,
            CornerRadius::same(8),
            p.bg_surface,
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );

        let col_w = strip_rect.width() / 3.0;
        let is_connected = self.server_state.starts_with("Connected");
        let is_listening = self.server_state == "Listening" || self.server_state == "Waiting";
        let cells = [
            ("Status", self.server_state.as_str()),
            ("Client Resolution", self.resolution.as_str()),
            ("Uptime", self.uptime.as_str()),
        ];

        for (i, (label, val)) in cells.iter().enumerate() {
            let x0 = strip_rect.left() + col_w * (i as f32);
            let cell_rect = Rect::from_min_size(pos2(x0, strip_rect.top()), vec2(col_w, strip_rect.height()));
            let inner_rect = cell_rect.shrink2(vec2(20.0, 15.0));

            ui.scope_builder(UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_clip_rect(inner_rect.intersect(ui.clip_rect()));
                ui.vertical(|ui| {
                    ui.label(RichText::new(*label).size(12.0).color(p.text_muted));
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        if i == 0 && (is_connected || is_listening) {
                            let (i_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            if is_connected {
                                paint_svg(ui, "bytes://check-circle.svg", CHECK_CIRCLE_SVG, i_rect, p.ok);
                            } else {
                                paint_svg(ui, "bytes://radio.svg", RADIO_SVG, i_rect, p.accent);
                            }
                        }
                        let rt = RichText::new(*val).size(15.5).color(p.text_primary);
                        let lbl_resp = ui.add(egui::Label::new(rt).truncate());
                        if lbl_resp.hovered() && !val.is_empty() && *val != "—" {
                            lbl_resp.on_hover_text(*val);
                        }
                    });
                });
            });

            if i < 2 {
                let div_x = x0 + col_w;
                ui.painter().line_segment(
                    [pos2(div_x, strip_rect.top() + 1.0), pos2(div_x, strip_rect.bottom() - 1.0)],
                    Stroke::new(1.0_f32, p.border),
                );
            }
        }

        ui.add_space(18.0);

        // Connected Devices Card
        let mut disconnect_key: Option<String> = None;
        card_frame(p).show(ui, |ui| {
            ui.set_width((content_w - 2.0).max(160.0));

            let header_resp = Frame::new().inner_margin(Margin::symmetric(20, 14)).show(ui, |ui| {
                ui.set_width((content_w - 42.0).max(120.0));
                ui.horizontal(|ui| {
                    let (m_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_svg(ui, "bytes://monitor.svg", MONITOR_SVG, m_rect, p.text_secondary);
                    ui.add_space(2.0);
                    ui.label(RichText::new("Connected devices").size(13.5).color(p.text_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} active", self.clients.len()))
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    });
                });
            }).response;

            let hr = header_resp.rect;
            ui.painter().line_segment(
                [pos2(hr.left(), hr.bottom()), pos2(hr.right(), hr.bottom())],
                Stroke::new(1.0_f32, p.border),
            );

            if self.clients.is_empty() {
                Frame::new().inner_margin(Margin::symmetric(20, 26)).show(ui, |ui| {
                    ui.set_width((content_w - 42.0).max(120.0));
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("No device connected.").size(13.0).color(p.text_muted));
                    });
                });
            } else {
                let total = self.clients.len();
                for (idx, client) in self.clients.iter().enumerate() {
                    let row_resp = Frame::new().inner_margin(Margin::symmetric(20, 13)).show(ui, |ui| {
                        ui.set_width((content_w - 42.0).max(120.0));
                        ui.horizontal(|ui| {
                            let disp = client.display.map(|d| format!("#{d}")).unwrap_or_else(|| "n/a".into());
                            ui.label(RichText::new(disp).size(13.0).color(p.accent));
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                let name = client.name.as_deref().unwrap_or("n/a");
                                ui.label(RichText::new(name).size(13.5).color(p.text_primary));
                                if self.settings.debug {
                                    let id = client.id.as_deref().unwrap_or("n/a");
                                    ui.label(RichText::new(id).size(11.5).monospace().color(p.text_muted));
                                }
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_secondary_button(
                                    ui,
                                    p,
                                    "Disconnect",
                                    "bytes://unplug.svg",
                                    UNPLUG_SVG,
                                    [112.0, 32.0],
                                    None,
                                    true,
                                ).clicked() {
                                    disconnect_key = Some(client.key.to_string().trim_matches('"').to_string());
                                }
                                ui.add_space(10.0);
                                if client.charging == Some(true) {
                                    let (z_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                    paint_svg(ui, "bytes://zap.svg", ZAP_SVG, z_rect, p.warn);
                                }
                                if let Some(b) = client.battery {
                                    let (bat_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                    draw_battery_icon(ui, bat_rect, b, p.err, p.warn_low, p.ok, p.text_secondary);
                                }
                                let batt = client.battery.map(|b| format!("{b}%")).unwrap_or_else(|| "n/a".into());
                                ui.label(RichText::new(batt).size(13.0).color(p.text_secondary));
                            });
                        });
                    }).response;

                    if idx + 1 < total {
                        let rr = row_resp.rect;
                        ui.painter().line_segment(
                            [pos2(rr.left(), rr.bottom()), pos2(rr.right(), rr.bottom())],
                            Stroke::new(1.0_f32, p.border),
                        );
                    }
                }
            }
        });

        if let Some(k) = disconnect_key {
            self.emit(UiCommand::DisconnectClient(k));
        }

        // Plugin Download Panels
        if !self.plugins.is_empty() {
            let plugins_snapshot = self.plugins.clone();
            for plugin in &plugins_snapshot {
            ui.add_space(16.0);
            card_frame(p).show(ui, |ui| {
                ui.set_width((content_w - 2.0).max(160.0));
                Frame::new().inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
                    ui.set_width((content_w - 42.0).max(120.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((content_w - 135.0).max(140.0));
                            ui.horizontal(|ui| {
                                if plugin.phase == "error" {
                                    let (e_rect, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                                    paint_svg(ui, "bytes://alert-circle.svg", ALERT_CIRCLE_SVG, e_rect, p.err);
                                }
                                ui.label(RichText::new(&plugin.name).size(13.5).color(p.text_primary));
                            });
                            let txt_col = if plugin.phase == "error" { p.err } else { p.text_muted };
                            ui.label(RichText::new(&plugin.text).size(12.0).color(txt_col));
                            ui.add_space(8.0);
                            let (bar_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                            ui.painter().rect(bar_rect, CornerRadius::same(3), p.bg_subtle, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                            if plugin.progress < 0.0 {
                                let t = (ui.ctx().input(|i| i.time) * 0.9).sin() as f32 * 0.5 + 0.5;
                                let w = bar_rect.width() * 0.35;
                                let x = bar_rect.left() + (bar_rect.width() - w) * t;
                                let fill_r = Rect::from_min_size(pos2(x, bar_rect.top()), vec2(w, bar_rect.height()));
                                ui.painter().rect_filled(fill_r, CornerRadius::same(3), p.accent);
                                ui.ctx().request_repaint();
                            } else {
                                let target = plugin.progress.clamp(0.0, 1.0);
                                let prev = self.plugin_anim.get(&plugin.id).copied().unwrap_or(0.0);
                                let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.05);
                                let anim_p = if (target - prev).abs() > 0.001 {
                                    ui.ctx().request_repaint();
                                    prev + (target - prev) * (1.0 - (-10.0 * dt).exp())
                                } else {
                                    target
                                };
                                self.plugin_anim.insert(plugin.id.clone(), anim_p);
                                let w = bar_rect.width() * anim_p.clamp(0.0, 1.0);
                                let fill_r = Rect::from_min_size(bar_rect.min, vec2(w, bar_rect.height()));
                                ui.painter().rect_filled(fill_r, CornerRadius::same(3), p.accent);
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::BOTTOM), |ui| {
                            ui.label(
                                RichText::new(plugin.speed.as_deref().unwrap_or("—"))
                                    .size(12.0)
                                    .color(p.text_muted),
                            );
                        });
                    });
                });
            });
            }
        }
    }

    fn render_settings(&mut self, ui: &mut Ui, p: Palette, content_w: f32) {
        let debug = self.settings.debug;
        let security_on = self.settings.security;
        let mut pending: Vec<UiCommand> = Vec::new();
        let mut open_pin = false;
        let mut open_devs = false;
        let row_w = (content_w - 2.0).max(160.0);

        ui.label(bold_text("General", 15.0, p.text_primary));
        ui.add_space(8.0);
        card_frame(p).show(ui, |ui| {
            ui.set_width(row_w);

            // 1. H.264 Encoder
            let cur_enc = self.settings.encoder.clone();
            setting_row(ui, p, row_w, "H.264 Encoder", None, Some("[h264_server].encoder"), debug, false, |ui| {
                if let Some(next) = native_combo(
                    ui,
                    p,
                    Id::new("cfg-encoder"),
                    &cur_enc,
                    &[("auto", "Auto"), ("nvenc", "NVENC"), ("x264", "x264")],
                    CONTROL_W,
                    None,
                ) {
                    self.settings.encoder = next.clone();
                    pending.push(UiCommand::Set {
                        section: "h264_server".into(),
                        key: "encoder".into(),
                        value: next,
                    });
                }
            });

            // 2. Monitor Output Index (chỉ chỉnh được khi đã có IddSampleDriver)
            let idd_ok = self.settings.idd_present;
            let mut locked_click = false;
            ui.scope(|ui| {
                if !idd_ok {
                    ui.set_opacity(0.5);
                }
                setting_row(ui, p, row_w, "Monitor Output Index", None, Some("[monitor_server].output_idx"), debug, false, |ui| {
                    if !idd_ok {
                        let (rect, resp) = ui.allocate_exact_size(vec2(CONTROL_W, 34.0), Sense::click());
                        ui.painter().rect(rect, CornerRadius::same(6), p.bg_input, Stroke::new(1.0_f32, p.border_strong), StrokeKind::Inside);
                        ui.painter().text(
                            pos2(rect.left() + 12.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            "0 - Primary Display Only",
                            FontId::proportional(12.0),
                            p.text_muted,
                        );
                        if resp.clicked() {
                            locked_click = true;
                        }
                        return;
                    }
                    let resp = styled_text_input(ui, p, "cfg-output-idx", &mut self.output_idx_draft, "auto", CONTROL_W, 34.0, true, false, None);
                    if resp.lost_focus() {
                        let trimmed = self.output_idx_draft.trim().to_string();
                        let final_val = if trimmed.is_empty() { "auto".to_string() } else { trimmed };
                        if final_val != self.settings.output_idx {
                            self.settings.output_idx = final_val.clone();
                            pending.push(UiCommand::Set {
                                section: "monitor_server".into(),
                                key: "output_idx".into(),
                                value: final_val,
                            });
                        }
                    }
                });
            });
            if locked_click {
                self.toast = Some(ToastState {
                    note: NotePayload { text: "Cannot configure this setting without a Virtual Display.".into(), err: false, restart: false },
                    expires_at: Instant::now() + Duration::from_secs(3),
                    restarting: false,
                });
            }

            // 3. Show Cursor
            setting_row(
                ui,
                p,
                row_w,
                "Show Cursor",
                Some("Turn off if the cursor is overwritten by another layer."),
                Some("[monitor_server].show_cursor"),
                debug,
                false,
                |ui| {
                    if toggle_switch(ui, p, &mut self.settings.show_cursor) {
                        pending.push(UiCommand::Set {
                            section: "monitor_server".into(),
                            key: "show_cursor".into(),
                            value: self.settings.show_cursor.to_string(),
                        });
                    }
                },
            );

            // 4. Virtual Display Auto-Install
            let cur_idd = self.settings.idd_auto.clone();
            setting_row(ui, p, row_w, "Virtual Display Auto-Install", None, Some("[virtual_display].idd_auto_install"), debug, false, |ui| {
                if let Some(next) = native_combo(
                    ui,
                    p,
                    Id::new("cfg-idd-auto"),
                    &cur_idd,
                    &[("ask", "Ask"), ("true", "On"), ("false", "Off")],
                    CONTROL_W,
                    None,
                ) {
                    self.settings.idd_auto = next.clone();
                    pending.push(UiCommand::Set {
                        section: "virtual_display".into(),
                        key: "idd_auto_install".into(),
                        value: next,
                    });
                }
            });

            // 5. Scale Threads: menu tối đa bằng số luồng CPU của máy; trên 50% thì hỏi xác nhận
            let cpu = self.settings.cpu_threads.max(1);
            let max_t = cpu;
            let cur_n: usize = self.settings.scale_threads.trim().parse().unwrap_or(0);
            let thread_opts: Vec<(String, String)> = std::iter::once(("0".to_string(), "Auto".to_string()))
                .chain((1..=max_t).map(|n| (n.to_string(), if n == 1 { "1 thread".to_string() } else { format!("{n} threads") })))
                .collect();
            let thread_refs: Vec<(&str, &str)> = thread_opts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let high_now = Self::threads_high(cur_n, cpu);
            let cur_threads = self.settings.scale_threads.trim().to_string();
            let mut ask_threads: Option<String> = None;
            setting_row_warn(
                ui,
                p,
                row_w,
                "Scale Threads",
                None,
                if high_now { Some("High CPU thread usage may reduce system responsiveness.") } else { None },
                Some("[rust].scale_threads (0 = auto)"),
                debug,
                false,
                |ui| {
                    if let Some(next) = native_combo(ui, p, Id::new("cfg-scale-threads"), &cur_threads, &thread_refs, CONTROL_W, None) {
                        let n: usize = next.parse().unwrap_or(0);
                        if Self::threads_high(n, cpu) {
                            ask_threads = Some(next); // hỏi xác nhận trước khi áp dụng
                        } else {
                            self.settings.scale_threads = next.clone();
                            pending.push(UiCommand::Set { section: "rust".into(), key: "scale_threads".into(), value: next });
                        }
                    }
                },
            );
            if ask_threads.is_some() {
                self.threads_confirm = ask_threads;
            }

            // 7. Connection Security
            setting_row(ui, p, row_w, "Connection Security", None, Some("[security].enabled"), debug, false, |ui| {
                if toggle_switch(ui, p, &mut self.settings.security) {
                    if !self.settings.security {
                        self.pin_modal_open = false;
                        self.dev_modal_open = false;
                    }
                    pending.push(UiCommand::Set {
                        section: "security".into(),
                        key: "enabled".into(),
                        value: self.settings.security.to_string(),
                    });
                }
            });

            // 8. Connection PIN
            setting_row(ui, p, row_w, "Connection PIN", None, Some("[security].pin (empty = no PIN)"), debug, false, |ui| {
                if icon_secondary_button(
                    ui,
                    p,
                    "Set",
                    "bytes://key.svg",
                    KEY_SVG,
                    [CONTROL_W, 34.0],
                    None,
                    security_on,
                ).clicked() {
                    open_pin = true;
                }
            });

            // 9. Devices list
            setting_row(ui, p, row_w, "Devices list", None, Some("[security].trusted_devices / rejected_devices"), debug, false, |ui| {
                if icon_secondary_button(
                    ui,
                    p,
                    "Open",
                    "bytes://sliders.svg",
                    SLIDERS_SVG,
                    [CONTROL_W, 34.0],
                    None,
                    security_on,
                ).clicked() {
                    open_devs = true;
                }
            });

            // 10. Continue running in the system tray.
            setting_row(ui, p, row_w, "Continue running in the system tray.", None, Some("[gui].keep_in_tray"), debug, false, |ui| {
                if toggle_switch(ui, p, &mut self.settings.tray) {
                    pending.push(UiCommand::Set {
                        section: "gui".into(),
                        key: "keep_in_tray".into(),
                        value: self.settings.tray.to_string(),
                    });
                }
            });

            // 11. Debug Mode (is_last = true -> no trailing divider)
            setting_row(ui, p, row_w, "Debug Mode", None, Some("[python].debug"), debug, true, |ui| {
                if toggle_switch(ui, p, &mut self.settings.debug) {
                    pending.push(UiCommand::Set {
                        section: "python".into(),
                        key: "debug".into(),
                        value: self.settings.debug.to_string(),
                    });
                }
            });
        });

        for cmd in pending {
            self.emit(cmd);
        }

        // ---- Add-ons: thành phần có thể tải thủ công (không có nút gỡ cài đặt) ----
        ui.add_space(18.0);
        ui.label(bold_text("Add-ons", 15.0, p.text_primary));
        ui.add_space(8.0);
        let busy = |id: &str| self.plugins.iter().any(|pl| pl.id == id && (pl.phase == "downloading" || pl.phase == "busy"));
        let ff_busy = busy("ffmpeg");
        let idd_busy = busy("idd");
        let ff_ok = self.settings.ffmpeg_installed;
        let idd_ok = self.settings.idd_present;
        let mut ask_ff = false;
        let mut ask_idd = false;
        card_frame(p).show(ui, |ui| {
            ui.set_width(row_w);
            let addon_row = |ui: &mut Ui, title: &str, desc: &str, ok: bool, busy: bool, last: bool, ask: &mut bool| {
                setting_row(ui, p, row_w, title, Some(desc), None, debug, last, |ui| {
                    if ok {
                        ui.label(RichText::new("Installed").size(13.0).color(p.ok));
                    } else if busy {
                        ui.label(RichText::new("Installing...").size(13.0).color(p.text_muted));
                    } else {
                        ui.label(RichText::new("Not installed").size(12.5).color(p.text_muted));
                        ui.add_space(8.0);
                        if primary_button(ui, p, "Install").clicked() {
                            *ask = true;
                        }
                    }
                });
            };
            addon_row(ui, "FFmpeg 5.1", "Image encoder (H.264). Without it, transmission performance may be reduced.", ff_ok, ff_busy, false, &mut ask_ff);
            addon_row(ui, "Virtual Display Driver", "Lets you extend to a separate virtual monitor.", idd_ok, idd_busy, true, &mut ask_idd);
        });
        if ask_ff {
            self.ffmpeg_confirm = true;
        }
        if ask_idd {
            self.addon_confirm = Some("idd");
        }

        if open_pin {
            self.pin_draft = self.settings.pin.clone();
            self.pin_error.clear();
            self.pin_focus_pending = true;
            self.pin_show = false;
            self.pin_modal_open = true;
        }
        if open_devs {
            self.dev_modal_open = true;
            self.emit(UiCommand::RequestDevices);
        }
    }

    fn render_logs(&mut self, ui: &mut Ui, p: Palette, content_w: f32, panel_h: f32) {
        let mut should_clear = false;
        let card_w = (content_w - 2.0).max(160.0);

        card_frame(p).show(ui, |ui| {
            ui.set_width(card_w);

            let header_resp = Frame::new().inner_margin(Margin::symmetric(20, 14)).show(ui, |ui| {
                ui.set_width((card_w - 40.0).max(120.0));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(bold_text("Runtime Logs", 13.5, p.text_primary));
                        ui.label(RichText::new("Process output stream.").size(12.0).color(p.text_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_secondary_button(
                            ui,
                            p,
                            "Clear",
                            "bytes://trash.svg",
                            TRASH_SVG,
                            [84.0, 32.0],
                            None,
                            true,
                        ).clicked() {
                            should_clear = true;
                        }
                        ui.add_space(8.0);
                        styled_text_input(
                            ui,
                            p,
                            "logs-filter",
                            &mut self.log_filter,
                            "Filter logs...",
                            190.0,
                            32.0,
                            false,
                            false,
                            Some(("bytes://search.svg", SEARCH_SVG)),
                        );
                    });
                });
            }).response;

            let hr = header_resp.rect;
            ui.painter().line_segment(
                [pos2(hr.left(), hr.bottom()), pos2(hr.right(), hr.bottom())],
                Stroke::new(1.0_f32, p.border),
            );

            Frame::new()
                .fill(p.bg_input)
                .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 })
                .inner_margin(Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    let console_w = (card_w - 40.0).max(120.0);
                    let console_h = (panel_h - 48.0 - hr.height() - 34.0).max(200.0);
                    ui.set_width(console_w);

                    self.refresh_log_filter();
                    let total_rows = self.filtered_log_indices.len();

                    ui.allocate_ui_with_layout(
                        vec2(console_w, console_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_min_size(vec2(console_w, console_h));
                            if total_rows == 0 {
                                let pad = ((console_h - 48.0) * 0.5).max(16.0);
                                ui.add_space(pad);
                                ui.vertical_centered(|ui| {
                                    let (t_rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                    paint_svg(ui, "bytes://terminal-empty.svg", TERMINAL_SVG, t_rect, p.text_muted);
                                    ui.add_space(6.0);
                                    let empty_txt = if self.logs.is_empty() { "No log output." } else { "No matching log lines." };
                                    ui.label(RichText::new(empty_txt).size(13.0).color(p.text_muted));
                                });
                            } else {
                                ScrollArea::vertical()
                                    .auto_shrink([false, false])
                                    .stick_to_bottom(true)
                                    .show_rows(ui, 18.0, total_rows, |ui, row_range| {
                                        for row_idx in row_range {
                                            if let Some(line) = self.filtered_log_indices.get(row_idx).and_then(|&idx| self.logs.get(idx)) {
                                                let is_err = line.msg.starts_with("ERR");
                                                let is_warn = !is_err && (line.msg.contains("WARNING") || line.msg.contains("CẢNH BÁO"));
                                                let msg_col = if is_err { p.err } else if is_warn { p.warn } else { p.text_primary };
                                                ui.horizontal(|ui| {
                                                    ui.set_height(18.0);
                                                    ui.add_sized(
                                                        [96.0, 18.0],
                                                        egui::Label::new(RichText::new(&line.tag).size(12.5).monospace().strong().color(p.accent)).truncate(),
                                                    );
                                                    let resp = ui.add(
                                                        egui::Label::new(RichText::new(&line.msg).size(12.5).monospace().color(msg_col)).truncate(),
                                                    );
                                                    if resp.hovered() {
                                                        resp.on_hover_text(&line.msg);
                                                    }
                                                });
                                            }
                                        }
                                    });
                            }
                        },
                    );
                });
        });

        if should_clear {
            self.logs.clear();
            self.logs_dirty = true;
            self.emit(UiCommand::ClearLogs);
        }
    }

    fn render_about(&mut self, ui: &mut Ui, p: Palette, content_w: f32) {
        // Hero Card (forced full content_w)
        card_frame(p).show(ui, |ui| {
            ui.set_width((content_w - 2.0).max(160.0));
            Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
                ui.set_width((content_w - 50.0).max(120.0));
                ui.horizontal(|ui| {
                    let (emblem_rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                    if let Some(tex) = &self.icon_texture {
                        ui.painter().image(
                            tex.id(),
                            emblem_rect,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        draw_app_emblem(ui, emblem_rect, p.accent, p.bg_subtle, p.border_strong);
                    }
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(bold_text("DeviceExtend", 18.0, p.text_primary));
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Version {}", self.app_version)).size(12.5).color(p.text_muted));
                            ui.label(RichText::new("·").size(12.5).color(p.text_muted));
                            ui.label(RichText::new("Cross-Platform Display Extender").size(12.5).color(p.text_muted));
                        });
                    });
                });
                ui.add_space(14.0);
                ui.label(RichText::new(&self.app_description).size(13.5).color(p.text_secondary));
            });
        });

        ui.add_space(16.0);

        // 2-Column Social Links Card (bounded exact rect; vertical divider strictly inside card)
        let mut open_url: Option<&'static str> = None;
        let (links_rect, _) = ui.allocate_exact_size(vec2(content_w, 72.0), Sense::hover());
        ui.painter().rect(
            links_rect,
            CornerRadius::same(8),
            p.bg_surface,
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );

        let col_w = links_rect.width() * 0.5;
        let links = [
            ("GitHub", "github.com/duyanh243-dev", GITHUB_URL, "bytes://github.svg", GITHUB_SVG),
            ("YouTube", "youtube.com/@hoangduyanh952", YOUTUBE_URL, "bytes://youtube.svg", YOUTUBE_SVG),
        ];

        for (i, (title, sub, url, uri, svg_bytes)) in links.iter().enumerate() {
            let x0 = links_rect.left() + col_w * (i as f32);
            let cell_rect = Rect::from_min_size(pos2(x0, links_rect.top()), vec2(col_w, links_rect.height()));
            let resp = ui.interact(cell_rect, Id::new(("about-link", i)), Sense::click());

            let hov = hover_t(ui, resp.id, resp.hovered());
            if hov > 0.0 {
                let corner = if i == 0 {
                    CornerRadius { nw: 8, ne: 0, sw: 8, se: 0 }
                } else {
                    CornerRadius { nw: 0, ne: 8, sw: 0, se: 8 }
                };
                ui.painter().rect_filled(cell_rect.shrink(1.0), corner, with_alpha(p.bg_subtle, hov));
            }
            if resp.clicked() {
                open_url = Some(*url);
            }

            let inner = cell_rect.shrink2(vec2(20.0, 16.0));
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                ui.horizontal_centered(|ui| {
                    let (badge_rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                    ui.painter().rect(
                        badge_rect,
                        CornerRadius::same(8),
                        p.bg_subtle,
                        Stroke::new(1.0_f32, p.border),
                        StrokeKind::Inside,
                    );
                    let icon_rect = Rect::from_center_size(badge_rect.center(), vec2(17.0, 17.0));
                    paint_svg(ui, uri, svg_bytes, icon_rect, p.text_primary);

                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(bold_text(*title, 13.5, p.text_primary));
                        ui.label(RichText::new(*sub).size(12.0).monospace().color(p.text_muted));
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let shift = vec2(2.0, -2.0) * hov;
                        let (arr_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        let arr_col = lerp_color(p.text_muted, p.text_primary, hov);
                        paint_svg(
                            ui,
                            "bytes://arrow-up-right.svg",
                            ARROW_UP_RIGHT_SVG,
                            arr_rect.translate(shift),
                            arr_col,
                        );
                    });
                });
            });
        }

        // Single clean middle vertical divider strictly inside links_rect
        let mid_x = links_rect.center().x;
        ui.painter().line_segment(
            [pos2(mid_x, links_rect.top() + 1.0), pos2(mid_x, links_rect.bottom() - 1.0)],
            Stroke::new(1.0_f32, p.border),
        );

        if let Some(url) = open_url {
            self.emit(UiCommand::OpenUrl(url.to_string()));
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context, p: Palette) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.ffmpeg_confirm {
                self.ffmpeg_confirm = false;
            } else if self.addon_confirm.is_some() {
                self.addon_confirm = None;
            } else if self.threads_confirm.is_some() {
                self.threads_confirm = None;
            } else if self.pin_modal_open {
                self.pin_modal_open = false;
            } else if self.dev_modal_open {
                self.dev_modal_open = false;
            }
        }

        let any_modal = self.ffmpeg_confirm || self.addon_confirm.is_some() || self.threads_confirm.is_some() || self.pin_modal_open || self.dev_modal_open || self.prompt.as_ref().is_some_and(|pr| pr.prompt.kind.as_deref() != Some("connect"));
        if !any_modal {
            return;
        }

        // Dimmed backdrop
        egui::Area::new(Id::new("modal-backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                ui.painter().rect_filled(screen, CornerRadius::same(0), Color32::from_rgba_unmultiplied(0, 0, 0, 115));
                ui.allocate_exact_size(screen.size(), Sense::click());
            });

        // Xác nhận cài Virtual Display (từ Add-ons)
        if self.addon_confirm.is_some() {
            let mut answer: Option<bool> = None;
            egui::Area::new(Id::new("addon-modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(24))
                        .show(ui, |ui| {
                            ui.set_width(420.0);
                            ui.label(bold_text("Confirm", 15.0, p.text_primary));
                            ui.add_space(8.0);
                            ui.label(RichText::new("Would you like to start the Virtual Display Driver installation now? It will download the driver and add its certificate to the Windows trusted stores. Administrator rights are required.").size(13.5).color(p.text_secondary));
                            ui.add_space(16.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Cancel").clicked() {
                                    answer = Some(false);
                                }
                                if primary_button(ui, p, "Install").clicked() {
                                    answer = Some(true);
                                }
                            });
                        });
                });
            match answer {
                Some(true) => {
                    self.addon_confirm = None;
                    self.emit(UiCommand::InstallIdd);
                }
                Some(false) => self.addon_confirm = None,
                None => {}
            }
        }

        // Xác nhận cài FFmpeg
        if self.ffmpeg_confirm {
            let mut answer: Option<bool> = None;
            egui::Area::new(Id::new("ffmpeg-modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(24))
                        .show(ui, |ui| {
                            ui.set_width(420.0);
                            ui.label(bold_text("Confirm", 15.0, p.text_primary));
                            ui.add_space(8.0);
                            ui.label(RichText::new("Would you like to start the FFmpeg installation now?").size(13.5).color(p.text_secondary));
                            ui.add_space(16.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Cancel").clicked() {
                                    answer = Some(false);
                                }
                                if primary_button(ui, p, "Install").clicked() {
                                    answer = Some(true);
                                }
                            });
                        });
                });
            match answer {
                Some(true) => {
                    self.ffmpeg_confirm = false;
                    self.emit(UiCommand::InstallFfmpeg);
                }
                Some(false) => self.ffmpeg_confirm = false,
                None => {}
            }
        }

        // Xác nhận dùng nhiều luồng CPU
        if let Some(val) = self.threads_confirm.clone() {
            let mut answer: Option<bool> = None;
            egui::Area::new(Id::new("threads-modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(24))
                        .show(ui, |ui| {
                            ui.set_width(420.0);
                            ui.label(bold_text("Scale Threads", 15.0, p.text_primary));
                            ui.add_space(8.0);
                            ui.label(RichText::new("Using too many CPU threads may affect system performance. Do you want to continue?").size(13.5).color(p.text_secondary));
                            ui.add_space(16.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Cancel").clicked() {
                                    answer = Some(false);
                                }
                                if primary_button(ui, p, "Continue").clicked() {
                                    answer = Some(true);
                                }
                            });
                        });
                });
            match answer {
                Some(true) => {
                    self.settings.scale_threads = val.clone();
                    self.threads_confirm = None;
                    self.emit(UiCommand::Set { section: "rust".into(), key: "scale_threads".into(), value: val });
                }
                Some(false) => self.threads_confirm = None,
                None => {}
            }
        }

        // PIN Modal (matches original HTML: single full-width password field, "PIN" placeholder, Enter submits, no Show button)
        if self.pin_modal_open {
            let mut pin_cmd: Option<UiCommand> = None;
            egui::Area::new(Id::new("pin-modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(24, 22))
                        .show(ui, |ui| {
                            ui.set_width(412.0);
                            ui.label(bold_text("Add a PIN to the connection.", 15.0, p.text_primary));
                            ui.add_space(10.0);

                            // Chặn ký tự không phải số TRƯỚC khi ô nhập nhìn thấy (không còn nháy chữ rồi mới mất), giới hạn 8 số
                            let room = 8usize.saturating_sub(self.pin_draft.chars().count());
                            ui.input_mut(|i| {
                                i.events.retain_mut(|e| match e {
                                    egui::Event::Text(t) | egui::Event::Paste(t) => {
                                        t.retain(|c| c.is_ascii_digit());
                                        t.truncate(room);
                                        !t.is_empty()
                                    }
                                    _ => true,
                                })
                            });
                            let mut pin_resp = None;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                pin_resp = Some(styled_text_input(
                                    ui,
                                    p,
                                    "pin-input",
                                    &mut self.pin_draft,
                                    "PIN",
                                    370.0,
                                    36.0,
                                    true,
                                    !self.pin_show,
                                    None,
                                ));
                                let (eye_rect, eye_resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                                let col = if self.pin_show { p.text_primary } else { lerp_color(p.text_muted, p.text_primary, hover_t(ui, eye_resp.id, eye_resp.hovered())) };
                                paint_svg(ui, "bytes://eye.svg", EYE_SVG, Rect::from_center_size(eye_rect.center(), vec2(18.0, 18.0)), col);
                                if eye_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.pin_show = !self.pin_show;
                                }
                            });
                            let pin_resp = pin_resp.expect("pin input");
                            if self.pin_focus_pending {
                                pin_resp.request_focus();
                                self.pin_focus_pending = false;
                            }
                            if pin_resp.changed() {
                                self.pin_error.clear();
                            }
                            self.pin_draft.retain(|c| c.is_ascii_digit());
                            self.pin_draft.truncate(8);

                            let enter_submit = pin_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

                            ui.add_space(4.0);
                            ui.allocate_ui(vec2(412.0, 16.0), |ui| {
                                if !self.pin_error.is_empty() {
                                    ui.label(RichText::new(&self.pin_error).size(12.0).color(p.err));
                                }
                            });
                            ui.add_space(8.0);

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, p, "Save").clicked() || enter_submit {
                                    let v = self.pin_draft.trim().to_string();
                                    if !v.is_empty() && !(4..=8).contains(&v.len()) {
                                        self.pin_error = "PIN must be 4-8 digits.".into();
                                    } else {
                                        self.settings.pin = v.clone();
                                        self.pin_modal_open = false;
                                        pin_cmd = Some(UiCommand::Set {
                                            section: "security".into(),
                                            key: "pin".into(),
                                            value: v,
                                        });
                                    }
                                }
                                if secondary_button(ui, p, "Cancel").clicked() {
                                    self.pin_modal_open = false;
                                }
                            });
                        });
                });
            if let Some(cmd) = pin_cmd {
                self.emit(cmd);
            }
        }

        // Devices List Modal
        if self.dev_modal_open {
            let mut dev_action: Option<(String, String)> = None;
            let mut close = false;

            egui::Area::new(Id::new("dev-modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(22))
                        .show(ui, |ui| {
                            ui.set_width(540.0);
                            ui.horizontal(|ui| {
                                ui.label(bold_text("Devices list", 15.0, p.text_primary));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (close_rect, close_resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                                    let chov = hover_t(ui, close_resp.id, close_resp.hovered());
                                        if chov > 0.0 {
                                            ui.painter().rect_filled(close_rect, CornerRadius::same(6), with_alpha(p.danger_hover, chov));
                                    }
                                    let x_col = lerp_color(p.text_secondary, p.err, chov);
                                    let x_rect = Rect::from_center_size(close_rect.center(), vec2(15.0, 15.0));
                                    paint_svg(ui, "bytes://x.svg", X_SVG, x_rect, x_col);
                                    if close_resp.clicked() {
                                        close = true;
                                    }
                                });
                            });
                            ui.add_space(12.0);
                            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                                if self.devices.is_empty() {
                                    ui.add_space(24.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("No devices yet. A device appears here after you choose “Always allow” for it.")
                                                .size(13.0)
                                                .color(p.text_muted),
                                        );
                                    });
                                    ui.add_space(24.0);
                                } else {
                                    for d in &self.devices {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(RichText::new(&d.name).size(13.5).color(p.text_primary));
                                                if self.settings.debug {
                                                    ui.label(RichText::new(&d.id).size(11.5).monospace().color(p.text_muted));
                                                }
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                let cur = if d.allowed { "allowed" } else { "rejected" };
                                                let tone = if d.allowed { p.ok } else { p.err };
                                                if let Some(act) = native_combo(
                                                    ui,
                                                    p,
                                                    Id::new(("dev", &d.id)),
                                                    cur,
                                                    &[("allowed", "Allowed"), ("rejected", "Rejected"), ("remove", "Remove")],
                                                    132.0,
                                                    Some(tone),
                                                ) {
                                                    if !((act == "allowed" && d.allowed) || (act == "rejected" && !d.allowed)) {
                                                        dev_action = Some((d.id.clone(), act));
                                                    }
                                                }
                                            });
                                        });
                                        ui.add_space(10.0);
                                    }
                                }
                            });
                        });
                });

            if close {
                self.dev_modal_open = false;
            }
            if let Some((id, action)) = dev_action {
                self.emit(UiCommand::DeviceAction { id, action });
            }
        }

        // General Prompt Modal
        let mut prompt_picked: Option<usize> = None;
        if let Some(pr) = &self.prompt {
            if pr.prompt.kind.as_deref() != Some("connect") {
                let title = pr.prompt.title.clone();
                let body = pr.prompt.body.clone();
                let buttons = pr.prompt.buttons.clone();

                egui::Area::new(Id::new("prompt-modal"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(p.bg_surface)
                            .stroke(Stroke::new(1.0_f32, p.border_strong))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(24))
                            .show(ui, |ui| {
                                ui.set_width(420.0);
                                ui.label(bold_text(title, 15.0, p.text_primary));
                                ui.add_space(8.0);
                                ui.label(RichText::new(body).size(13.5).color(p.text_secondary));
                                ui.add_space(16.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    for (i, lbl) in buttons.iter().enumerate().rev() {
                                        let resp = if i == 0 {
                                            primary_button(ui, p, lbl)
                                        } else {
                                            secondary_button(ui, p, lbl)
                                        };
                                        if resp.clicked() {
                                            prompt_picked = Some(i);
                                        }
                                    }
                                });
                            });
                    });
            }
        }
        if let Some(idx) = prompt_picked {
            self.prompt = None;
            self.emit(UiCommand::PromptChoice(idx));
        }
    }

    fn render_toast(&mut self, ctx: &egui::Context, p: Palette) {
        const FADE: f32 = 0.45;
        const ROW_H: f32 = 34.0;
        let mut restart_clicked = false;
        if let Some(toast) = &mut self.toast {
            let left = toast.expires_at.saturating_duration_since(Instant::now()).as_secs_f32();
            let alpha = (left / FADE).clamp(0.0, 1.0);
            egui::Area::new(Id::new("toast-banner"))
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0))
                .show(ctx, |ui| {
                    ui.set_opacity(alpha);
                    let border = if toast.note.err { p.err } else { p.border_strong };
                    let text_col = if toast.note.err { p.err } else { p.text_primary };
                    let galley = ui.fonts(|f| f.layout_no_wrap(toast.note.text.clone(), egui::FontId::proportional(13.0), text_col));
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.set_min_height(ROW_H);
                                // chữ: ô cao đúng bằng hàng, căn giữa theo chiều dọc
                                let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x, ROW_H), Sense::hover());
                                let pos = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
                                ui.painter().galley(pos, galley.clone(), text_col);
                                if toast.note.restart {
                                    ui.add_space(8.0);
                                    ui.add_enabled_ui(!toast.restarting, |ui| {
                                        if primary_button(ui, p, "Restart app").clicked() {
                                            toast.restarting = true;
                                            restart_clicked = true;
                                        }
                                    });
                                    ui.add_space(2.0);
                                }
                                // nút "x" giống nút đóng của popup "Devices list"
                                let (close_rect, close_resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                                let chov = hover_t(ui, close_resp.id, close_resp.hovered());
                                    if chov > 0.0 {
                                        ui.painter().rect_filled(close_rect, CornerRadius::same(6), with_alpha(p.danger_hover, chov));
                                }
                                let x_col = lerp_color(p.text_secondary, p.err, chov);
                                let x_rect = Rect::from_center_size(close_rect.center(), vec2(15.0, 15.0));
                                paint_svg(ui, "bytes://x.svg", X_SVG, x_rect, x_col);
                                if close_resp.clicked() {
                                    let end = Instant::now() + Duration::from_secs_f32(FADE);
                                    if end < toast.expires_at {
                                        toast.expires_at = end;
                                    }
                                }
                            });
                        });
                });
            if left < FADE + 0.05 {
                ctx.request_repaint(); // đang mờ dần: vẽ liên tục cho mượt
            }
        }
        if restart_clicked {
            self.emit(UiCommand::RestartApp);
        }
    }
}
