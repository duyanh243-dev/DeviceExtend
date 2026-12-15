//! Bước thiết lập lần đầu (chào mừng, giao diện, điều khoản, thành phần). Giao diện do người dùng thiết kế; logic nối ở `native.rs`.
#![allow(dead_code)]
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{
    pos2, vec2, Align, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Frame, Layout,
    Margin, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions,
    ThemePreference, Ui, Visuals,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStep {
    Welcome,
    Themes,
    Terms,
    Components,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocTab {
    TermsOfUse,
    GplV3,
}

#[derive(Debug, Clone)]
pub struct SetupSelection {
    pub theme_mode: ThemeMode,
    pub accepted_terms_of_use: bool,
    pub accepted_gpl_v3: bool,
    pub install_ffmpeg_5_1: bool,
    pub install_virtual_display: bool,
}

impl Default for SetupSelection {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            accepted_terms_of_use: false,
            accepted_gpl_v3: false,
            install_ffmpeg_5_1: true,
            install_virtual_display: true,
        }
    }
}

const TERMS_URL: &str = "https://raw.githubusercontent.com/duyanh243-dev/DeviceExtend/refs/heads/main/docs/Terms_of_Use.md";
const LICENSE_URL: &str = "https://raw.githubusercontent.com/duyanh243-dev/DeviceExtend/refs/heads/main/LICENSE";

/// Nội dung một văn bản tải qua mạng.
#[derive(Clone)]
enum DocLoad {
    Loading,
    Ready { text: String, offline_copy: bool },
    Failed(String),
}

type DocSlot = Arc<Mutex<DocLoad>>;

/// Tải văn bản ở luồng riêng; lưu bản sao vào data/cache/download để còn xem được khi mất mạng.
fn spawn_fetch(slot: DocSlot, url: &'static str, cache_name: &'static str, markdown: bool, ctx: egui::Context) {
    if let Ok(mut g) = slot.lock() {
        *g = DocLoad::Loading;
    }
    let _ = std::thread::Builder::new().name("terms-fetch".into()).spawn(move || {
        crate::paths::prepare();
        let cache = crate::paths::download_dir().map(|d| d.join(cache_name));
        let result = match crate::httpget::get_text(url) {
            Ok(t) => {
                if let Some(c) = &cache {
                    let _ = std::fs::write(c, &t);
                }
                DocLoad::Ready { text: if markdown { strip_markdown(&t) } else { t }, offline_copy: false }
            }
            Err(e) => match cache.as_ref().and_then(|c| std::fs::read_to_string(c).ok()) {
                Some(t) => DocLoad::Ready { text: if markdown { strip_markdown(&t) } else { t }, offline_copy: true },
                None => DocLoad::Failed(e),
            },
        };
        if let Ok(mut g) = slot.lock() {
            *g = result;
        }
        ctx.request_repaint();
    });
}

/// Bỏ ký hiệu markdown cơ bản để đọc như văn bản thường.
fn strip_markdown(t: &str) -> String {
    let mut out = String::new();
    for line in t.lines() {
        let l = line.trim_end();
        let l = l.trim_start_matches('#').trim_start();
        let l = if let Some(r) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) { format!("• {r}") } else { l.to_string() };
        out.push_str(&l.replace("**", "").replace("__", "").replace('`', ""));
        out.push('\n');
    }
    out
}

#[derive(Clone, Copy)]
struct Palette {
    mica: Color32,
    canvas: Color32,
    surface: Color32,
    subtle: Color32,
    hover: Color32,
    input: Color32,
    border: Color32,
    border_strong: Color32,
    text_primary: Color32,
    text_secondary: Color32,
    text_muted: Color32,
    accent: Color32,
    accent_hover: Color32,
    accent_text: Color32,
    success: Color32,
    warning: Color32,
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        lerp_u8(a.r(), b.r(), t),
        lerp_u8(a.g(), b.g(), t),
        lerp_u8(a.b(), b.b(), t),
        lerp_u8(a.a(), b.a(), t),
    )
}

fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    c.gamma_multiply((alpha as f32) / 255.0)
}

fn fade_color(c: Color32, t: f32) -> Color32 {
    c.gamma_multiply(t.clamp(0.0, 1.0))
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(target_os = "windows")]
fn windows_system_dark_mode() -> Option<bool> {
    const HKEY_CURRENT_USER: isize = (0x8000_0001_u32 as i32) as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut u8,
            pcb_data: *mut u32,
        ) -> i32;
    }
    let subkey: Vec<u16> =
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
    let value: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut data: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast::<u8>(),
            &mut size,
        )
    };
    if status == 0 {
        Some(data == 0)
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
fn windows_system_dark_mode() -> Option<bool> {
    None
}

fn resolve_system_dark(ctx: &egui::Context) -> bool {
    if let Some(win_dark) = windows_system_dark_mode() {
        return win_dark;
    }
    if let Some(sys) = ctx.input(|i| i.raw.system_theme) {
        return sys == egui::Theme::Dark;
    }
    ctx.theme() == egui::Theme::Dark
}

fn resolve_dark_for_mode(ctx: &egui::Context, mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::System => resolve_system_dark(ctx),
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
    }
}

impl Palette {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        Self {
            mica: lerp_color(a.mica, b.mica, t),
            canvas: lerp_color(a.canvas, b.canvas, t),
            surface: lerp_color(a.surface, b.surface, t),
            subtle: lerp_color(a.subtle, b.subtle, t),
            hover: lerp_color(a.hover, b.hover, t),
            input: lerp_color(a.input, b.input, t),
            border: lerp_color(a.border, b.border, t),
            border_strong: lerp_color(a.border_strong, b.border_strong, t),
            text_primary: lerp_color(a.text_primary, b.text_primary, t),
            text_secondary: lerp_color(a.text_secondary, b.text_secondary, t),
            text_muted: lerp_color(a.text_muted, b.text_muted, t),
            accent: lerp_color(a.accent, b.accent, t),
            accent_hover: lerp_color(a.accent_hover, b.accent_hover, t),
            accent_text: lerp_color(a.accent_text, b.accent_text, t),
            success: lerp_color(a.success, b.success, t),
            warning: lerp_color(a.warning, b.warning, t),
        }
    }

    fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                mica: Color32::from_rgb(24, 24, 27),
                canvas: Color32::from_rgb(18, 18, 20),
                surface: Color32::from_rgb(28, 28, 32),
                subtle: Color32::from_rgb(36, 36, 41),
                hover: Color32::from_rgb(45, 45, 52),
                input: Color32::from_rgb(21, 21, 24),
                border: Color32::from_rgb(43, 43, 49),
                border_strong: Color32::from_rgb(60, 60, 68),
                text_primary: Color32::from_rgb(244, 244, 245),
                text_secondary: Color32::from_rgb(161, 161, 170),
                text_muted: Color32::from_rgb(113, 113, 122),
                accent: Color32::from_rgb(228, 228, 231),
                accent_hover: Color32::WHITE,
                accent_text: Color32::from_rgb(18, 18, 20),
                success: Color32::from_rgb(34, 197, 94),
                warning: Color32::from_rgb(245, 158, 11),
            }
        } else {
            Self {
                mica: Color32::from_rgb(241, 243, 247),
                canvas: Color32::from_rgb(248, 249, 252),
                surface: Color32::WHITE,
                subtle: Color32::from_rgb(243, 245, 248),
                hover: Color32::from_rgb(234, 238, 244),
                input: Color32::WHITE,
                border: Color32::from_rgb(227, 230, 238),
                border_strong: Color32::from_rgb(207, 213, 224),
                text_primary: Color32::from_rgb(17, 24, 39),
                text_secondary: Color32::from_rgb(71, 85, 105),
                text_muted: Color32::from_rgb(100, 116, 139),
                accent: Color32::from_rgb(0, 103, 192),
                accent_hover: Color32::from_rgb(0, 87, 163),
                accent_text: Color32::WHITE,
                success: Color32::from_rgb(22, 163, 74),
                warning: Color32::from_rgb(217, 119, 6),
            }
        }
    }
}

struct IconTextures {
    doc: TextureHandle,
    layers: TextureHandle,
    devices: TextureHandle,
    zap: TextureHandle,
    shield: TextureHandle,
}

impl IconTextures {
    fn new(ctx: &egui::Context) -> Self {
        Self {
            doc: make_sdf_icon(ctx, "de_icon_doc", 64, sdf_doc),
            layers: make_sdf_icon(ctx, "de_icon_layers", 64, sdf_layers),
            devices: make_sdf_icon(ctx, "de_icon_devices", 64, sdf_devices),
            zap: make_sdf_icon(ctx, "de_icon_zap", 64, sdf_zap),
            shield: make_sdf_icon(ctx, "de_icon_shield", 64, sdf_shield),
        }
    }
}

pub struct SetupWizardApp {
    pub theme_mode: ThemeMode,
    pub step: SetupStep,
    pub doc_tab: DocTab,
    pub selection: SetupSelection,
    last_resolved_dark: bool,
    icons: IconTextures,
    welcome_anim_at: Option<Instant>,
    step_anim_at: Option<Instant>,
    step_dir: f32,
    doc_anim_at: Option<Instant>,
    closing_at: Option<Instant>,
    finish_notified: bool,
    finished: bool,
    terms_doc: DocSlot,
    license_doc: DocSlot,
}

