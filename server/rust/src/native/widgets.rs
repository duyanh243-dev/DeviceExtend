use egui::{pos2, vec2, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui};
use super::icons::{paint_svg, paint_svg_rotated, CHEVRON_DOWN_SVG};
use super::theme::{bold_text, lerp_color, with_alpha, Palette};

/// Giá trị 0..1 chuyển mượt theo trạng thái rê chuột (thay cho đổi màu/kích thước đột ngột).
pub fn hover_t(ui: &Ui, id: Id, on: bool) -> f32 {
    ui.ctx().animate_bool_with_time(id.with("hover-t"), on, 0.14)
}

pub fn card_frame(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(8))
}

/// Nút tự vẽ: màu nền/viền đổi mượt khi rê chuột và khi nhấn.
fn animated_button(ui: &mut Ui, p: Palette, label: &str, base: Color32, hover: Color32, press: Color32, text_col: Color32, stroke_col: Option<Color32>) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::new(13.0, egui::FontFamily::Name("Bold".into())), text_col);
    let size = vec2((galley.size().x + 28.0).max(68.0), 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let _ = p;
    let hov = hover_t(ui, resp.id, resp.hovered());
    let prs = ui.ctx().animate_bool_with_time(resp.id.with("prs"), resp.is_pointer_button_down_on(), 0.08);
    let fill = lerp_color(lerp_color(base, hover, hov), press, prs);
    let stroke = match stroke_col {
        Some(c) => Stroke::new(1.0_f32, c),
        None => Stroke::NONE,
    };
    ui.painter().rect(rect, CornerRadius::same(6), fill, stroke, StrokeKind::Inside);
    ui.painter().galley(pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5), galley, text_col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn primary_button(ui: &mut Ui, p: Palette, label: &str) -> Response {
    let hover = lerp_color(p.accent, p.accent_text, 0.14);
    let press = lerp_color(p.accent, p.accent_text, 0.26);
    animated_button(ui, p, label, p.accent, hover, press, p.accent_text, None)
}

pub fn secondary_button(ui: &mut Ui, p: Palette, label: &str) -> Response {
    animated_button(ui, p, label, p.bg_surface, p.bg_subtle, p.bg_hover, p.text_primary, Some(p.border_strong))
}

pub fn icon_secondary_button(
    ui: &mut Ui,
    p: Palette,
    label: &str,
    icon_uri: &'static str,
    icon_bytes: &'static [u8],
    size: [f32; 2],
    icon_color: Option<Color32>,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let desired_w = if size[0] > 0.0 {
        size[0]
    } else {
        let approx = (label.chars().count() as f32) * 7.2 + 44.0;
        approx.max(82.0)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(desired_w, size[1]), sense);

    let (fill, border_col, text_col, i_col) = if !enabled {
        (p.disabled_bg, p.disabled_border, p.disabled_text, p.disabled_text)
    } else {
        let hov = hover_t(ui, resp.id, resp.hovered());
        let prs = ui.ctx().animate_bool_with_time(resp.id.with("prs"), resp.is_pointer_button_down_on(), 0.08);
        let bg = lerp_color(lerp_color(p.bg_surface, p.bg_subtle, hov), p.bg_hover, prs);
        (bg, p.border_strong, p.text_primary, icon_color.unwrap_or(p.text_muted))
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        fill,
        Stroke::new(1.0_f32, border_col),
        StrokeKind::Inside,
    );

    let icon_sz = 14.0;
    let gap = 6.0;
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(13.0),
        text_col,
    );
    let total_w = icon_sz + gap + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;

    let icon_rect = Rect::from_center_size(
        pos2(start_x + icon_sz * 0.5, rect.center().y),
        vec2(icon_sz, icon_sz),
    );
    paint_svg(ui, icon_uri, icon_bytes, icon_rect, i_col);

    ui.painter().galley(
        pos2(start_x + icon_sz + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        text_col,
    );

    resp
}

pub fn styled_text_input(
    ui: &mut Ui,
    p: Palette,
    id_salt: &str,
    text: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    mono: bool,
    password: bool,
    leading_icon: Option<(&'static str, &'static [u8])>,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let edit_id = ui.make_persistent_id(id_salt);
    let has_focus = ui.ctx().memory(|m| m.has_focus(edit_id));

    let border_col = if has_focus { p.accent } else { p.border_strong };
    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        p.bg_input,
        Stroke::new(1.0_f32, border_col),
        StrokeKind::Inside,
    );

    let left_pad = if let Some((uri, bytes)) = leading_icon {
        let icon_rect = Rect::from_center_size(
            pos2(rect.left() + 16.0, rect.center().y),
            vec2(14.0, 14.0),
        );
        paint_svg(ui, uri, bytes, icon_rect, p.text_muted);
        30.0
    } else {
        11.0
    };

    let font = if mono {
        FontId::monospace(12.5)
    } else {
        FontId::proportional(13.0)
    };
    let inner_rect = Rect::from_min_max(
        pos2(rect.left() + left_pad, rect.top() + 3.0),
        pos2(rect.right() - 10.0, rect.bottom() - 3.0),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.horizontal_centered(|ui| {
            let mut te = TextEdit::singleline(text)
                .id(edit_id)
                .frame(false)
                .font(font)
                .text_color(p.text_primary)
                .password(password)
                .desired_width(inner_rect.width());
            if !hint.is_empty() {
                te = te.hint_text(RichText::new(hint).color(p.text_muted));
            }
            ui.add(te)
        })
        .inner
    })
    .inner
}

