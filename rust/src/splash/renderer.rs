//! Ultra-lightweight 2D SDF renderer outputting premultiplied BGRA (0xAARRGGBB)
//! for Win32 UpdateLayeredWindow. Static splash surface and glyph bitmaps are
//! precomputed once; the short ~505ms staggered reveal only updates the active region.

use fontdue::{Font, FontSettings};

use super::{SplashConfig, SplashTheme};

pub const LOGICAL_SPLASH_W: f32 = 448.0;
pub const LOGICAL_SPLASH_H: f32 = 302.0;
pub const LOGICAL_SHADOW_PAD: f32 = 22.0;
pub const LOGICAL_WIN_W: f32 = LOGICAL_SPLASH_W + LOGICAL_SHADOW_PAD * 2.0;
pub const LOGICAL_WIN_H: f32 = LOGICAL_SPLASH_H + LOGICAL_SHADOW_PAD * 2.0;
pub const INTRO_DURATION_MS: f32 = 1000.0;

#[derive(Clone, Copy)]
struct ThemeColors {
    win_top: [u8; 3],
    win_bottom: [u8; 3],
    win_border: [u8; 4],
    win_highlight: [u8; 4],
    tile_top: [u8; 3],
    tile_bottom: [u8; 3],
    tile_border: [u8; 4],
    tile_highlight: [u8; 4],
    title_rgb: [u8; 3],
}

impl ThemeColors {
    fn from_theme(theme: SplashTheme) -> Self {
        match theme {
            SplashTheme::Light => Self {
                win_top: [241, 245, 250],
                win_bottom: [232, 239, 248],
                win_border: [200, 211, 226, 255],
                win_highlight: [255, 255, 255, 200],
                tile_top: [60, 79, 106],
                tile_bottom: [41, 56, 78],
                tile_border: [34, 47, 67, 230],
                tile_highlight: [255, 255, 255, 58],
                title_rgb: [15, 23, 42],
            },
            SplashTheme::SoftSlate => Self {
                win_top: [54, 68, 90],
                win_bottom: [43, 55, 74],
                win_border: [80, 97, 122, 235],
                win_highlight: [255, 255, 255, 36],
                tile_top: [38, 50, 69],
                tile_bottom: [28, 38, 54],
                tile_border: [18, 26, 38, 220],
                tile_highlight: [255, 255, 255, 44],
                title_rgb: [244, 247, 252],
            },
        }
    }
}

struct CachedGlyph {
    gx: i32,
    gy: i32,
    width: usize,
    height: usize,
    bitmap: Vec<u8>,
}