impl SetupWizardApp {
    pub fn new(ctx: &egui::Context) -> Self {
        let theme_mode = ThemeMode::System;
        let resolved_dark = resolve_dark_for_mode(ctx, theme_mode);
        ctx.set_theme(if resolved_dark {
            ThemePreference::Dark
        } else {
            ThemePreference::Light
        });
        apply_theme(ctx, resolved_dark);
        let icons = IconTextures::new(ctx);

        let terms_doc: DocSlot = Arc::new(Mutex::new(DocLoad::Loading));
        let license_doc: DocSlot = Arc::new(Mutex::new(DocLoad::Loading));
        spawn_fetch(terms_doc.clone(), TERMS_URL, "Terms_of_Use.md", true, ctx.clone());
        spawn_fetch(license_doc.clone(), LICENSE_URL, "LICENSE.txt", false, ctx.clone());

        Self {
            theme_mode,
            step: SetupStep::Welcome,
            doc_tab: DocTab::TermsOfUse,
            selection: SetupSelection::default(),
            last_resolved_dark: resolved_dark,
            icons,
            welcome_anim_at: Some(Instant::now()),
            step_anim_at: None,
            step_dir: 1.0,
            doc_anim_at: None,
            closing_at: None,
            finish_notified: false,
            finished: false,
            terms_doc,
            license_doc,
        }
    }

    fn set_theme_mode(&mut self, ctx: &egui::Context, next: ThemeMode) {
        if self.theme_mode != next {
            self.theme_mode = next;
            self.selection.theme_mode = next;
            let resolved_dark = resolve_dark_for_mode(ctx, next);
            ctx.set_theme(if resolved_dark {
                ThemePreference::Dark
            } else {
                ThemePreference::Light
            });
            if resolved_dark != self.last_resolved_dark {
                self.last_resolved_dark = resolved_dark;
                apply_theme(ctx, resolved_dark);
            }
        }
    }

    fn set_step(&mut self, next: SetupStep) {
        if self.step != next {
            if next == SetupStep::Welcome {
                self.welcome_anim_at = None;
            }
            self.step_dir = match (self.step, next) {
                (SetupStep::Welcome, SetupStep::Themes) => 1.0,
                (SetupStep::Themes, SetupStep::Welcome) => -1.0,
                (SetupStep::Themes, SetupStep::Terms) => 1.0,
                (SetupStep::Terms, SetupStep::Themes) => -1.0,
                (SetupStep::Terms, SetupStep::Components) => 1.0,
                (SetupStep::Components, SetupStep::Terms) => -1.0,
                _ => 1.0,
            };
            self.step = next;
            self.step_anim_at = Some(Instant::now());
        }
    }

    fn set_doc_tab(&mut self, next: DocTab) {
        if self.doc_tab != next {
            self.doc_tab = next;
            self.doc_anim_at = Some(Instant::now());
        }
    }

    /// Đã bấm Finish và hiệu ứng mờ dần xong: bên ngoài chuyển sang giao diện chính.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn selection(&self) -> SetupSelection {
        self.selection.clone()
    }

    /// Giao diện tối hay sáng sau khi đã quy đổi chế độ System.
    pub fn resolved_dark(&self) -> bool {
        self.last_resolved_dark
    }

    fn trigger_finish(&mut self) {
        if !self.finish_notified {
            self.finish_notified = true;
        }
        if self.closing_at.is_none() {
            self.closing_at = Some(Instant::now());
        }
    }
}

fn advance_timer(slot: &mut Option<Instant>, duration_secs: f32, ctx: &egui::Context) -> f32 {
    if let Some(start) = *slot {
        let t = (start.elapsed().as_secs_f32() / duration_secs).clamp(0.0, 1.0);
        if t >= 1.0 {
            *slot = None;
            1.0
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
            t
        }
    } else {
        1.0
    }
}

impl SetupWizardApp {
    /// Vẽ một khung hình (gọi mỗi lần `update` của ứng dụng chính khi đang ở chế độ thiết lập).
    pub fn show(&mut self, ctx: &egui::Context) {
        let resolved_dark = resolve_dark_for_mode(ctx, self.theme_mode);
        if resolved_dark != self.last_resolved_dark {
            self.last_resolved_dark = resolved_dark;
            ctx.set_theme(if resolved_dark {
                ThemePreference::Dark
            } else {
                ThemePreference::Light
            });
            apply_theme(ctx, resolved_dark);
        }

        // Time-bounded transitions: stops repainting once complete (~0% idle CPU)
        let dark_t = ctx.animate_bool_with_time(egui::Id::new("theme_dark_t"), resolved_dark, 0.22);
        let p = Palette::lerp(Palette::from_dark(false), Palette::from_dark(true), dark_t);

        let step_t = ease_out_cubic(advance_timer(&mut self.step_anim_at, 0.22, ctx));
        let doc_t = ease_out_cubic(advance_timer(&mut self.doc_anim_at, 0.18, ctx));

        let fade_out_progress = if let Some(start) = self.closing_at {
            let t = (start.elapsed().as_secs_f32() / 0.28).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.finished = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            t
        } else {
            0.0
        };

        let can_continue_terms =
            self.selection.accepted_gpl_v3 && self.selection.accepted_terms_of_use;

        let footer_h = 60.0;

        if matches!(self.step, SetupStep::Welcome | SetupStep::Themes) {
            if self.step == SetupStep::Themes {
                egui::TopBottomPanel::bottom("themes_footer")
                    .exact_height(footer_h)
                    .frame(
                        Frame::new()
                            .fill(p.surface)
                            .inner_margin(Margin::ZERO)
                            .stroke(Stroke::NONE),
                    )
                    .show(ctx, |ui| {
                        let footer_rect = ui.max_rect();
                        ui.painter().line_segment(
                            [
                                pos2(footer_rect.left(), footer_rect.top()),
                                pos2(footer_rect.right(), footer_rect.top()),
                            ],
                            Stroke::new(1.0_f32, p.border),
                        );
                        Frame::new()
                            .inner_margin(Margin::symmetric(28, 14))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if secondary_button(ui, p, "Back").clicked() {
                                        self.set_step(SetupStep::Welcome);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if primary_button(ui, p, "Continue", true).clicked() {
                                            self.set_step(SetupStep::Terms);
                                        }
                                    });
                                });
                            });
                    });
            }

            egui::CentralPanel::default()
                .frame(Frame::new().fill(p.canvas).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    let total = ui.available_rect_before_wrap();
                    let slide_offset = (1.0 - step_t) * 16.0 * self.step_dir;
                    let animated_rect = total.translate(vec2(slide_offset, 0.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(animated_rect), |ui| {
                        ui.set_clip_rect(total);
                        match self.step {
                            SetupStep::Welcome => self.ui_welcome_fullscreen(ui, p, animated_rect),
                            SetupStep::Themes => self.ui_themes_fullscreen(ui, p, animated_rect),
                            _ => {}
                        }
                    });
                });
        } else {
            // Full-Width Bottom Action Bar extending all the way to the left edge
            egui::TopBottomPanel::bottom("setup_footer")
                .exact_height(footer_h)
                .frame(
                    Frame::new()
                        .fill(p.surface)
                        .inner_margin(Margin::ZERO)
                        .stroke(Stroke::NONE),
                )
                .show(ctx, |ui| {
                    let footer_rect = ui.max_rect();
                    ui.painter().line_segment(
                        [
                            pos2(footer_rect.left(), footer_rect.top()),
                            pos2(footer_rect.right(), footer_rect.top()),
                        ],
                        Stroke::new(1.0_f32, p.border),
                    );
                    Frame::new()
                        .inner_margin(Margin::symmetric(28, 14))
                        .show(ui, |ui| match self.step {
                            SetupStep::Terms => {
                                ui.horizontal(|ui| {
                                    if secondary_button(ui, p, "Back").clicked() {
                                        self.set_step(SetupStep::Themes);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if primary_button(ui, p, "Continue", can_continue_terms)
                                            .clicked()
                                        {
                                            self.set_step(SetupStep::Components);
                                        }
                                    });
                                });
                            }
                            SetupStep::Components => {
                                ui.horizontal(|ui| {
                                    if secondary_button(ui, p, "Back").clicked() {
                                        self.set_step(SetupStep::Terms);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if primary_button(ui, p, "Finish", true).clicked() {
                                            self.trigger_finish();
                                        }
                                    });
                                });
                            }
                            _ => {}
                        });
                });

            // Left Mica Sidebar
            egui::SidePanel::left("setup_rail")
                .exact_width(236.0)
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(p.mica)
                        .inner_margin(Margin::ZERO)
                        .stroke(Stroke::NONE),
                )
                .show(ctx, |ui| {
                    let rail_total = ui.available_rect_before_wrap();

                    ui.scope_builder(egui::UiBuilder::new().max_rect(rail_total), |ui| {
                        Frame::new()
                            .inner_margin(Margin::symmetric(16, 20))
                            .show(ui, |ui| {
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("DeviceExtend")
                                                .size(18.0)
                                                .strong()
                                                .color(p.text_primary),
                                        );
                                        ui.label(
                                            RichText::new("First-time setup")
                                                .size(12.0)
                                                .color(p.text_muted),
                                        );
                                    });
                                });

                                ui.add_space(12.0);
                                let (sep_rect, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 1.0),
                                    Sense::hover(),
                                );
                                ui.painter().line_segment(
                                    [
                                        pos2(sep_rect.left(), sep_rect.center().y),
                                        pos2(sep_rect.right(), sep_rect.center().y),
                                    ],
                                    Stroke::new(1.0_f32, p.border),
                                );
                                ui.add_space(12.0);

                                // Step navigation rail with smooth Fluent transitions
                                for (index, target, label, enabled, done) in [
                                    (0_u8, SetupStep::Terms, "1. Terms & License", true, can_continue_terms),
                                    (1_u8, SetupStep::Components, "2. Components", can_continue_terms, false),
                                ] {
                                    let active = self.step == target;
                                    let (row_rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 36.0),
                                        if enabled { Sense::click() } else { Sense::hover() },
                                    );
                                    let active_t = ctx.animate_bool_with_time(
                                        egui::Id::new(("nav_active", index)),
                                        active,
                                        0.18,
                                    );
                                    let hover_t = ctx.animate_bool_with_time(
                                        egui::Id::new(("nav_hover", index)),
                                        !active && enabled && resp.hovered(),
                                        0.15,
                                    );
                                    let done_t = ctx.animate_bool_with_time(
                                        egui::Id::new(("nav_done", index)),
                                        done,
                                        0.18,
                                    );
                                    if enabled && resp.hovered() {
                                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                                    }

                                    let base_fill = lerp_color(p.mica, p.hover, hover_t);
                                    let card_fill = lerp_color(base_fill, p.surface, active_t);
                                    let card_border =
                                        with_alpha(p.border, (active_t * 255.0).round() as u8);
                                    if active_t > 0.01 || hover_t > 0.01 {
                                        ui.painter().rect(
                                            row_rect,
                                            CornerRadius::same(7),
                                            card_fill,
                                            Stroke::new(1.0_f32, card_border),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if active_t > 0.01 {
                                        let bar_h = 4.0 + 12.0 * active_t;
                                        let bar = Rect::from_min_size(
                                            pos2(row_rect.left(), row_rect.center().y - bar_h * 0.5),
                                            vec2(3.0, bar_h),
                                        );
                                        let bar_col =
                                            with_alpha(p.accent, (active_t * 255.0).round() as u8);
                                        ui.painter().rect_filled(
                                            bar,
                                            CornerRadius {
                                                nw: 0,
                                                sw: 0,
                                                ne: 2,
                                                se: 2,
                                            },
                                            bar_col,
                                        );
                                    }

                                    let icon_col = if !enabled {
                                        p.text_muted
                                    } else {
                                        let inactive_col = lerp_color(p.text_muted, p.text_primary, hover_t * 0.75);
                                        lerp_color(inactive_col, p.accent, active_t)
                                    };
                                    let icon_center =
                                        pos2(row_rect.left() + 18.0, row_rect.center().y);
                                    let icon_tex = if index == 0 {
                                        &self.icons.doc
                                    } else {
                                        &self.icons.layers
                                    };
                                    draw_icon_tex(ui.painter(), icon_tex, icon_center, 16.0, icon_col);

                                    let text_col = if !enabled {
                                        p.text_muted
                                    } else {
                                        lerp_color(
                                            p.text_secondary,
                                            p.text_primary,
                                            (active_t + hover_t * 0.85).min(1.0),
                                        )
                                    };
                                    ui.painter().text(
                                        pos2(row_rect.left() + 33.0, row_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(13.0),
                                        text_col,
                                    );
                                    if done_t > 0.02 {
                                        let cx = row_rect.right() - 14.0;
                                        let cy = row_rect.center().y;
                                        let check_col =
                                            with_alpha(p.success, (done_t * 255.0).round() as u8);
                                        let leg1 = (done_t / 0.45).clamp(0.0, 1.0);
                                        let leg2 = ((done_t - 0.45) / 0.55).clamp(0.0, 1.0);
                                        let p0 = pos2(cx - 3.5, cy + 0.5);
                                        let p1 = pos2(cx - 0.5, cy + 3.5);
                                        let p2 = pos2(cx + 4.5, cy - 3.0);
                                        if leg1 > 0.0 {
                                            ui.painter().line_segment(
                                                [p0, p0 + (p1 - p0) * leg1],
                                                Stroke::new(1.7_f32, check_col),
                                            );
                                        }
                                        if leg2 > 0.0 {
                                            ui.painter().line_segment(
                                                [p1, p1 + (p2 - p1) * leg2],
                                                Stroke::new(1.7_f32, check_col),
                                            );
                                        }
                                    }
                                    if enabled && resp.clicked() {
                                        self.set_step(target);
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                    });
                });

            // Main Full-Window Setup Area
            egui::CentralPanel::default()
                .frame(Frame::new().fill(p.canvas).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    let total = ui.available_rect_before_wrap();
                    // Left border separator
                    ui.painter().line_segment(
                        [pos2(total.left(), total.top()), pos2(total.left(), total.bottom())],
                        Stroke::new(1.0_f32, p.border),
                    );
                    let body_rect = Rect::from_min_max(
                        pos2(total.left() + 1.0, total.top()),
                        pos2(total.right(), total.bottom()),
                    );

                    let slide_offset = (1.0 - step_t) * 14.0 * self.step_dir;
                    let animated_body_rect = body_rect.translate(vec2(slide_offset, 0.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(animated_body_rect), |ui| {
                        ui.set_clip_rect(body_rect);
                        Frame::new()
                            .fill(p.canvas)
                            .inner_margin(Margin::symmetric(32, 26))
                            .show(ui, |ui| match self.step {
                                SetupStep::Terms => self.ui_terms_step(ui, p, doc_t),
                                SetupStep::Components => self.ui_components_step(ui, p),
                                _ => {}
                            });
                    });
                });
        }

        // Smooth Finish fade-out veil before closing window
        if fade_out_progress > 0.0 {
            let alpha = (fade_out_progress * 255.0).round() as u8;
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("setup_fade_out"),
            ))
            .rect_filled(ctx.screen_rect(), CornerRadius::ZERO, with_alpha(p.canvas, alpha));
        }
    }
}

