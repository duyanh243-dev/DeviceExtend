use std::sync::Arc;
use egui::style::ScrollStyle;
use egui::{vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg_mica: Color32,
    pub bg_canvas: Color32,
    pub bg_surface: Color32,
    pub bg_subtle: Color32,
    pub bg_hover: Color32,
    pub bg_input: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_subtle: Color32,
    pub accent_text: Color32,
    pub switch_track: Color32,
    pub switch_border: Color32,
    pub switch_thumb: Color32,
    pub switch_thumb_active: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub warn_low: Color32,
    pub err: Color32,
    pub danger_hover: Color32,
    pub disabled_bg: Color32,
    pub disabled_border: Color32,
    pub disabled_text: Color32,
}

/// Pha màu theo kênh KHÔNG nhân trước alpha (Color32 lưu premultiplied nên phải đổi qua lại; bỏ bước này thì
/// màu bán trong suốt bị tối đi trên giao diện sáng).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let (mut x, mut y) = (a.to_srgba_unmultiplied(), b.to_srgba_unmultiplied());
    // đầu mút trong suốt hoàn toàn mất màu (premultiplied = 0,0,0,0): mượn màu của đầu kia, nếu không sẽ pha từ ĐEN -> nháy tối loạn xạ ở giao diện sáng
    if x[3] == 0 {
        x[..3].copy_from_slice(&y[..3]);
    }
    if y[3] == 0 {
        y[..3].copy_from_slice(&x[..3]);
    }
    let mix = |p: u8, q: u8| -> u8 { ((p as f32) + ((q as f32) - (p as f32)) * t).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(mix(x[0], y[0]), mix(x[1], y[1]), mix(x[2], y[2]), mix(x[3], y[3]))
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            bg_mica: Color32::from_rgb(0xf1, 0xf3, 0xf7),
            bg_canvas: Color32::from_rgb(0xf8, 0xf9, 0xfc),
            bg_surface: Color32::WHITE,
            bg_subtle: Color32::from_rgb(0xf3, 0xf5, 0xf8),
            bg_hover: Color32::from_rgb(0xea, 0xee, 0xf4),
            bg_input: Color32::WHITE,
            border: Color32::from_rgb(0xe3, 0xe6, 0xee),
            border_strong: Color32::from_rgb(0xcf, 0xd5, 0xe0),
            text_primary: Color32::from_rgb(0x11, 0x18, 0x27),
            text_secondary: Color32::from_rgb(0x47, 0x55, 0x69),
            text_muted: Color32::from_rgb(0x64, 0x74, 0x8b),
            accent: Color32::from_rgb(0x00, 0x67, 0xc0),
            accent_subtle: Color32::from_rgba_unmultiplied(0x00, 0x67, 0xc0, 22),
            accent_text: Color32::WHITE,
            switch_track: Color32::from_rgb(0xe2, 0xe6, 0xee),
            switch_border: Color32::from_rgb(0x94, 0xa3, 0xb8),
            switch_thumb: Color32::from_rgb(0x47, 0x55, 0x69),
            switch_thumb_active: Color32::WHITE,
            ok: Color32::from_rgb(0x16, 0xa3, 0x4a),
            warn: Color32::from_rgb(0xd9, 0x77, 0x06),
            warn_low: Color32::from_rgb(0xea, 0x58, 0x0c),
            err: Color32::from_rgb(0xdc, 0x26, 0x26),
            danger_hover: Color32::from_rgba_unmultiplied(0xdc, 0x26, 0x26, 26),
            disabled_bg: Color32::from_rgb(0xf4, 0xf6, 0xfa),
            disabled_border: Color32::from_rgb(0xd8, 0xde, 0xe9),
            disabled_text: Color32::from_rgb(0x94, 0xa3, 0xb8),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            bg_mica: Color32::from_rgb(0x18, 0x18, 0x1b),
            bg_canvas: Color32::from_rgb(0x12, 0x12, 0x14),
            bg_surface: Color32::from_rgb(0x1c, 0x1c, 0x20),
            bg_subtle: Color32::from_rgb(0x24, 0x24, 0x29),
            bg_hover: Color32::from_rgb(0x2d, 0x2d, 0x34),
            bg_input: Color32::from_rgb(0x15, 0x15, 0x18),
            border: Color32::from_rgb(0x2b, 0x2b, 0x31),
            border_strong: Color32::from_rgb(0x3c, 0x3c, 0x44),
            text_primary: Color32::from_rgb(0xf4, 0xf4, 0xf5),
            text_secondary: Color32::from_rgb(0xa1, 0xa1, 0xaa),
            text_muted: Color32::from_rgb(0x71, 0x71, 0x7a),
            accent: Color32::from_rgb(0xe4, 0xe4, 0xe7),
            accent_subtle: Color32::from_rgba_unmultiplied(0xf4, 0xf4, 0xf5, 23),
            accent_text: Color32::from_rgb(0x12, 0x12, 0x14),
            switch_track: Color32::from_rgb(0x27, 0x27, 0x2d),
            switch_border: Color32::from_rgb(0x71, 0x71, 0x7a),
            switch_thumb: Color32::from_rgb(0xd4, 0xd4, 0xd8),
            switch_thumb_active: Color32::from_rgb(0x12, 0x12, 0x14),
            ok: Color32::from_rgb(0x4a, 0xde, 0x80),
            warn: Color32::from_rgb(0xfb, 0xbf, 0x24),
            warn_low: Color32::from_rgb(0xfb, 0x92, 0x3c),
            err: Color32::from_rgb(0xf8, 0x71, 0x71),
            danger_hover: Color32::from_rgba_unmultiplied(0xdc, 0x26, 0x26, 48),
            disabled_bg: Color32::from_rgb(0x1f, 0x1f, 0x24),
            disabled_border: Color32::from_rgb(0x2e, 0x2e, 0x35),
            disabled_text: Color32::from_rgb(0x6b, 0x6b, 0x74),
        }
    }

    pub fn from_dark(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn lerp(t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.001 {
            return Self::light();
        }
        if t >= 0.999 {
            return Self::dark();
        }
        let l = Self::light();
        let d = Self::dark();
        Self {
            dark: t >= 0.5,
            bg_mica: lerp_color(l.bg_mica, d.bg_mica, t),
            bg_canvas: lerp_color(l.bg_canvas, d.bg_canvas, t),
            bg_surface: lerp_color(l.bg_surface, d.bg_surface, t),
            bg_subtle: lerp_color(l.bg_subtle, d.bg_subtle, t),
            bg_hover: lerp_color(l.bg_hover, d.bg_hover, t),
            bg_input: lerp_color(l.bg_input, d.bg_input, t),
            border: lerp_color(l.border, d.border, t),
            border_strong: lerp_color(l.border_strong, d.border_strong, t),
            text_primary: lerp_color(l.text_primary, d.text_primary, t),
            text_secondary: lerp_color(l.text_secondary, d.text_secondary, t),
            text_muted: lerp_color(l.text_muted, d.text_muted, t),
            accent: lerp_color(l.accent, d.accent, t),
            accent_subtle: lerp_color(l.accent_subtle, d.accent_subtle, t),
            accent_text: lerp_color(l.accent_text, d.accent_text, t),
            switch_track: lerp_color(l.switch_track, d.switch_track, t),
            switch_border: lerp_color(l.switch_border, d.switch_border, t),
            switch_thumb: lerp_color(l.switch_thumb, d.switch_thumb, t),
            switch_thumb_active: lerp_color(l.switch_thumb_active, d.switch_thumb_active, t),
            ok: lerp_color(l.ok, d.ok, t),
            warn: lerp_color(l.warn, d.warn, t),
            warn_low: lerp_color(l.warn_low, d.warn_low, t),
            err: lerp_color(l.err, d.err, t),
            danger_hover: lerp_color(l.danger_hover, d.danger_hover, t),
            disabled_bg: lerp_color(l.disabled_bg, d.disabled_bg, t),
            disabled_border: lerp_color(l.disabled_border, d.disabled_border, t),
            disabled_text: lerp_color(l.disabled_text, d.disabled_text, t),
        }
    }
}

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let u = c.to_srgba_unmultiplied();
    let a = ((u[3] as f32) * alpha.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(u[0], u[1], u[2], a)
}

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let regular_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
    ];
    for path in regular_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("ui-regular".to_owned(), Arc::new(FontData::from_owned(bytes)));
            if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
                list.insert(0, "ui-regular".to_owned());
            }
            break;
        }
    }

    // Prefer clean monospace fonts without dotted/slashed zero over egui's built-in Hack font
    let mono_candidates = [
        r"C:\Windows\Fonts\lucon.ttf",
        r"C:\Windows\Fonts\cour.ttf",
        "/System/Library/Fonts/Supplemental/Courier New.ttf",
        "/usr/share/fonts/truetype/freefont/FreeMono.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("ui-mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
            if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
                list.insert(0, "ui-mono".to_owned());
            }
            break;
        }
    }

    let mut bold_family = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let bold_candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\arialbd.ttf",
        "/System/Library/Fonts/SFNSDisplay-Bold.otf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ];
    for path in bold_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("ui-bold".to_owned(), Arc::new(FontData::from_owned(bytes)));
            bold_family.insert(0, "ui-bold".to_owned());
            break;
        }
    }

    fonts.families.insert(FontFamily::Name("Bold".into()), bold_family);
    ctx.set_fonts(fonts);
}

pub fn bold_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name("Bold".into()))
        .size(size.round()) // cỡ chữ nguyên: glyph đậm rơi đúng pixel nên nét sắc hơn, đỡ nhoè
        .color(color)
}

pub fn apply_egui_style(ctx: &egui::Context, p: Palette) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.scroll = ScrollStyle::thin();
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));

    let mut visuals = if p.dark { Visuals::dark() } else { Visuals::light() };
    visuals.panel_fill = p.bg_canvas;
    visuals.window_fill = p.bg_surface;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_subtle;
    visuals.selection.bg_fill = p.accent_subtle;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.inactive.bg_fill = p.bg_surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = p.bg_subtle;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = p.bg_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    style.visuals = visuals;
    ctx.set_style(style);
}
