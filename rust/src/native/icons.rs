use std::cell::RefCell;
use std::collections::HashMap;
use egui::{pos2, vec2, Color32, CornerRadius, Image, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use super::theme::with_alpha;

thread_local! {
    static ICON_TEX_CACHE: RefCell<HashMap<(&'static str, u32, u32), egui::load::SizedTexture>> =
        RefCell::new(HashMap::with_capacity(32));
}

// Crisp Lucide SVGs rasterized cleanly at HiDPI via egui_extras + resvg.
// All paths use white stroke/fill so .tint(color) recolors cleanly per theme.

const DASH_TILE_1_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="7" height="9" x="3" y="3" rx="1"/></svg>"##;
const DASH_TILE_2_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="7" height="5" x="14" y="3" rx="1"/></svg>"##;
const DASH_TILE_3_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="7" height="9" x="14" y="12" rx="1"/></svg>"##;
const DASH_TILE_4_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="7" height="5" x="3" y="16" rx="1"/></svg>"##;

pub const SETTINGS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>"##;
pub const TERMINAL_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/></svg>"##;
pub const INFO_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/></svg>"##;
pub const SUN_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/></svg>"##;
pub const MOON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>"##;

pub const MONITOR_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/></svg>"##;
pub const CHECK_CIRCLE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/></svg>"##;
pub const RADIO_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9"/><path d="M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"/><circle cx="12" cy="12" r="2"/><path d="M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"/><path d="M19.1 4.9C23 8.8 23 15.1 19.1 19"/></svg>"##;
pub const UNPLUG_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m19 5 3-3"/><path d="m2 22 3-3"/><path d="M6.3 20.3a2.4 2.4 0 0 0 3.4 0L12 18l-6-6-2.3 2.3a2.4 2.4 0 0 0 0 3.4Z"/><path d="M7.5 13.5 10 11"/><path d="M10.5 16.5 13 14"/><path d="m12 6 6 6 2.3-2.3a2.4 2.4 0 0 0 0-3.4l-2.6-2.6a2.4 2.4 0 0 0-3.4 0Z"/></svg>"##;
pub const ZAP_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="white" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/></svg>"##;
pub const ALERT_CIRCLE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/></svg>"##;

pub const KEY_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/><circle cx="16.5" cy="7.5" r=".5" fill="white"/></svg>"##;
pub const SLIDERS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M7 12h10"/><path d="M10 18h4"/></svg>"##;
pub const SEARCH_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>"##;
pub const TRASH_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/></svg>"##;

pub const GITHUB_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.403 5.403 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4"/><path d="M9 18c-4.51 2-5-2-7-2"/></svg>"##;
pub const YOUTUBE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 17a24.12 24.12 0 0 1 0-10 2 2 0 0 1 1.4-1.4 49.56 49.56 0 0 1 16.2 0A2 2 0 0 1 21.5 7a24.12 24.12 0 0 1 0 10 2 2 0 0 1-1.4 1.4 49.55 49.55 0 0 1-16.2 0A2 2 0 0 1 2.5 17"/><path d="m10 15 5-3-5-3z"/></svg>"##;
pub const ARROW_UP_RIGHT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 7h10v10"/><path d="M7 17 17 7"/></svg>"##;
pub const CHEVRON_DOWN_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"##;
pub const EYE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M1 12s4-7 11-7 11 7 11 7-4 7-11 7S1 12 1 12z"/><circle cx="12" cy="12" r="3"/></svg>"##;
pub const X_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##;
pub const APP_EMBLEM_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="14" height="10" rx="2"/><path d="M6 18h6"/><path d="M9 14v4"/><rect x="13" y="9" width="9" height="11" rx="1.8"/><line x1="16.5" y1="17.5" x2="18.5" y2="17.5"/></svg>"##;

pub const BATTERY_CRITICAL_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><line x1="10.5" y1="9.2" x2="10.5" y2="12.2"/><circle cx="10.5" cy="14.6" r="0.9" fill="white" stroke="none"/></svg>"##;
pub const BATTERY_20_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><rect x="4.5" y="9" width="2.4" height="6" rx="0.6" fill="white" stroke="none"/></svg>"##;
pub const BATTERY_30_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><rect x="4.5" y="9" width="4.2" height="6" rx="0.6" fill="white" stroke="none"/></svg>"##;
pub const BATTERY_50_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><rect x="4.5" y="9" width="6.2" height="6" rx="0.6" fill="white" stroke="none"/></svg>"##;
pub const BATTERY_60_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><rect x="4.5" y="9" width="8.2" height="6" rx="0.6" fill="white" stroke="none"/></svg>"##;
pub const BATTERY_80_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><rect x="4.5" y="9" width="10.2" height="6" rx="0.6" fill="white" stroke="none"/></svg>"##;
pub const BATTERY_FULL_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6.5" width="17" height="11" rx="2.2"/><path d="M21.5 10v4"/><rect x="4.5" y="9" width="12.0" height="6" rx="0.7" fill="white" stroke="none"/></svg>"##;

pub fn paint_svg_with_load_size(
    ui: &Ui,
    uri: &'static str,
    bytes: &'static [u8],
    rect: Rect,
    color: Color32,
    angle_rad: f32,
    load_size: Vec2,
) {
    let hint = vec2(load_size.x.max(14.0), load_size.y.max(14.0));
    let ppp = ui.ctx().pixels_per_point();
    let cache_key = (
        uri,
        (hint.x * ppp).round().max(1.0) as u32,
        (hint.y * ppp).round().max(1.0) as u32,
    );
    let cached = ICON_TEX_CACHE.with(|c| c.borrow().get(&cache_key).copied());

    let texture_opt = if let Some(tex) = cached {
        Some(tex)
    } else {
        let img = Image::from_bytes(uri, bytes).texture_options(egui::TextureOptions::LINEAR);
        match img.load_for_size(ui.ctx(), hint) {
            Ok(egui::load::TexturePoll::Ready { texture }) => {
                ICON_TEX_CACHE.with(|c| {
                    c.borrow_mut().insert(cache_key, texture);
                });
                Some(texture)
            }
            Ok(egui::load::TexturePoll::Pending { .. }) => {
                ui.ctx().request_repaint();
                None
            }
            Err(_) => None,
        }
    };

    if let Some(texture) = texture_opt {
        if angle_rad.abs() < 1e-4 {
            let target = ui.painter().round_rect_to_pixels(rect);
            ui.painter().image(
                texture.id,
                target,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                color,
            );
        } else {
            Image::from_texture(texture)
                .fit_to_exact_size(rect.size())
                .tint(color)
                .rotate(angle_rad, Vec2::splat(0.5))
                .paint_at(ui, rect);
        }
    }
}

pub fn paint_svg(ui: &Ui, uri: &'static str, bytes: &'static [u8], rect: Rect, color: Color32) {
    paint_svg_with_load_size(ui, uri, bytes, rect, color, 0.0, rect.size());
}

pub fn paint_svg_rotated(
    ui: &Ui,
    uri: &'static str,
    bytes: &'static [u8],
    rect: Rect,
    color: Color32,
    angle_rad: f32,
) {
    paint_svg_with_load_size(ui, uri, bytes, rect, color, angle_rad, rect.size());
}

pub fn draw_dashboard_icon(
    ui: &Ui,
    center: Pos2,
    color: Color32,
    anim_t: f32,
    active: bool,
    hov: f32,
    prs: f32,
) {
    // hov / prs: 0..1, chuyển mượt (không còn nhảy cỡ đột ngột); đổi bản vẽ chỉ ở giữa quá trình nên không thấy
    let use_hover = hov > 0.5 && prs < 0.5;
    let sz = {
        let base = 16.0 + 2.0 * hov;
        base + (15.0 - base) * prs
    };
    let load_sz = if use_hover { 18.0 } else { 16.0 };
    let tiles: [(&'static str, &'static [u8], f32); 4] = if use_hover {
        [
            ("bytes://dash-t1-hover.svg", DASH_TILE_1_SVG, 0.00),
            ("bytes://dash-t2-hover.svg", DASH_TILE_2_SVG, 0.14),
            ("bytes://dash-t3-hover.svg", DASH_TILE_3_SVG, 0.28),
            ("bytes://dash-t4-hover.svg", DASH_TILE_4_SVG, 0.42),
        ]
    } else {
        [
            ("bytes://dash-t1.svg", DASH_TILE_1_SVG, 0.00),
            ("bytes://dash-t2.svg", DASH_TILE_2_SVG, 0.14),
            ("bytes://dash-t3.svg", DASH_TILE_3_SVG, 0.28),
            ("bytes://dash-t4.svg", DASH_TILE_4_SVG, 0.42),
        ]
    };
    for (uri, bytes, delay) in tiles {
        let local_t = if active { ((anim_t - delay) / 0.58).clamp(0.0, 1.0) } else { 1.0 };
        let ease = 1.0 - (1.0 - local_t).powi(3);
        let y_off = (1.0 - ease) * 2.5;
        let alpha = (0.35 + 0.65 * ease).clamp(0.0, 1.0);
        let rect = Rect::from_center_size(center + vec2(0.0, y_off), vec2(sz, sz));
        paint_svg_with_load_size(ui, uri, bytes, rect, with_alpha(color, alpha), 0.0, vec2(load_sz, load_sz));
    }
}

pub fn draw_settings_icon(
    ui: &Ui,
    center: Pos2,
    color: Color32,
    anim_t: f32,
    active: bool,
    hov: f32,
    prs: f32,
) {
    let ease = if active { 1.0 - (1.0 - anim_t.clamp(0.0, 1.0)).powi(3) } else { 1.0 };
    let mut angle = (1.0 - ease) * (-55.0_f32.to_radians());
    if !active {
        angle += 15.0_f32.to_radians() * hov;
    }
    let anim_scale = if active { 0.90 + 0.10 * ease } else { 1.0 };
    let (uri, load_sz) = if hov > 0.5 && prs < 0.5 { ("bytes://settings-hover.svg", 18.0) } else { ("bytes://settings.svg", 16.0) };
    let base_sz = {
        let b = 16.0 + 2.0 * hov;
        b + (15.0 - b) * prs
    };
    let sz = base_sz * anim_scale;
    let rect = Rect::from_center_size(center, vec2(sz, sz));
    paint_svg_with_load_size(ui, uri, SETTINGS_SVG, rect, color, angle, vec2(load_sz, load_sz));
}

pub fn draw_logs_icon(
    ui: &Ui,
    center: Pos2,
    color: Color32,
    anim_t: f32,
    active: bool,
    hov: f32,
    prs: f32,
) {
    let x_off = if active && anim_t < 1.0 {
        let p = anim_t.clamp(0.0, 1.0);
        if p < 0.55 {
            -2.4 + (p / 0.55) * 4.2
        } else {
            1.8 - ((p - 0.55) / 0.45) * 1.8
        }
    } else {
        0.0
    };
    let (uri, load_sz) = if hov > 0.5 && prs < 0.5 { ("bytes://terminal-hover.svg", 18.0) } else { ("bytes://terminal.svg", 16.0) };
    let sz = {
        let b = 16.0 + 2.0 * hov;
        b + (15.0 - b) * prs
    };
    let rect = Rect::from_center_size(center + vec2(x_off, 0.0), vec2(sz, sz));
    paint_svg_with_load_size(ui, uri, TERMINAL_SVG, rect, color, 0.0, vec2(load_sz, load_sz));
}

pub fn draw_about_icon(
    ui: &Ui,
    center: Pos2,
    color: Color32,
    anim_t: f32,
    active: bool,
    hov: f32,
    prs: f32,
) {
    let pulse = if active && anim_t < 1.0 {
        let p = anim_t.clamp(0.0, 1.0);
        if p < 0.6 {
            0.90 + (p / 0.6) * 0.18
        } else {
            1.08 - ((p - 0.6) / 0.4) * 0.08
        }
    } else {
        1.0
    };
    let (uri, load_sz) = if (hov > 0.5 && prs < 0.5) || pulse > 1.02 { ("bytes://info-hover.svg", 18.0) } else { ("bytes://info.svg", 16.0) };
    let base_sz = {
        let b = 16.0 + 2.0 * hov;
        b + (15.0 - b) * prs
    };
    let sz = if hov > 0.0 || prs > 0.0 { base_sz } else { base_sz * pulse };
    let rect = Rect::from_center_size(center, vec2(sz, sz));
    paint_svg_with_load_size(ui, uri, INFO_SVG, rect, color, 0.0, vec2(load_sz, load_sz));
}

pub fn draw_theme_icon(ui: &Ui, center: Pos2, size: f32, color: Color32, dark_t: f32) {
    let t = dark_t.clamp(0.0, 1.0);
    let full = vec2(size, size);
    if t < 0.99 {
        let s = 1.0 - t * 0.45;
        let rot = -t * std::f32::consts::FRAC_PI_2;
        let rect = Rect::from_center_size(center, vec2(size * s, size * s));
        paint_svg_with_load_size(ui, "bytes://sun.svg", SUN_SVG, rect, with_alpha(color, 1.0 - t), rot, full);
    }
    if t > 0.01 {
        let s = 0.55 + t * 0.45;
        let rot = (1.0 - t) * std::f32::consts::FRAC_PI_2;
        let rect = Rect::from_center_size(center, vec2(size * s, size * s));
        paint_svg_with_load_size(ui, "bytes://moon.svg", MOON_SVG, rect, with_alpha(color, t), rot, full);
    }
}

pub fn draw_app_emblem(ui: &Ui, rect: Rect, accent: Color32, subtle: Color32, border: Color32) {
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        subtle,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(rect.center(), vec2(rect.width() * 0.60, rect.height() * 0.60));
    paint_svg_with_load_size(ui, "bytes://app-emblem.svg", APP_EMBLEM_SVG, icon_rect, accent, 0.0, icon_rect.size());
}

pub fn draw_battery_icon(
    ui: &Ui,
    rect: Rect,
    level: u8,
    err_color: Color32,
    warn_color: Color32,
    ok_color: Color32,
    normal_color: Color32,
) {
    let (uri, bytes, col) = match level {
        0..=10 => ("bytes://batt-critical.svg", BATTERY_CRITICAL_SVG, err_color),
        11..=25 => ("bytes://batt-20.svg", BATTERY_20_SVG, warn_color),
        26..=40 => ("bytes://batt-30.svg", BATTERY_30_SVG, normal_color),
        41..=60 => ("bytes://batt-50.svg", BATTERY_50_SVG, normal_color),
        61..=75 => ("bytes://batt-60.svg", BATTERY_60_SVG, normal_color),
        76..=90 => ("bytes://batt-80.svg", BATTERY_80_SVG, normal_color),
        _ => ("bytes://batt-full.svg", BATTERY_FULL_SVG, ok_color),
    };
    paint_svg(ui, uri, bytes, rect, col);
}