impl SetupWizardApp {
    fn ui_welcome_fullscreen(&mut self, ui: &mut Ui, p: Palette, content_rect: Rect) {
        let resolved_dark = self.last_resolved_dark;
        let mut elapsed = 10.0_f32;
        if let Some(start) = self.welcome_anim_at {
            elapsed = start.elapsed().as_secs_f32();
            if elapsed >= 4.64 {
                self.welcome_anim_at = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        }

        // Phase 1 (0.00s..3.28s): Monitor up -> Phone up -> 2.0s hold -> smooth 0.50s fade out
        // Followed by a 0.14s calm gap (3.28s..3.42s) before Welcome fades in
        if elapsed < 3.42 {
            if elapsed < 3.28 {
                let fade_out = if elapsed < 2.78 {
                    1.0
                } else {
                    1.0 - smoothstep(((elapsed - 2.78) / 0.50).clamp(0.0, 1.0))
                };
                let mon_t = ease_out_cubic(((elapsed - 0.06) / 0.48).clamp(0.0, 1.0));
                let phone_t = ease_out_cubic(((elapsed - 0.32) / 0.46).clamp(0.0, 1.0));
                let scale = 1.0 - (1.0 - fade_out) * 0.025;
                let icon_size = 156.0 * scale;
                let icon_rect =
                    Rect::from_center_size(content_rect.center(), vec2(icon_size, icon_size));
                draw_welcome_app_icon(
                    ui.painter(),
                    icon_rect,
                    resolved_dark,
                    mon_t * fade_out,
                    (1.0 - mon_t) * 15.0,
                    phone_t * fade_out,
                    (1.0 - phone_t) * 14.0,
                );
            }
            return;
        }

        // Phase 2 (3.42s..4.64s, total 1.22s <= 1.5s): Smooth gentle alpha reveal (zero flash)
        let t2 = if self.welcome_anim_at.is_some() {
            (elapsed - 3.42).max(0.0)
        } else {
            10.0
        };
        let title_pos_t = ease_out_cubic((t2 / 0.56).clamp(0.0, 1.0));
        let title_a = smoothstep((t2 / 0.56).clamp(0.0, 1.0));
        let card_pos_t = ease_out_cubic(((t2 - 0.06) / 0.56).clamp(0.0, 1.0));
        let card_a = smoothstep(((t2 - 0.06) / 0.56).clamp(0.0, 1.0));
        let row_pos_t = [
            ease_out_cubic(((t2 - 0.09) / 0.48).clamp(0.0, 1.0)),
            ease_out_cubic(((t2 - 0.17) / 0.48).clamp(0.0, 1.0)),
            ease_out_cubic(((t2 - 0.25) / 0.48).clamp(0.0, 1.0)),
        ];
        let row_a = [
            smoothstep(((t2 - 0.09) / 0.48).clamp(0.0, 1.0)),
            smoothstep(((t2 - 0.17) / 0.48).clamp(0.0, 1.0)),
            smoothstep(((t2 - 0.25) / 0.48).clamp(0.0, 1.0)),
        ];
        let btn_pos_t = ease_out_cubic(((t2 - 0.72) / 0.50).clamp(0.0, 1.0));
        let btn_a = smoothstep(((t2 - 0.72) / 0.50).clamp(0.0, 1.0));

        let block_w = 600.0_f32.min((content_rect.width() - 48.0).max(320.0));
        let est_h = 356.0_f32;
        let top_pad = ((content_rect.height() - est_h) * 0.5).max(20.0);
        let left_pad = ((content_rect.width() - block_w) * 0.5).max(20.0);
        let target_rect = Rect::from_min_size(
            pos2(content_rect.left() + left_pad, content_rect.top() + top_pad),
            vec2(block_w, (content_rect.height() - top_pad).max(120.0)),
        );

        let title_y_off = (1.0 - title_pos_t) * 8.0;
        let card_y_off = (1.0 - card_pos_t) * 8.0;
        let btn_y_off = (1.0 - btn_pos_t) * 8.0;

        ui.scope_builder(egui::UiBuilder::new().max_rect(target_rect), |ui| {
            if title_a > 0.015 {
                ui.add_space(title_y_off);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Welcome to DeviceExtend")
                            .size(25.0)
                            .strong()
                            .color(fade_color(p.text_primary, title_a)),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Extend your Windows desktop to phones or tablets with low-latency streaming.")
                            .size(13.5)
                            .color(fade_color(p.text_secondary, title_a)),
                    );
                });
            } else {
                ui.add_space(56.0);
            }

            ui.add_space((22.0 - title_y_off + card_y_off).max(0.0));

            if card_a > 0.015 {
                Frame::new()
                    .fill(fade_color(p.surface, card_a))
                    .stroke(Stroke::new(1.0_f32, fade_color(p.border, card_a)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.set_width(block_w);
                        let items = [
                            (
                                &self.icons.devices,
                                "Cross-platform wireless display",
                                "Stream your desktop screen to phones and tablets over the same Wi-Fi",
                            ),
                            (
                                &self.icons.zap,
                                "Hardware-accelerated streaming",
                                "Use FFmpeg (H.264) for smoother video and better performance across devices.",
                            ),
                            (
                                &self.icons.shield,
                                "Quick one-time setup",
                                "Review agreements and select optional components to get started.",
                            ),
                        ];

                        for (idx, (icon_tex, title, desc)) in items.iter().enumerate() {
                            let ra = row_a[idx];
                            let rpt = row_pos_t[idx];
                            if idx > 0 {
                                let (sep_rect, _) =
                                    ui.allocate_exact_size(vec2(block_w, 1.0), Sense::hover());
                                ui.painter().line_segment(
                                    [
                                        pos2(sep_rect.left(), sep_rect.center().y),
                                        pos2(sep_rect.right(), sep_rect.center().y),
                                    ],
                                    Stroke::new(1.0_f32, fade_color(p.border, card_a)),
                                );
                            }

                            Frame::new()
                                .inner_margin(Margin::symmetric(18, 15))
                                .show(ui, |ui| {
                                    ui.set_width((block_w - 36.0).max(260.0));
                                    ui.horizontal(|ui| {
                                        let (badge_rect, _) =
                                            ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                                        if ra > 0.015 {
                                            let row_off = (1.0 - rpt) * 6.0;
                                            let moved_badge = badge_rect.translate(vec2(0.0, row_off));
                                            ui.painter().rect(
                                                moved_badge,
                                                CornerRadius::same(6),
                                                fade_color(p.subtle, ra),
                                                Stroke::new(1.0_f32, fade_color(p.border, ra)),
                                                StrokeKind::Inside,
                                            );
                                            draw_icon_tex(
                                                ui.painter(),
                                                icon_tex,
                                                moved_badge.center(),
                                                16.0,
                                                fade_color(p.accent, ra),
                                            );
                                            ui.add_space(12.0);
                                            ui.vertical(|ui| {
                                                ui.add_space(row_off);
                                                ui.label(
                                                    RichText::new(*title)
                                                        .size(14.0)
                                                        .strong()
                                                        .color(fade_color(p.text_primary, ra)),
                                                );
                                                ui.add_space(2.0);
                                                ui.label(
                                                    RichText::new(*desc)
                                                        .size(12.5)
                                                        .color(fade_color(p.text_secondary, ra)),
                                                );
                                            });
                                        }
                                    });
                                });
                        }
                    });
            }

            ui.add_space((22.0 - card_y_off + btn_y_off).max(0.0));
            if btn_a > 0.025 {
                ui.vertical_centered(|ui| {
                    let (btn_rect, resp) =
                        ui.allocate_exact_size(vec2(132.0, 36.0), Sense::click());
                    let hover_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new("welcome_start_hover"),
                        resp.hovered(),
                        0.15,
                    );
                    let press_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new("welcome_start_press"),
                        resp.is_pointer_button_down_on(),
                        0.09,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let fill = fade_color(lerp_color(p.accent, p.accent_hover, hover_t), btn_a);
                    let draw_rect = btn_rect.shrink(press_t * 0.6);
                    ui.painter().rect_filled(draw_rect, CornerRadius::same(6), fill);
                    ui.painter().text(
                        draw_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Get started",
                        FontId::proportional(13.5),
                        fade_color(p.accent_text, btn_a),
                    );
                    if resp.clicked() && btn_a > 0.25 {
                        self.set_step(SetupStep::Themes);
                    }
                });
            }
        });
    }

    fn ui_themes_fullscreen(&mut self, ui: &mut Ui, p: Palette, content_rect: Rect) {
        let block_w = 640.0_f32.min((content_rect.width() - 48.0).max(460.0));
        let gap = 14.0_f32;
        let card_w = (block_w - gap * 2.0) / 3.0;
        let preview_w = card_w - 20.0;
        let preview_h = (preview_w * 0.625).round();
        let card_h = 10.0 + preview_h + 12.0 + 38.0 + 10.0;
        let est_h = 56.0 + 22.0 + card_h;
        let top_pad = ((content_rect.height() - est_h) * 0.5).max(20.0);
        let left_pad = ((content_rect.width() - block_w) * 0.5).max(20.0);
        let target_rect = Rect::from_min_size(
            pos2(content_rect.left() + left_pad, content_rect.top() + top_pad),
            vec2(block_w, (content_rect.height() - top_pad).max(120.0)),
        );

        let sys_desc = if resolve_system_dark(ui.ctx()) {
            "Matches OS (Dark)"
        } else {
            "Matches OS (Light)"
        };

        ui.scope_builder(egui::UiBuilder::new().max_rect(target_rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Select Themes")
                        .size(25.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Choose the appearance mode for DeviceExtend.")
                        .size(13.5)
                        .color(p.text_secondary),
                );
            });

            ui.add_space(22.0);

            let options = [
                (ThemeMode::System, "System", Some("Default"), sys_desc),
                (ThemeMode::Light, "Light", None, "Bright & clean surfaces"),
                (ThemeMode::Dark, "Dark", None, "Low-glare dark surfaces"),
            ];

            ui.horizontal(|ui| {
                for (idx, (mode, title, badge, desc)) in options.iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(gap);
                    }
                    let selected = self.theme_mode == *mode;
                    let (card_rect, resp) =
                        ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
                    let hover_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new(("theme_card_hover", idx)),
                        !selected && resp.hovered(),
                        0.15,
                    );
                    let selected_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new(("theme_card_sel", idx)),
                        selected,
                        0.16,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    let idle_fill = lerp_color(p.surface, p.subtle, hover_t);
                    let active_fill = lerp_color(p.surface, p.accent, 0.085);
                    let card_fill = lerp_color(idle_fill, active_fill, selected_t);
                    let idle_border = lerp_color(p.border, p.border_strong, hover_t);
                    let card_border = lerp_color(idle_border, p.accent, selected_t);
                    let card_stroke = Stroke::new(1.0_f32 + 0.5_f32 * selected_t, card_border);
                    ui.painter().rect(
                        card_rect,
                        CornerRadius::same(10),
                        card_fill,
                        card_stroke,
                        StrokeKind::Inside,
                    );

                    let preview_rect = Rect::from_min_size(
                        pos2(card_rect.left() + 10.0, card_rect.top() + 10.0),
                        vec2(preview_w, preview_h),
                    );
                    match mode {
                        ThemeMode::Light => {
                            draw_dashboard_mini(ui.painter(), preview_rect, false);
                        }
                        ThemeMode::Dark => {
                            draw_dashboard_mini(ui.painter(), preview_rect, true);
                        }
                        ThemeMode::System => {
                            let left_half = Rect::from_min_max(
                                preview_rect.min,
                                pos2(preview_rect.center().x, preview_rect.bottom()),
                            );
                            let right_half = Rect::from_min_max(
                                pos2(preview_rect.center().x, preview_rect.top()),
                                preview_rect.max,
                            );
                            let left_painter = ui.painter().with_clip_rect(left_half);
                            draw_dashboard_mini(&left_painter, preview_rect, false);
                            let right_painter = ui.painter().with_clip_rect(right_half);
                            draw_dashboard_mini(&right_painter, preview_rect, true);
                            ui.painter().line_segment(
                                [
                                    pos2(preview_rect.center().x, preview_rect.top()),
                                    pos2(preview_rect.center().x, preview_rect.bottom()),
                                ],
                                Stroke::new(1.0_f32, p.border_strong),
                            );
                        }
                    }
                    ui.painter().rect_stroke(
                        preview_rect,
                        CornerRadius::same(6),
                        Stroke::new(
                            1.0_f32,
                            lerp_color(p.border_strong, p.accent, selected_t),
                        ),
                        StrokeKind::Inside,
                    );

                    let meta_top = preview_rect.bottom() + 12.0;
                    let text_left = card_rect.left() + 12.0;
                    let title_y = meta_top + 8.0;
                    let title_galley = ui.painter().layout_no_wrap(
                        (*title).to_owned(),
                        FontId::proportional(13.5),
                        p.text_primary,
                    );
                    let title_w = title_galley.size().x;
                    ui.painter().text(
                        pos2(text_left, title_y),
                        egui::Align2::LEFT_CENTER,
                        *title,
                        FontId::proportional(13.5),
                        p.text_primary,
                    );
                    if let Some(tag) = badge {
                        let tag_rect = Rect::from_min_size(
                            pos2(text_left + title_w + 6.0, title_y - 8.5),
                            vec2(46.0, 17.0),
                        );
                        ui.painter().rect(
                            tag_rect,
                            CornerRadius::same(4),
                            p.subtle,
                            Stroke::new(1.0_f32, p.border),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            tag_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            *tag,
                            FontId::proportional(10.5),
                            p.text_secondary,
                        );
                    }
                    ui.painter().text(
                        pos2(text_left, meta_top + 27.0),
                        egui::Align2::LEFT_CENTER,
                        *desc,
                        FontId::proportional(11.8),
                        p.text_secondary,
                    );

                    let radio_center = pos2(card_rect.right() - 19.0, title_y);
                    let radio_fill = lerp_color(p.input, p.accent, selected_t);
                    let radio_border = lerp_color(
                        lerp_color(p.border_strong, p.text_muted, hover_t),
                        p.accent,
                        selected_t,
                    );
                    ui.painter().circle(
                        radio_center,
                        7.5,
                        radio_fill,
                        Stroke::new(1.2_f32, radio_border),
                    );
                    if selected_t > 0.02 {
                        ui.painter().circle_filled(
                            radio_center,
                            3.0 * selected_t,
                            fade_color(p.accent_text, selected_t),
                        );
                    }

                    if resp.clicked() {
                        self.set_theme_mode(ui.ctx(), *mode);
                    }
                }
            });
        });
    }

    fn ui_terms_step(&mut self, ui: &mut Ui, p: Palette, doc_t: f32) {
        ui.label(
            RichText::new("Terms of Use & License")
                .size(20.0)
                .strong()
                .color(p.text_primary),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Review and accept both agreements before setting up DeviceExtend.")
                .size(13.0)
                .color(p.text_secondary),
        );
        ui.add_space(16.0);

        // Equal-width segmented tab bar with sliding pill indicator
        Frame::new()
            .fill(p.subtle)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                let tab_w = 132.0;
                let tab_h = 28.0;
                let gap = 4.0;
                let (bar_rect, _) =
                    ui.allocate_exact_size(vec2(tab_w * 2.0 + gap, tab_h), Sense::hover());
                let slide_t = ui.ctx().animate_bool_with_time(
                    egui::Id::new("doc_tab_slide"),
                    self.doc_tab == DocTab::GplV3,
                    0.18,
                );
                let pill_rect = Rect::from_min_size(
                    pos2(bar_rect.left() + slide_t * (tab_w + gap), bar_rect.top()),
                    vec2(tab_w, tab_h),
                );
                ui.painter().rect_filled(pill_rect, CornerRadius::same(5), p.surface);

                for (idx, tab, label, accepted) in [
                    (0_usize, DocTab::TermsOfUse, "Terms of Use", self.selection.accepted_terms_of_use),
                    (1_usize, DocTab::GplV3, "GNU GPL v3.0", self.selection.accepted_gpl_v3),
                ] {
                    let tab_rect = Rect::from_min_size(
                        pos2(bar_rect.left() + (idx as f32) * (tab_w + gap), bar_rect.top()),
                        vec2(tab_w, tab_h),
                    );
                    let resp = ui.interact(
                        tab_rect,
                        ui.id().with(("doc_tab", idx)),
                        Sense::click(),
                    );
                    let active_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new(("doc_tab_text", idx)),
                        self.doc_tab == tab,
                        0.15,
                    );
                    let hover_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new(("doc_tab_hover", idx)),
                        self.doc_tab != tab && resp.hovered(),
                        0.14,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let check_t = ui.ctx().animate_bool_with_time(
                        egui::Id::new(("doc_tab_done", idx)),
                        accepted,
                        0.16,
                    );
                    let txt_col = lerp_color(p.text_muted, p.text_primary, active_t.max(hover_t * 0.85));
                    let text_pos = pos2(
                        tab_rect.center().x - check_t * 7.0,
                        tab_rect.center().y,
                    );
                    ui.painter().text(
                        text_pos,
                        egui::Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(12.5),
                        txt_col,
                    );
                    if check_t > 0.02 {
                        let cx = tab_rect.right() - 16.0;
                        let cy = tab_rect.center().y;
                        let col = with_alpha(p.success, (check_t * 255.0).round() as u8);
                        let leg1 = (check_t / 0.45).clamp(0.0, 1.0);
                        let leg2 = ((check_t - 0.45) / 0.55).clamp(0.0, 1.0);
                        let p0 = pos2(cx - 3.0, cy + 0.5);
                        let p1 = pos2(cx - 0.5, cy + 3.0);
                        let p2 = pos2(cx + 4.0, cy - 2.5);
                        if leg1 > 0.0 {
                            ui.painter().line_segment(
                                [p0, p0 + (p1 - p0) * leg1],
                                Stroke::new(1.6_f32, col),
                            );
                        }
                        if leg2 > 0.0 {
                            ui.painter().line_segment(
                                [p1, p1 + (p2 - p1) * leg2],
                                Stroke::new(1.6_f32, col),
                            );
                        }
                    }
                    if resp.clicked() {
                        self.set_doc_tab(tab);
                    }
                }
            });

        ui.add_space(12.0);

        let doc_box_height = (ui.available_height() - 140.0).max(140.0);

        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(vec2(ui.available_width(), doc_box_height));
                let slot = match self.doc_tab {
                    DocTab::TermsOfUse => self.terms_doc.clone(),
                    DocTab::GplV3 => self.license_doc.clone(),
                };
                let state = slot.lock().map(|g| g.clone()).unwrap_or(DocLoad::Loading);
                let (url, cache_name, markdown) = match self.doc_tab {
                    DocTab::TermsOfUse => (TERMS_URL, "Terms_of_Use.md", true),
                    DocTab::GplV3 => (LICENSE_URL, "LICENSE.txt", false),
                };
                let mut retry = false;
                let text: &str = match &state {
                    DocLoad::Ready { text, .. } => text.as_str(),
                    _ => "",
                };
                let scroll_id = match self.doc_tab {
                    DocTab::TermsOfUse => "terms_scroll",
                    DocTab::GplV3 => "gpl_scroll",
                };
                let content_alpha = (doc_t * 255.0).round() as u8;
                ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .max_height(doc_box_height)
                    .min_scrolled_height(doc_box_height)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let inner_h = (doc_box_height - 2.0).max(100.0);
                        ui.set_min_height(inner_h);
                        if let DocLoad::Failed(e) = &state {
                            ui.label(RichText::new("Could not load this document. Check your internet connection.").size(12.5).color(p.warning));
                            ui.label(RichText::new(e.as_str()).size(11.0).color(p.text_muted));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if secondary_button(ui, p, "Retry").clicked() {
                                    retry = true;
                                }
                                ui.add_space(6.0);
                                ui.hyperlink_to(RichText::new("Open in browser").size(12.5), url);
                            });
                        } else if text.is_empty() {
                            let (empty_rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), inner_h),
                                Sense::hover(),
                            );
                            let time = ui.ctx().input(|i| i.time);
                            draw_windows_spinner(
                                ui.painter(),
                                empty_rect.center(),
                                13.0,
                                with_alpha(p.accent, content_alpha),
                                with_alpha(p.border, ((content_alpha as f32) * 0.55).round() as u8),
                                time,
                            );
                            ui.ctx().request_repaint_after(Duration::from_millis(16));
                        } else {
                            let txt_col = with_alpha(p.text_secondary, content_alpha);
                            let rich = if self.doc_tab == DocTab::GplV3 {
                                RichText::new(text).size(12.2).monospace().color(txt_col)
                            } else {
                                RichText::new(text).size(12.5).color(txt_col)
                            };
                            if let DocLoad::Ready { offline_copy: true, .. } = &state {
                                ui.label(RichText::new("Showing a saved copy (no internet connection).").size(11.5).color(p.text_muted));
                                ui.add_space(6.0);
                            }
                            ui.label(rich);
                        }
                        if retry {
                            spawn_fetch(slot.clone(), url, cache_name, markdown, ui.ctx().clone());
                        }
                    });
            });

        ui.add_space(14.0);

        // chỉ cho đồng ý khi đã đọc được văn bản (đã tải xong)
        let ready = |slot: &DocSlot| slot.lock().map(|g| matches!(*g, DocLoad::Ready { .. })).unwrap_or(false);
        let (terms_ok, license_ok) = (ready(&self.terms_doc), ready(&self.license_doc));
        if !terms_ok {
            self.selection.accepted_terms_of_use = false;
        }
        if !license_ok {
            self.selection.accepted_gpl_v3 = false;
        }

        ui.add_enabled_ui(terms_ok, |ui| {
            checkbox_row(ui, p, "cb_terms", &mut self.selection.accepted_terms_of_use, "I agree to the DeviceExtend Terms of Use");
        });

        ui.add_space(6.0);

        ui.add_enabled_ui(license_ok, |ui| {
            checkbox_row(ui, p, "cb_gpl", &mut self.selection.accepted_gpl_v3, "I agree to the GNU General Public License v3.0");
        });

        ui.add_space(8.0);
        let (sep_rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
        ui.painter().line_segment(
            [
                pos2(sep_rect.left(), sep_rect.center().y),
                pos2(sep_rect.right(), sep_rect.center().y),
            ],
            Stroke::new(2.0_f32, p.border_strong),
        );
        ui.add_space(8.0);

        let mut accept_all =
            self.selection.accepted_terms_of_use && self.selection.accepted_gpl_v3;
        let prev_all = accept_all;
        ui.add_enabled_ui(terms_ok && license_ok, |ui| {
            checkbox_row(ui, p, "cb_all", &mut accept_all, "I agree to all");
        });
        if accept_all != prev_all {
            self.selection.accepted_terms_of_use = accept_all;
            self.selection.accepted_gpl_v3 = accept_all;
        }
    }

    fn ui_components_step(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(
            RichText::new("Optional Components")
                .size(20.0)
                .strong()
                .color(p.text_primary),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Select the components you want DeviceExtend to set up on this computer.")
                .size(13.0)
                .color(p.text_secondary),
        );
        ui.add_space(18.0);

        let warn_t = ui.ctx().animate_bool_with_time(
            egui::Id::new("ffmpeg_warn_t"),
            !self.selection.install_ffmpeg_5_1,
            0.18,
        );

        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::ZERO)
            .show(ui, |ui| {
                // Row 1: Install FFmpeg v5.1
                let ffmpeg_row_id = ui.id().with("comp_ffmpeg_row");
                let ffmpeg_hovered = ui
                    .ctx()
                    .read_response(ffmpeg_row_id)
                    .map(|r| r.hovered())
                    .unwrap_or(false);
                let ffmpeg_hover_t = ui.ctx().animate_bool_with_time(
                    egui::Id::new("comp_ffmpeg_hover_t"),
                    ffmpeg_hovered,
                    0.15,
                );
                let ffmpeg_bg_idx = ui.painter().add(egui::Shape::Noop);
                let mut cb_ffmpeg_clicked = false;
                let ffmpeg_frame = Frame::new()
                    .inner_margin(Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            cb_ffmpeg_clicked = checkbox_only(
                                ui,
                                p,
                                "cb_ffmpeg",
                                &mut self.selection.install_ffmpeg_5_1,
                                ffmpeg_hovered,
                            );
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Install FFmpeg v5.1")
                                            .size(14.0)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new("_")
                                                .size(12.5)
                                                .monospace()
                                                .color(p.text_muted),
                                        );
                                    });
                                });
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(
                                        "Use H.264 streaming for better performance.",
                                    )
                                    .size(12.5)
                                    .color(p.text_secondary),
                                );
                                if warn_t > 0.01 {
                                    ui.add_space(4.0 * warn_t);
                                    let warn_col = with_alpha(p.warning, (warn_t * 255.0).round() as u8);
                                    ui.label(
                                        RichText::new(
                                            "Disabling this option may reduce streaming performance.",
                                        )
                                        .size(12.0)
                                        .color(warn_col),
                                    );
                                }
                            });
                        });
                    });
                let ffmpeg_rect = ffmpeg_frame.response.rect;
                if ffmpeg_hover_t > 0.005 {
                    ui.painter().set(
                        ffmpeg_bg_idx,
                        egui::epaint::RectShape::filled(
                            ffmpeg_rect.shrink2(vec2(1.0, 1.0)),
                            CornerRadius {
                                nw: 7,
                                ne: 7,
                                sw: 0,
                                se: 0,
                            },
                            lerp_color(p.surface, p.subtle, ffmpeg_hover_t),
                        ),
                    );
                }
                let ffmpeg_resp = ui.interact(ffmpeg_rect, ffmpeg_row_id, Sense::click());
                if ffmpeg_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if ffmpeg_resp.clicked() && !cb_ffmpeg_clicked {
                    self.selection.install_ffmpeg_5_1 = !self.selection.install_ffmpeg_5_1;
                }

                let (sep_rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        pos2(sep_rect.left(), sep_rect.center().y),
                        pos2(sep_rect.right(), sep_rect.center().y),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );

                // Row 2: Add Virtual Display
                let idd_row_id = ui.id().with("comp_idd_row");
                let idd_hovered = ui
                    .ctx()
                    .read_response(idd_row_id)
                    .map(|r| r.hovered())
                    .unwrap_or(false);
                let idd_hover_t = ui.ctx().animate_bool_with_time(
                    egui::Id::new("comp_idd_hover_t"),
                    idd_hovered,
                    0.15,
                );
                let idd_bg_idx = ui.painter().add(egui::Shape::Noop);
                let mut cb_idd_clicked = false;
                let idd_frame = Frame::new()
                    .inner_margin(Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            cb_idd_clicked = checkbox_only(
                                ui,
                                p,
                                "cb_idd",
                                &mut self.selection.install_virtual_display,
                                idd_hovered,
                            );
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Add Virtual Display")
                                            .size(14.0)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new("_")
                                                .size(12.5)
                                                .monospace()
                                                .color(p.text_muted),
                                        );
                                    });
                                });
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(
                                        "Install the virtual display driver to create additional screens. If skipped, DeviceExtend will use your existing display.",
                                    )
                                    .size(12.5)
                                    .color(p.text_secondary),
                                );
                            });
                        });
                    });
                let idd_rect = idd_frame.response.rect;
                if idd_hover_t > 0.005 {
                    ui.painter().set(
                        idd_bg_idx,
                        egui::epaint::RectShape::filled(
                            idd_rect.shrink2(vec2(1.0, 1.0)),
                            CornerRadius {
                                nw: 0,
                                ne: 0,
                                sw: 7,
                                se: 7,
                            },
                            lerp_color(p.surface, p.subtle, idd_hover_t),
                        ),
                    );
                }
                let idd_resp = ui.interact(idd_rect, idd_row_id, Sense::click());
                if idd_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if idd_resp.clicked() && !cb_idd_clicked {
                    self.selection.install_virtual_display = !self.selection.install_virtual_display;
                }
            });

        ui.add_space(12.0);
        ui.label(
            RichText::new(
                "You can adjust these options anytime later in Settings. Clicking Finish will apply your choices and open DeviceExtend.",
            )
            .size(12.5)
            .color(p.text_muted),
        );
    }
}