fn load_semibold_font() -> Option<Font> {
    let paths = [
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\arialbd.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    None
}

pub struct SplashRenderer {
    pub width: usize,
    pub height: usize,
    scale: f32,
    colors: ThemeColors,
    base_pixels: Vec<u32>,
    frame_pixels: Vec<u32>,
    glyphs: Vec<CachedGlyph>,
    dirty_top: usize,
    dirty_bottom: usize,
}

impl SplashRenderer {
    pub fn new(config: &SplashConfig, dpi_scale: f32) -> Self {
        let scale = dpi_scale.clamp(1.0, 3.0);
        let width = (LOGICAL_WIN_W * scale).round() as usize;
        let height = (LOGICAL_WIN_H * scale).round() as usize;
        let colors = ThemeColors::from_theme(config.theme);

        let mut base_pixels = vec![0u32; width * height];
        Self::render_window_surface(&mut base_pixels, width, height, scale, colors);

        let mut glyphs = Vec::new();
        if let Some(font) = load_semibold_font() {
            let win_x = LOGICAL_SHADOW_PAD * scale;
            let win_y = LOGICAL_SHADOW_PAD * scale;
            let win_w = LOGICAL_SPLASH_W * scale;
            let title_px = 27.5 * scale;
            let title_w: f32 = config
                .title
                .chars()
                .map(|ch| font.metrics(ch, title_px).advance_width)
                .sum();
            let mut cursor_x = win_x + (win_w - title_w) * 0.5;
            let baseline_y = win_y + 227.0 * scale;

            for ch in config.title.chars() {
                let (metrics, bitmap) = font.rasterize(ch, title_px);
                let gx = cursor_x.round() as i32 + metrics.xmin;
                let gy = baseline_y.round() as i32 - metrics.height as i32 - metrics.ymin;
                if metrics.width > 0 && metrics.height > 0 {
                    glyphs.push(CachedGlyph {
                        gx,
                        gy,
                        width: metrics.width,
                        height: metrics.height,
                        bitmap,
                    });
                }
                cursor_x += metrics.advance_width;
            }
        }

        let dirty_top = ((LOGICAL_SHADOW_PAD + 50.0) * scale).floor().max(0.0) as usize;
        let dirty_bottom = ((LOGICAL_SHADOW_PAD + 258.0) * scale)
            .ceil()
            .min(height as f32) as usize;
        let frame_pixels = base_pixels.clone();

        Self {
            width,
            height,
            scale,
            colors,
            base_pixels,
            frame_pixels,
            glyphs,
            dirty_top: dirty_top.min(height),
            dirty_bottom,
        }
    }

    fn render_window_surface(buf: &mut [u32], w: usize, h: usize, s: f32, colors: ThemeColors) {
        let win_x = LOGICAL_SHADOW_PAD * s;
        let win_y = LOGICAL_SHADOW_PAD * s;
        let win_w = LOGICAL_SPLASH_W * s;
        let win_h = LOGICAL_SPLASH_H * s;
        let win_r = 22.0 * s;

        let win_cx = win_x + win_w * 0.5;
        let win_cy = win_y + win_h * 0.5;
        let win_hw = win_w * 0.5;
        let win_hh = win_h * 0.5;

        let shadow_cy = win_cy + 5.0 * s;
        let shadow_spread = 15.0 * s;

        for y in 0..h {
            let py = y as f32 + 0.5;
            let t = ((py - win_y) / win_h).clamp(0.0, 1.0);
            let bg_rgb = lerp_rgb(colors.win_top, colors.win_bottom, t);

            for x in 0..w {
                let px = x as f32 + 0.5;
                let d_win = sdf_rounded_rect(px, py, win_cx, win_cy, win_hw, win_hh, win_r);
                let d_shadow = sdf_rounded_rect(px, py, win_cx, shadow_cy, win_hw, win_hh, win_r);

                let mut accum = [0.0f32; 4];
                if d_shadow < shadow_spread && d_win > -1.0 {
                    let norm = (d_shadow.max(0.0) / shadow_spread).clamp(0.0, 1.0);
                    let falloff = 1.0 - norm;
                    let alpha = falloff * falloff * 0.17;
                    accum = [0.05 * alpha, 0.08 * alpha, 0.15 * alpha, alpha];
                }

                let cov = smooth_cov(d_win);
                if cov > 0.0 {
                    let mut c = [
                        bg_rgb[0] as f32 / 255.0,
                        bg_rgb[1] as f32 / 255.0,
                        bg_rgb[2] as f32 / 255.0,
                        1.0,
                    ];

                    if d_win > -(1.5 * s) && py < win_y + win_r * 1.4 {
                        let ha = (colors.win_highlight[3] as f32 / 255.0) * 0.65;
                        c = blend_straight_over(
                            c,
                            [
                                colors.win_highlight[0] as f32 / 255.0,
                                colors.win_highlight[1] as f32 / 255.0,
                                colors.win_highlight[2] as f32 / 255.0,
                                ha,
                            ],
                        );
                    }

                    if d_win > -(1.15 * s) {
                        let ba = colors.win_border[3] as f32 / 255.0;
                        c = blend_straight_over(
                            c,
                            [
                                colors.win_border[0] as f32 / 255.0,
                                colors.win_border[1] as f32 / 255.0,
                                colors.win_border[2] as f32 / 255.0,
                                ba,
                            ],
                        );
                    }

                    accum = over_premul([c[0] * cov, c[1] * cov, c[2] * cov, cov], accum);
                }

                buf[y * w + x] = pack_premul_bgra(accum);
            }
        }
    }

    /// Renders a single frame of the staggered reveal at elapsed `t_ms` (0.0 ..= INTRO_DURATION_MS).
    pub fn render_intro_frame(&mut self, t_ms: f32) -> &[u32] {
        let row_start = self.dirty_top * self.width;
        let row_end = self.dirty_bottom * self.width;
        self.frame_pixels[row_start..row_end].copy_from_slice(&self.base_pixels[row_start..row_end]);

        let s = self.scale;
        let win_x = LOGICAL_SHADOW_PAD * s;
        let win_y = LOGICAL_SHADOW_PAD * s;
        let win_w = LOGICAL_SPLASH_W * s;

        // Staggered ease-out timelines (1000ms total, smooth & clearly readable)
        let p_tile = ease_out_cubic((t_ms / 360.0).clamp(0.0, 1.0));
        let p_mon = ease_out_cubic(((t_ms - 215.0) / 360.0).clamp(0.0, 1.0));
        let p_phone = ease_out_cubic(((t_ms - 430.0) / 355.0).clamp(0.0, 1.0));
        let p_title = ease_out_cubic(((t_ms - 640.0) / 360.0).clamp(0.0, 1.0));

        // 1. Rounded-square icon frame + Monitor + Phone layers
        if p_tile > 0.001 {
            let tile_size = 120.0 * s;
            let tile_x = win_x + (win_w - tile_size) * 0.5;
            let tile_y_rest = win_y + 62.0 * s;
            let tile_y = tile_y_rest + (1.0 - p_tile) * 12.0 * s;
            let tile_r = 29.0 * s;
            let tile_cx = tile_x + tile_size * 0.5;
            let tile_cy = tile_y + tile_size * 0.5;
            let tile_hw = tile_size * 0.5;

            let logo_pad = 15.0 * s;
            let logo_x = tile_x + logo_pad;
            let logo_y_rest = tile_y_rest + logo_pad;
            let logo_sz = tile_size - logo_pad * 2.0;

            let mon_offset_y = (1.0 - p_mon) * 10.0 * s;
            let phone_offset_y = (1.0 - p_phone) * 10.0 * s;

            let min_x = (tile_x - 10.0 * s).floor().max(0.0) as usize;
            let max_x = (tile_x + tile_size + 10.0 * s).ceil().min(self.width as f32) as usize;
            let min_y = (tile_y - 6.0 * s).floor().max(0.0) as usize;
            let max_y = (tile_y + tile_size + 14.0 * s).ceil().min(self.height as f32) as usize;

            for y in min_y..max_y {
                let py = y as f32 + 0.5;
                let tt = ((py - tile_y) / tile_size).clamp(0.0, 1.0);
                let tile_rgb = lerp_rgb(self.colors.tile_top, self.colors.tile_bottom, tt);

                for x in min_x..max_x {
                    let px = x as f32 + 0.5;
                    let mut dst = unpack_premul(self.frame_pixels[y * self.width + x]);

                    let d_tshadow = sdf_rounded_rect(
                        px,
                        py,
                        tile_cx,
                        tile_cy + 3.0 * s,
                        tile_hw,
                        tile_hw,
                        tile_r,
                    );
                    if d_tshadow < 8.0 * s {
                        let norm = (d_tshadow.max(0.0) / (8.0 * s)).clamp(0.0, 1.0);
                        let f = 1.0 - norm;
                        let sa = f * f * 0.22 * p_tile;
                        dst = over_premul([0.04 * sa, 0.07 * sa, 0.14 * sa, sa], dst);
                    }

                    let d_tile = sdf_rounded_rect(px, py, tile_cx, tile_cy, tile_hw, tile_hw, tile_r);
                    let tcov = smooth_cov(d_tile);
                    if tcov > 0.0 {
                        let mut tile_px = [
                            tile_rgb[0] as f32 / 255.0,
                            tile_rgb[1] as f32 / 255.0,
                            tile_rgb[2] as f32 / 255.0,
                            1.0,
                        ];

                        if d_tile > -(1.4 * s) && py < tile_y + tile_r * 1.3 {
                            let ha = self.colors.tile_highlight[3] as f32 / 255.0;
                            tile_px = blend_straight_over(
                                tile_px,
                                [
                                    self.colors.tile_highlight[0] as f32 / 255.0,
                                    self.colors.tile_highlight[1] as f32 / 255.0,
                                    self.colors.tile_highlight[2] as f32 / 255.0,
                                    ha,
                                ],
                            );
                        }

                        if d_tile > -(1.1 * s) {
                            let ba = self.colors.tile_border[3] as f32 / 255.0;
                            tile_px = blend_straight_over(
                                tile_px,
                                [
                                    self.colors.tile_border[0] as f32 / 255.0,
                                    self.colors.tile_border[1] as f32 / 255.0,
                                    self.colors.tile_border[2] as f32 / 255.0,
                                    ba,
                                ],
                            );
                        }

                        // Layer 2: Monitor + Stand (clipped cleanly inside rounded tile)
                        if p_mon > 0.001 {
                            let u = (px - logo_x) / logo_sz;
                            let v = (py - (logo_y_rest + mon_offset_y)) / logo_sz;
                            let mon = sample_monitor_premul(u, v, logo_sz);
                            if mon[3] > 0.0 {
                                let scaled = [
                                    mon[0] * p_mon,
                                    mon[1] * p_mon,
                                    mon[2] * p_mon,
                                    mon[3] * p_mon,
                                ];
                                tile_px = over_premul(scaled, tile_px);
                            }
                        }

                        // Layer 3: Phone overlapping bottom-right (clipped cleanly inside rounded tile)
                        if p_phone > 0.001 {
                            let u = (px - logo_x) / logo_sz;
                            let v = (py - (logo_y_rest + phone_offset_y)) / logo_sz;
                            let phone = sample_phone_premul(u, v, logo_sz);
                            if phone[3] > 0.0 {
                                let scaled = [
                                    phone[0] * p_phone,
                                    phone[1] * p_phone,
                                    phone[2] * p_phone,
                                    phone[3] * p_phone,
                                ];
                                tile_px = over_premul(scaled, tile_px);
                            }
                        }

                        let ta = tcov * p_tile;
                        dst = over_premul([tile_px[0] * ta, tile_px[1] * ta, tile_px[2] * ta, ta], dst);
                    }

                    self.frame_pixels[y * self.width + x] = pack_premul_bgra(dst);
                }
            }
        }

        // 4. App Title ("DeviceExtend") appearing last with gentle upward slide
        if p_title > 0.001 {
            let title_dy = ((1.0 - p_title) * 8.0 * s).round() as i32;
            let r = self.colors.title_rgb[0] as f32 / 255.0;
            let g = self.colors.title_rgb[1] as f32 / 255.0;
            let b = self.colors.title_rgb[2] as f32 / 255.0;

            for glyph in &self.glyphs {
                for row in 0..glyph.height {
                    let dy = glyph.gy + title_dy + row as i32;
                    if dy < 0 || dy >= self.height as i32 {
                        continue;
                    }
                    for col in 0..glyph.width {
                        let cov = glyph.bitmap[row * glyph.width + col];
                        if cov == 0 {
                            continue;
                        }
                        let dx = glyph.gx + col as i32;
                        if dx < 0 || dx >= self.width as i32 {
                            continue;
                        }
                        let a = (cov as f32 / 255.0) * p_title;
                        let idx = dy as usize * self.width + dx as usize;
                        let dst = unpack_premul(self.frame_pixels[idx]);
                        self.frame_pixels[idx] =
                            pack_premul_bgra(over_premul([r * a, g * a, b * a, a], dst));
                    }
                }
            }
        }

        &self.frame_pixels
    }
}

/// Exact normalized SDF geometry matching DeviceExtend monitor + stand logo.
#[inline]
fn sample_monitor_premul(u: f32, v: f32, px_scale: f32) -> [f32; 4] {
    if !(-0.04..=1.04).contains(&u) || !(-0.04..=1.04).contains(&v) {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let mut out = [0.0f32; 4];

    // Stand neck + pill base (#CCCEDA)
    let d_neck = sdf_rounded_rect(u, v, 0.4460, 0.739, 0.0528, 0.064, 0.006) * px_scale;
    let d_base = sdf_rounded_rect(u, v, 0.4477, 0.8233, 0.2011, 0.0256, 0.0256) * px_scale;
    let stand_cov = smooth_cov(d_neck.min(d_base));
    if stand_cov > 0.0 {
        let stand_col = [204.0 / 255.0, 206.0 / 255.0, 218.0 / 255.0];
        out = [
            stand_col[0] * stand_cov,
            stand_col[1] * stand_cov,
            stand_col[2] * stand_cov,
            stand_cov,
        ];
    }

    // Monitor white outer bezel (#E7E9F5)
    let d_bezel = sdf_rounded_rect(u, v, 0.4471, 0.4170, 0.4244, 0.2659, 0.045) * px_scale;
    let bezel_cov = smooth_cov(d_bezel);
    if bezel_cov > 0.0 {
        let mut col = [231.0 / 255.0, 233.0 / 255.0, 245.0 / 255.0, 1.0];

        // Inner gradient screen (#00B0D2 -> #1580E2)
        let d_scr = sdf_rounded_rect(u, v, 0.4477, 0.4170, 0.3886, 0.2307, 0.018) * px_scale;
        let scr_cov = smooth_cov(d_scr);
        if scr_cov > 0.0 {
            let gu = ((u - 0.0591) / 0.7773).clamp(0.0, 1.0);
            let gv = ((v - 0.1864) / 0.4613).clamp(0.0, 1.0);
            let gt = (gu * 0.65 + gv * 0.35).clamp(0.0, 1.0);
            let sr = (0.0 + (21.0 - 0.0) * gt) / 255.0;
            let sg = (176.0 + (128.0 - 176.0) * gt) / 255.0;
            let sb = (210.0 + (226.0 - 210.0) * gt) / 255.0;
            col = blend_straight_over(col, [sr, sg, sb, scr_cov]);
        }

        out = over_premul(
            [
                col[0] * bezel_cov,
                col[1] * bezel_cov,
                col[2] * bezel_cov,
                bezel_cov,
            ],
            out,
        );
    }

    out
}

/// Exact normalized SDF geometry matching DeviceExtend phone overlapping bottom-right.
#[inline]
fn sample_phone_premul(u: f32, v: f32, px_scale: f32) -> [f32; 4] {
    if !(-0.04..=1.04).contains(&u) || !(-0.04..=1.04).contains(&v) {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let d_bezel = sdf_rounded_rect(u, v, 0.8318, 0.6136, 0.1443, 0.2352, 0.032) * px_scale;
    let mut out = [0.0f32; 4];

    // Subtle separation shadow halo where phone overlaps the monitor
    if d_bezel > -0.5 && d_bezel < 3.5 {
        let sa = ((1.0 - d_bezel.max(0.0) / 3.5).clamp(0.0, 1.0)).powi(2) * 0.22;
        out = [0.05 * sa, 0.09 * sa, 0.16 * sa, sa];
    }

    let bezel_cov = smooth_cov(d_bezel);
    if bezel_cov > 0.0 {
        let mut col = [231.0 / 255.0, 235.0 / 255.0, 247.0 / 255.0, 1.0];

        // Inner gradient screen (#00A9D2 -> #177AE2)
        let d_scr = sdf_rounded_rect(u, v, 0.8330, 0.6131, 0.1261, 0.2153, 0.015) * px_scale;
        let scr_cov = smooth_cov(d_scr);
        if scr_cov > 0.0 {
            let gv = ((v - 0.3977) / 0.4307).clamp(0.0, 1.0);
            let sr = (0.0 + (23.0 - 0.0) * gv) / 255.0;
            let sg = (169.0 + (122.0 - 169.0) * gv) / 255.0;
            let sb = (210.0 + (226.0 - 210.0) * gv) / 255.0;
            col = blend_straight_over(col, [sr, sg, sb, scr_cov]);
        }

        out = over_premul(
            [
                col[0] * bezel_cov,
                col[1] * bezel_cov,
                col[2] * bezel_cov,
                bezel_cov,
            ],
            out,
        );
    }

    out
}

#[inline]
fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

#[inline]
fn sdf_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let r = r.min(hw).min(hh);
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let out_d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - r
}

#[inline]
fn smooth_cov(sdf_dist: f32) -> f32 {
    (0.5 - sdf_dist).clamp(0.0, 1.0)
}

#[inline]
fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

#[inline]
fn blend_straight_over(dst: [f32; 4], src_straight: [f32; 4]) -> [f32; 4] {
    let sa = src_straight[3];
    let inv = 1.0 - sa;
    [
        src_straight[0] * sa + dst[0] * inv,
        src_straight[1] * sa + dst[1] * inv,
        src_straight[2] * sa + dst[2] * inv,
        sa + dst[3] * inv,
    ]
}

#[inline]
fn over_premul(src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
    let inv = 1.0 - src[3];
    [
        src[0] + dst[0] * inv,
        src[1] + dst[1] * inv,
        src[2] + dst[2] * inv,
        src[3] + dst[3] * inv,
    ]
}

#[inline]
fn unpack_premul(p: u32) -> [f32; 4] {
    let a = ((p >> 24) & 0xff) as f32 / 255.0;
    let r = ((p >> 16) & 0xff) as f32 / 255.0;
    let g = ((p >> 8) & 0xff) as f32 / 255.0;
    let b = (p & 0xff) as f32 / 255.0;
    [r, g, b, a]
}

#[inline]
fn pack_premul_bgra(c: [f32; 4]) -> u32 {
    let a = (c[3].clamp(0.0, 1.0) * 255.0).round() as u32;
    let r = (c[0].clamp(0.0, c[3].max(0.0)) * 255.0).round() as u32;
    let g = (c[1].clamp(0.0, c[3].max(0.0)) * 255.0).round() as u32;
    let b = (c[2].clamp(0.0, c[3].max(0.0)) * 255.0).round() as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}