pub fn toggle_switch(ui: &mut Ui, p: Palette, value: &mut bool) -> bool {
    let desired = vec2(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }

    let t = ui.ctx().animate_bool_with_time(resp.id, *value, 0.14);
    let track_fill = if *value {
        p.accent
    } else {
        lerp_color(p.switch_track, p.bg_hover, hover_t(ui, resp.id, resp.hovered()))
    };
    let border_col = if *value { p.accent } else { p.switch_border };
    let thumb_col = if *value { p.switch_thumb_active } else { p.switch_thumb };

    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(12), track_fill, Stroke::new(1.0_f32, border_col), StrokeKind::Inside);

    let thumb_r = 8.5_f32;
    let min_x = rect.left() + 3.5 + thumb_r;
    let max_x = rect.right() - 3.5 - thumb_r;
    let thumb_x = egui::lerp(min_x..=max_x, t);
    let center = pos2(thumb_x, rect.center().y);

    // 48-segment convex polygon ensures a perfectly smooth circular thumb at any DPI
    let steps = 48usize;
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let ang = (i as f32) * std::f32::consts::TAU / (steps as f32);
        pts.push(pos2(center.x + thumb_r * ang.cos(), center.y + thumb_r * ang.sin()));
    }
    painter.add(Shape::convex_polygon(pts, thumb_col, Stroke::NONE));

    resp.changed()
}