fn draw_checkbox_visual(
    ui: &Ui,
    rect: Rect,
    p: Palette,
    id_salt: &str,
    checked: bool,
    hovered: bool,
) {
    let checked_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("cb_checked_t", id_salt)),
        checked,
        0.14,
    );
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("cb_hover_t", id_salt)),
        !checked && hovered,
        0.14,
    );
    let fill = lerp_color(p.input, p.accent, checked_t);
    let idle_border = lerp_color(p.border_strong, p.text_muted, hover_t * 0.7);
    let border = lerp_color(idle_border, p.accent, checked_t);
    ui.painter().rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    if checked_t > 0.02 {
        let c = rect.center();
        let pts = [
            pos2(c.x - 4.0, c.y + 0.5),
            pos2(c.x - 1.0, c.y + 3.5),
            pos2(c.x + 4.5, c.y - 3.0),
        ];
        let chk_col = fade_color(p.accent_text, checked_t);
        ui.painter().line_segment([pts[0], pts[1]], Stroke::new(1.8_f32, chk_col));
        ui.painter().line_segment([pts[1], pts[2]], Stroke::new(1.8_f32, chk_col));
    }
}

fn checkbox_only(
    ui: &mut Ui,
    p: Palette,
    id_salt: &str,
    checked: &mut bool,
    extra_hovered: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let clicked = resp.clicked();
    if clicked {
        *checked = !*checked;
    }
    draw_checkbox_visual(ui, rect, p, id_salt, *checked, resp.hovered() || extra_hovered);
    clicked
}

fn checkbox_row(ui: &mut Ui, p: Palette, id_salt: &str, checked: &mut bool, text: &str) {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(13.0),
        p.text_primary,
    );
    let total_w = 17.0 + 8.0 + galley.size().x + 4.0;
    let total_h = 22.0_f32.max(galley.size().y);
    let (row_rect, resp) = ui.allocate_exact_size(vec2(total_w, total_h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *checked = !*checked;
    }
    let box_rect = Rect::from_min_size(
        pos2(row_rect.left(), row_rect.center().y - 8.5),
        vec2(17.0, 17.0),
    );
    draw_checkbox_visual(ui, box_rect, p, id_salt, *checked, resp.hovered());
    ui.painter().text(
        pos2(box_rect.right() + 8.0, row_rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.0),
        p.text_primary,
    );
}

fn primary_button(ui: &mut Ui, p: Palette, text: &str, enabled: bool) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(13.0), p.accent_text);
    let w = (galley.size().x + 32.0).max(96.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), sense);
    let enabled_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("pbtn_en", text)),
        enabled,
        0.16,
    );
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("pbtn_hover", text)),
        enabled && resp.hovered(),
        0.15,
    );
    let press_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("pbtn_press", text)),
        enabled && resp.is_pointer_button_down_on(),
        0.09,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let active_fill = lerp_color(p.accent, p.accent_hover, hover_t);
    let fill = lerp_color(p.subtle, active_fill, enabled_t);
    let txt_col = lerp_color(p.text_muted, p.accent_text, enabled_t);
    let draw_rect = rect.shrink(press_t * 0.5);
    ui.painter().rect_filled(draw_rect, CornerRadius::same(6), fill);
    ui.painter().text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        txt_col,
    );
    resp
}