pub fn native_combo(
    ui: &mut Ui,
    p: Palette,
    id: Id,
    current: &str,
    options: &[(&str, &str)],
    width: f32,
    label_color: Option<Color32>,
) -> Option<String> {
    let mut chosen: Option<String> = None;
    let display = options
        .iter()
        .find(|(v, _)| *v == current)
        .map(|(_, l)| *l)
        .unwrap_or(if current.is_empty() { "—" } else { current });

    let open_id = id.with("open");
    let mut is_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(open_id).unwrap_or(false));

    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    if resp.clicked() {
        is_open = !is_open;
    }

    let bg = lerp_color(p.bg_surface, p.bg_subtle, hover_t(ui, resp.id, resp.hovered() || is_open));
    let stroke_col = if is_open { p.accent } else { p.border_strong };
    ui.painter().rect(rect, CornerRadius::same(6), bg, Stroke::new(1.0_f32, stroke_col), StrokeKind::Inside);

    let text_col = label_color.unwrap_or(if current.is_empty() { p.text_muted } else { p.text_primary });
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        display,
        FontId::proportional(13.0),
        text_col,
    );

    let chev_rect = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(14.0, 14.0));
    let angle = if is_open { std::f32::consts::PI } else { 0.0 };
    paint_svg_rotated(ui, "bytes://chevron-down.svg", CHEVRON_DOWN_SVG, chev_rect, p.text_muted, angle);

    if is_open {
        let popup_pos = pos2(rect.left(), rect.bottom() + 5.0);
        let area_resp = egui::Area::new(id.with("popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_width(width - 8.0);
                        for (val, label) in options {
                            let selected = *val == current && *val != "remove";
                            let is_remove = *val == "remove";
                            let col = if is_remove {
                                p.err
                            } else if selected {
                                p.accent
                            } else {
                                p.text_primary
                            };
                            let fill = if selected { p.accent_subtle } else { with_alpha(p.bg_subtle, 0.0) };
                            let (orect, btn) = ui.allocate_exact_size(vec2(width - 8.0, 28.0), Sense::click());
                            let ohov = hover_t(ui, btn.id, btn.hovered());
                            let ofill = lerp_color(fill, if selected { p.accent_subtle } else { p.bg_subtle }, ohov);
                            ui.painter().rect_filled(orect, CornerRadius::same(5), ofill);
                            ui.painter().text(orect.center(), Align2::CENTER_CENTER, *label, FontId::proportional(13.0), col);
                            if btn.clicked() {
                                chosen = Some((*val).to_string());
                                is_open = false;
                            }
                        }
                    });
            });

        if ui.ctx().input(|i| i.pointer.any_click())
            && !resp.hovered()
            && !area_resp.response.hovered()
        {
            is_open = false;
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));
    chosen
}

pub fn setting_row(
    ui: &mut Ui,
    p: Palette,
    row_width: f32,
    title: &str,
    desc: Option<&str>,
    debug_key: Option<&str>,
    debug: bool,
    is_last: bool,
    right: impl FnOnce(&mut Ui),
) {
    setting_row_warn(ui, p, row_width, title, desc, None, debug_key, debug, is_last, right)
}

/// Như `setting_row`, thêm một dòng cảnh báo màu cam, chữ mờ (dưới mô tả).
pub fn setting_row_warn(
    ui: &mut Ui,
    p: Palette,
    row_width: f32,
    title: &str,
    desc: Option<&str>,
    warn: Option<&str>,
    debug_key: Option<&str>,
    debug: bool,
    is_last: bool,
    right: impl FnOnce(&mut Ui),
) {
    let inner_w = (row_width - 40.0).max(120.0);
    let label_max_w = (row_width - 300.0).max(160.0);
    let has_subtitle = desc.is_some() || warn.is_some() || (debug && debug_key.is_some());

    let resp = Frame::new()
        .inner_margin(Margin::symmetric(20, 14))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                if has_subtitle {
                    ui.vertical(|ui| {
                        ui.set_max_width(label_max_w);
                        ui.label(RichText::new(title).size(13.5).strong().color(p.text_primary));
                        if let Some(d) = desc {
                            ui.label(RichText::new(d).size(12.0).color(p.text_muted));
                        }
                        if let Some(w) = warn {
                            ui.label(RichText::new(w).size(12.0).color(super::theme::with_alpha(p.warn_low, 0.75)));
                        }
                        if debug {
                            if let Some(k) = debug_key {
                                ui.label(RichText::new(k).size(11.5).monospace().color(p.text_muted));
                            }
                        }
                    });
                } else {
                    ui.allocate_ui_with_layout(
                        vec2(label_max_w, 34.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(egui::Label::new(
                                RichText::new(title).size(13.5).strong().color(p.text_primary),
                            ));
                        },
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.set_min_height(34.0);
                    right(ui);
                });
            });
        })
        .response;

    if !is_last {
        let r = resp.rect;
        ui.painter().line_segment(
            [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
            Stroke::new(1.0_f32, p.border),
        );
    }
}