fn secondary_button(ui: &mut Ui, p: Palette, text: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(13.0), p.text_primary);
    let w = (galley.size().x + 32.0).max(84.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("sbtn_hover", text)),
        resp.hovered(),
        0.15,
    );
    let press_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("sbtn_press", text)),
        resp.is_pointer_button_down_on(),
        0.09,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = lerp_color(p.surface, p.subtle, hover_t);
    let border = lerp_color(p.border_strong, p.text_muted, hover_t * 0.45);
    let draw_rect = rect.shrink(press_t * 0.5);
    ui.painter().rect(
        draw_rect,
        CornerRadius::same(6),
        fill,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    ui.painter().text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        p.text_primary,
    );
    resp
}

fn draw_icon_tex(
    painter: &egui::Painter,
    tex: &TextureHandle,
    center: egui::Pos2,
    size: f32,
    color: Color32,
) {
    let rect = Rect::from_center_size(center, vec2(size, size));
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(tex.id(), rect, uv, color);
}

fn draw_dashboard_mini(painter: &egui::Painter, rect: Rect, dark: bool) {
    let p = Palette::from_dark(dark);
    painter.rect_filled(rect, CornerRadius::same(6), p.canvas);

    let sidebar_w = (rect.width() * 0.26).round();
    let sidebar_rect = Rect::from_min_size(rect.min, vec2(sidebar_w, rect.height()));
    painter.rect_filled(
        sidebar_rect,
        CornerRadius {
            nw: 6,
            sw: 6,
            ne: 0,
            se: 0,
        },
        p.mica,
    );
    painter.line_segment(
        [
            pos2(sidebar_rect.right(), rect.top()),
            pos2(sidebar_rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.border),
    );

    // Brand bar in sidebar
    painter.rect_filled(
        Rect::from_min_size(pos2(sidebar_rect.left() + 7.0, sidebar_rect.top() + 8.0), vec2(sidebar_w - 16.0, 3.5)),
        CornerRadius::same(2),
        with_alpha(p.text_primary, 215),
    );

    // Active Dashboard pill with left accent bar
    let active_pill = Rect::from_min_size(
        pos2(sidebar_rect.left() + 5.0, sidebar_rect.top() + 18.0),
        vec2(sidebar_w - 10.0, 12.0),
    );
    painter.rect(
        active_pill,
        CornerRadius::same(3),
        p.surface,
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(active_pill.left() + 2.0, active_pill.center().y - 3.0), vec2(1.8, 6.0)),
        CornerRadius::same(1),
        p.accent,
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(active_pill.left() + 5.5, active_pill.center().y - 2.0), vec2(4.0, 4.0)),
        CornerRadius::same(1),
        p.accent,
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(active_pill.left() + 11.5, active_pill.center().y - 1.5), vec2((sidebar_w - 26.0).max(8.0), 3.0)),
        CornerRadius::same(1),
        p.text_primary,
    );

    // 3 inactive sidebar items (Settings, Logs, About)
    for (i, w_ratio) in [0.50_f32, 0.36, 0.44].iter().enumerate() {
        let y = active_pill.bottom() + 6.0 + (i as f32) * 10.0;
        painter.circle_filled(pos2(sidebar_rect.left() + 9.0, y), 1.6, with_alpha(p.text_muted, 165));
        painter.rect_filled(
            Rect::from_min_size(pos2(sidebar_rect.left() + 13.0, y - 1.2), vec2((sidebar_w - 18.0) * *w_ratio, 2.4)),
            CornerRadius::same(1),
            with_alpha(p.text_muted, 165),
        );
    }

    // Bottom rail strip
    let foot_y = sidebar_rect.bottom() - 13.0;
    painter.line_segment(
        [pos2(sidebar_rect.left(), foot_y), pos2(sidebar_rect.right(), foot_y)],
        Stroke::new(1.0_f32, p.border),
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(sidebar_rect.left() + 7.0, foot_y + 5.5), vec2(14.0, 2.4)),
        CornerRadius::same(1),
        with_alpha(p.text_muted, 150),
    );
    painter.rect(
        Rect::from_min_size(pos2(sidebar_rect.right() - 13.0, foot_y + 3.0), vec2(7.0, 7.0)),
        CornerRadius::same(2),
        p.surface,
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );

    // Right panel header
    let main_x = sidebar_rect.right() + 1.0;
    let main_w = (rect.right() - main_x).max(40.0);
    let header_h = (rect.height() * 0.19).round();
    let header_rect = Rect::from_min_size(pos2(main_x, rect.top()), vec2(main_w, header_h));
    painter.rect_filled(
        header_rect,
        CornerRadius {
            nw: 0,
            ne: 6,
            sw: 0,
            se: 0,
        },
        p.surface,
    );
    painter.line_segment(
        [pos2(main_x, header_rect.bottom()), pos2(rect.right(), header_rect.bottom())],
        Stroke::new(1.0_f32, p.border),
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(main_x + 8.0, header_rect.center().y - 2.0), vec2(main_w * 0.26, 3.8)),
        CornerRadius::same(2),
        p.text_primary,
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(main_x + 8.0 + main_w * 0.26 + 5.0, header_rect.center().y - 1.2), vec2(main_w * 0.28, 2.4)),
        CornerRadius::same(1),
        with_alpha(p.text_muted, 145),
    );

    // Card 1: 3-column KPI strip
    let pad = 8.0_f32;
    let card_w = (main_w - pad * 2.0).max(20.0);
    let kpi_h = ((rect.height() - header_h - pad * 2.0 - 6.0) * 0.36).max(22.0);
    let kpi_rect = Rect::from_min_size(pos2(main_x + pad, header_rect.bottom() + pad), vec2(card_w, kpi_h));
    painter.rect(
        kpi_rect,
        CornerRadius::same(4),
        p.surface,
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let col_w = card_w / 3.0;
    for c in 0..3 {
        if c > 0 {
            let x = kpi_rect.left() + col_w * (c as f32);
            painter.line_segment(
                [pos2(x, kpi_rect.top()), pos2(x, kpi_rect.bottom())],
                Stroke::new(1.0_f32, p.border),
            );
        }
        let cx = kpi_rect.left() + col_w * (c as f32) + 6.0;
        let (lw, vw) = match c {
            0 => (0.42_f32, 0.54_f32),
            1 => (0.62_f32, 0.22_f32),
            _ => (0.38_f32, 0.58_f32),
        };
        painter.rect_filled(
            Rect::from_min_size(pos2(cx, kpi_rect.center().y - 5.0), vec2((col_w - 10.0) * lw, 2.0)),
            CornerRadius::same(1),
            with_alpha(p.text_muted, 165),
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(cx, kpi_rect.center().y + 1.0), vec2((col_w - 10.0) * vw, 3.0)),
            CornerRadius::same(1),
            with_alpha(p.text_primary, 215),
        );
    }

    // Card 2: Connected devices card
    let dev_top = kpi_rect.bottom() + 6.0;
    let dev_h = (rect.bottom() - pad - dev_top).max(26.0);
    let dev_rect = Rect::from_min_size(pos2(main_x + pad, dev_top), vec2(card_w, dev_h));
    painter.rect(
        dev_rect,
        CornerRadius::same(4),
        p.surface,
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let dev_hdr_h = (dev_h * 0.34).clamp(11.0, 16.0);
    let dev_hdr_bottom = dev_rect.top() + dev_hdr_h;
    painter.line_segment(
        [pos2(dev_rect.left(), dev_hdr_bottom), pos2(dev_rect.right(), dev_hdr_bottom)],
        Stroke::new(1.0_f32, p.border),
    );
    let dev_hdr_cy = dev_rect.top() + dev_hdr_h * 0.5;
    painter.rect_filled(
        Rect::from_min_size(pos2(dev_rect.left() + 6.0, dev_hdr_cy - 2.2), vec2(4.4, 4.4)),
        CornerRadius::same(1),
        with_alpha(p.text_primary, 190),
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(dev_rect.left() + 13.0, dev_hdr_cy - 1.4), vec2(card_w * 0.40, 2.8)),
        CornerRadius::same(1),
        with_alpha(p.text_primary, 200),
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(dev_rect.right() - 6.0 - card_w * 0.14, dev_hdr_cy - 1.1), vec2(card_w * 0.14, 2.2)),
        CornerRadius::same(1),
        with_alpha(p.text_muted, 145),
    );
    let body_cy = dev_hdr_bottom + (dev_rect.bottom() - dev_hdr_bottom) * 0.5;
    let empty_w = card_w * 0.34;
    painter.rect_filled(
        Rect::from_min_size(pos2(dev_rect.center().x - empty_w * 0.5, body_cy - 1.2), vec2(empty_w, 2.4)),
        CornerRadius::same(1),
        with_alpha(p.text_muted, 130),
    );
}

fn draw_rounded_gradient_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    c0: Color32,
    c1: Color32,
    vertical: bool,
    alpha: f32,
) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut ring: Vec<egui::Pos2> = Vec::with_capacity(28);
    let segs = 6_usize;
    let corners = [
        (pos2(rect.right() - r, rect.bottom() - r), 0.0_f32),
        (pos2(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2),
        (pos2(rect.left() + r, rect.top() + r), std::f32::consts::PI),
        (pos2(rect.right() - r, rect.top() + r), 1.5 * std::f32::consts::PI),
    ];
    for (center, start_a) in corners {
        for s in 0..=segs {
            let a = start_a + (s as f32 / segs as f32) * std::f32::consts::FRAC_PI_2;
            ring.push(pos2(center.x + a.cos() * r, center.y + a.sin() * r));
        }
    }

    let color_at = |pt: egui::Pos2| -> Color32 {
        let t = if vertical {
            ((pt.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0)
        } else {
            let tx = (pt.x - rect.left()) / rect.width().max(1.0);
            let ty = (pt.y - rect.top()) / rect.height().max(1.0);
            (tx * 0.7 + ty * 0.3).clamp(0.0, 1.0)
        };
        let c = lerp_color(c0, c1, t);
        with_alpha(c, ((c.a() as f32) * alpha).round() as u8)
    };

    let mut mesh = egui::epaint::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, color_at(center));
    for &pt in &ring {
        mesh.colored_vertex(pt, color_at(pt));
    }
    let n = ring.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + ((i + 1) % n));
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn draw_welcome_app_icon(
    painter: &egui::Painter,
    rect: Rect,
    dark: bool,
    mon_alpha: f32,
    mon_y_off: f32,
    phone_alpha: f32,
    phone_y_off: f32,
) {
    let s = rect.width() / 200.0;
    let map_rect = |x: f32, y: f32, w: f32, h: f32, dy: f32| {
        Rect::from_min_size(
            pos2(rect.left() + x * s, rect.top() + y * s + dy),
            vec2(w * s, h * s),
        )
    };
    let fade = |c: Color32, a: f32| c.gamma_multiply(a.clamp(0.0, 1.0));
    let bezel_stroke_col = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 62)
    } else {
        Color32::from_rgba_unmultiplied(17, 24, 39, 148)
    };
    let stand_stroke_col = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 52)
    } else {
        Color32::from_rgba_unmultiplied(17, 24, 39, 122)
    };

    // Layer 1: Monitor + Stand
    if mon_alpha > 0.01 {
        let stand_col = fade(Color32::from_rgb(203, 206, 217), mon_alpha);
        let stand_stroke = Stroke::new(2.0_f32, fade(stand_stroke_col, mon_alpha));
        let neck_rect = map_rect(81.0, 128.0, 18.0, 24.0, mon_y_off);
        let neck_r = CornerRadius::same((2.0 * s).round().max(1.0) as u8);
        let base_rect = map_rect(54.0, 149.0, 72.0, 10.5, mon_y_off);
        let base_r = CornerRadius::same((5.25 * s).round().max(1.0) as u8);
        painter.rect_stroke(neck_rect, neck_r, stand_stroke, StrokeKind::Middle);
        painter.rect_stroke(base_rect, base_r, stand_stroke, StrokeKind::Middle);
        painter.rect_filled(neck_rect, neck_r, stand_col);
        painter.rect_filled(base_rect, base_r, stand_col);

        let mon_bezel = map_rect(17.5, 39.5, 145.0, 91.0, mon_y_off);
        painter.rect(
            mon_bezel,
            CornerRadius::same((9.0 * s).round().max(2.0) as u8),
            fade(Color32::from_rgb(231, 233, 245), mon_alpha),
            Stroke::new(1.1_f32, fade(bezel_stroke_col, mon_alpha)),
            StrokeKind::Inside,
        );
        draw_rounded_gradient_rect(
            painter,
            map_rect(24.0, 46.0, 132.0, 78.0, mon_y_off),
            5.0 * s,
            Color32::from_rgb(1, 175, 210),
            Color32::from_rgb(26, 118, 229),
            false,
            mon_alpha,
        );
    }

    // Layer 2: Phone overlapping bottom-right
    if phone_alpha > 0.01 {
        let shadow_col = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 85)
        } else {
            Color32::from_rgba_unmultiplied(15, 23, 42, 34)
        };
        let phone_shadow = map_rect(129.0, 80.5, 51.0, 81.5, phone_y_off);
        painter.rect_filled(
            phone_shadow,
            CornerRadius::same((8.5 * s).round().max(2.0) as u8),
            fade(shadow_col, phone_alpha),
        );
        let phone_bezel = map_rect(131.2, 78.6, 50.0, 80.8, phone_y_off);
        painter.rect(
            phone_bezel,
            CornerRadius::same((7.5 * s).round().max(2.0) as u8),
            fade(Color32::from_rgb(229, 236, 246), phone_alpha),
            Stroke::new(1.1_f32, fade(bezel_stroke_col, phone_alpha)),
            StrokeKind::Inside,
        );
        draw_rounded_gradient_rect(
            painter,
            map_rect(135.0, 82.4, 42.4, 73.2, phone_y_off),
            4.5 * s,
            Color32::from_rgb(1, 163, 210),
            Color32::from_rgb(24, 123, 227),
            true,
            phone_alpha,
        );
    }
}

fn draw_windows_spinner(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    arc_color: Color32,
    track_color: Color32,
    time_secs: f64,
) {
    let stroke_w = 2.4_f32;
    painter.circle_stroke(center, radius, Stroke::new(stroke_w, track_color));

    let phase = (time_secs * 1.15) as f32;
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    let start_ang = phase * tau + (phase * pi).sin() * 0.65;
    let span = 1.05 + 1.25 * (0.5 - 0.5 * (phase * pi).cos());
    let steps = 22_usize;
    let mut prev = pos2(
        center.x + start_ang.cos() * radius,
        center.y + start_ang.sin() * radius,
    );
    painter.circle_filled(prev, stroke_w * 0.5, arc_color);
    for i in 1..=steps {
        let a = start_ang + (i as f32 / steps as f32) * span;
        let next = pos2(center.x + a.cos() * radius, center.y + a.sin() * radius);
        painter.line_segment([prev, next], Stroke::new(stroke_w, arc_color));
        prev = next;
    }
    painter.circle_filled(prev, stroke_w * 0.5, arc_color);
}

fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 1e-6 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (ax + t * vx);
    let dy = py - (ay + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn dist_arc(px: f32, py: f32, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let ang = dy.atan2(dx);
    let two_pi = std::f32::consts::TAU;
    let rel = (ang - a0).rem_euclid(two_pi);
    let span_raw = (a1 - a0).rem_euclid(two_pi);
    let span = if span_raw == 0.0 { two_pi } else { span_raw };
    if rel <= span {
        ((dx * dx + dy * dy).sqrt() - r).abs()
    } else {
        let p0x = cx + r * a0.cos();
        let p0y = cy + r * a0.sin();
        let p1x = cx + r * a1.cos();
        let p1y = cy + r * a1.sin();
        let d0 = ((px - p0x).powi(2) + (py - p0y).powi(2)).sqrt();
        let d1 = ((px - p1x).powi(2) + (py - p1y).powi(2)).sqrt();
        d0.min(d1)
    }
}

fn make_sdf_icon(
    ctx: &egui::Context,
    name: &str,
    size: usize,
    sdf: fn(f32, f32) -> f32,
) -> TextureHandle {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let half_w = 0.80_f32;
    let aa = (24.0_f32 / size as f32) * 0.80;
    for iy in 0..size {
        for ix in 0..size {
            let x = (ix as f32 + 0.5) * 24.0 / size as f32;
            let y = (iy as f32 + 0.5) * 24.0 / size as f32;
            let d = sdf(x, y);
            let alpha = ((half_w + aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
            let a = (alpha * 255.0).round() as u8;
            rgba.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    let img = ColorImage::from_rgba_unmultiplied([size, size], &rgba);
    ctx.load_texture(name, img, TextureOptions::LINEAR)
}

fn sdf_doc(x: f32, y: f32) -> f32 {
    let segs = [
        (6.0, 2.0, 15.0, 2.0),
        (15.0, 2.0, 20.0, 7.0),
        (20.0, 7.0, 20.0, 20.0),
        (18.0, 22.0, 6.0, 22.0),
        (4.0, 20.0, 4.0, 4.0),
        (14.0, 2.0, 14.0, 6.0),
        (16.0, 8.0, 20.0, 8.0),
        (10.0, 9.0, 8.0, 9.0),
        (16.0, 13.0, 8.0, 13.0),
        (16.0, 17.0, 8.0, 17.0),
    ];
    let mut d = f32::MAX;
    for (ax, ay, bx, by) in segs {
        d = d.min(dist_segment(x, y, ax, ay, bx, by));
    }
    let hpi = std::f32::consts::FRAC_PI_2;
    let pi = std::f32::consts::PI;
    d = d.min(dist_arc(x, y, 18.0, 20.0, 2.0, 0.0, hpi));
    d = d.min(dist_arc(x, y, 6.0, 20.0, 2.0, hpi, pi));
    d = d.min(dist_arc(x, y, 6.0, 4.0, 2.0, pi, 1.5 * pi));
    d = d.min(dist_arc(x, y, 16.0, 6.0, 2.0, hpi, pi));
    d
}

fn sdf_layers(x: f32, y: f32) -> f32 {
    let segs = [
        (12.0, 2.0, 2.0, 7.0),
        (2.0, 7.0, 12.0, 12.0),
        (12.0, 12.0, 22.0, 7.0),
        (22.0, 7.0, 12.0, 2.0),
        (2.0, 12.0, 12.0, 17.0),
        (12.0, 17.0, 22.0, 12.0),
        (2.0, 17.0, 12.0, 22.0),
        (12.0, 22.0, 22.0, 17.0),
    ];
    let mut d = f32::MAX;
    for (ax, ay, bx, by) in segs {
        d = d.min(dist_segment(x, y, ax, ay, bx, by));
    }
    d
}

fn sdf_devices(x: f32, y: f32) -> f32 {
    let segs = [
        (4.0, 4.0, 16.0, 4.0),
        (18.0, 6.0, 18.0, 8.0),
        (2.0, 6.0, 2.0, 13.0),
        (4.0, 15.0, 12.0, 15.0),
        (9.5, 15.0, 9.5, 19.0),
        (6.5, 19.0, 11.5, 19.0),
        (16.0, 10.0, 20.0, 10.0),
        (22.0, 12.0, 22.0, 20.0),
        (16.0, 22.0, 20.0, 22.0),
        (14.0, 12.0, 14.0, 20.0),
        (17.7, 19.0, 18.3, 19.0),
    ];
    let mut d = f32::MAX;
    for (ax, ay, bx, by) in segs {
        d = d.min(dist_segment(x, y, ax, ay, bx, by));
    }
    let hpi = std::f32::consts::FRAC_PI_2;
    let pi = std::f32::consts::PI;
    d = d.min(dist_arc(x, y, 4.0, 6.0, 2.0, pi, 1.5 * pi));
    d = d.min(dist_arc(x, y, 16.0, 6.0, 2.0, 1.5 * pi, 2.0 * pi));
    d = d.min(dist_arc(x, y, 4.0, 13.0, 2.0, hpi, pi));
    d = d.min(dist_arc(x, y, 16.0, 12.0, 2.0, pi, 1.5 * pi));
    d = d.min(dist_arc(x, y, 20.0, 12.0, 2.0, 1.5 * pi, 2.0 * pi));
    d = d.min(dist_arc(x, y, 20.0, 20.0, 2.0, 0.0, hpi));
    d = d.min(dist_arc(x, y, 16.0, 20.0, 2.0, hpi, pi));
    d
}

fn sdf_zap(x: f32, y: f32) -> f32 {
    let segs = [
        (13.0, 2.5, 4.5, 13.5),
        (4.5, 13.5, 12.0, 13.5),
        (12.0, 13.5, 11.0, 21.5),
        (11.0, 21.5, 19.5, 10.5),
        (19.5, 10.5, 12.0, 10.5),
        (12.0, 10.5, 13.0, 2.5),
    ];
    let mut d = f32::MAX;
    for (ax, ay, bx, by) in segs {
        d = d.min(dist_segment(x, y, ax, ay, bx, by));
    }
    d
}

fn sdf_shield(x: f32, y: f32) -> f32 {
    let segs = [
        (12.0, 2.5, 4.5, 5.8),
        (4.5, 5.8, 4.5, 11.5),
        (4.5, 11.5, 6.2, 16.2),
        (6.2, 16.2, 12.0, 21.5),
        (12.0, 21.5, 17.8, 16.2),
        (17.8, 16.2, 19.5, 11.5),
        (19.5, 11.5, 19.5, 5.8),
        (19.5, 5.8, 12.0, 2.5),
        (9.0, 12.0, 11.0, 14.0),
        (11.0, 14.0, 15.0, 9.8),
    ];
    let mut d = f32::MAX;
    for (ax, ay, bx, by) in segs {
        d = d.min(dist_segment(x, y, ax, ay, bx, by));
    }
    d
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    let p = Palette::from_dark(dark);
    let mut visuals = if dark { Visuals::dark() } else { Visuals::light() };
    visuals.panel_fill = p.canvas;
    visuals.window_fill = p.canvas;
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    ctx.set_visuals(visuals);
    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(13.0, egui::FontFamily::Proportional),
    );
    ctx.set_style(style);
}
