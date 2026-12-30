use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Info,
    Plus,
    Check,
    Star,
    Back,
    Close,
    Search,
    ChevronLeft,
    ChevronRight,
    RotateBack,
    RotateForward,
    Volume,
    VolumeMute,
    Fullscreen,
    Trash,
    Download,
    Upload,
    Reset,
}

pub fn paint_icon(
    painter: &Painter,
    center: Pos2,
    size: f32,
    icon: Icon,
    color: Color32,
    filled_star: bool,
) {
    match icon {
        Icon::Play => theme::icon_play(painter, center, size, color),
        Icon::Pause => theme::icon_pause(painter, center, size, color),
        Icon::Info => theme::icon_info(painter, center, size, color),
        Icon::Plus => theme::icon_plus(painter, center, size, color),
        Icon::Check => theme::icon_check(painter, center, size, color),
        Icon::Star => theme::icon_star(painter, center, size, color, filled_star),
        Icon::Back => theme::icon_back(painter, center, size, color),
        Icon::Close => theme::icon_close(painter, center, size, color),
        Icon::Search => theme::icon_search(painter, center, size, color),
        Icon::ChevronLeft => theme::icon_chevron(painter, center, size, true, color),
        Icon::ChevronRight => theme::icon_chevron(painter, center, size, false, color),
        Icon::RotateBack => theme::icon_rotate(painter, center, size, false, color),
        Icon::RotateForward => theme::icon_rotate(painter, center, size, true, color),
        Icon::Volume => theme::icon_volume(painter, center, size, false, color),
        Icon::VolumeMute => theme::icon_volume(painter, center, size, true, color),
        Icon::Fullscreen => theme::icon_fullscreen(painter, center, size, color),
        Icon::Trash => theme::icon_trash(painter, center, size, color),
        Icon::Download => theme::icon_download(painter, center, size, color),
        Icon::Upload => theme::icon_upload(painter, center, size, color),
        Icon::Reset => theme::icon_reset(painter, center, size, color),
    }
}

fn text_galley(ui: &Ui, text: &str, font: FontId, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), font, color)
}

pub fn light_button(ui: &mut Ui, label: &str, large: bool, icon: Option<Icon>) -> bool {
    button_impl(ui, label, large, icon, ButtonKind::Light)
}

pub fn glass_button(ui: &mut Ui, label: &str, large: bool, icon: Option<Icon>) -> bool {
    button_impl(ui, label, large, icon, ButtonKind::Glass)
}

/// Destructive action: red fill with stronger hover, same footprint as glass_button.
pub fn danger_button(ui: &mut Ui, label: &str, icon: Option<Icon>) -> bool {
    button_impl(ui, label, false, icon, ButtonKind::Danger)
}

enum ButtonKind {
    Light,
    Glass,
    Danger,
}

fn button_impl(
    ui: &mut Ui,
    label: &str,
    large: bool,
    icon: Option<Icon>,
    kind: ButtonKind,
) -> bool {
    let font_size = if large { 17.0 } else { 14.5 };
    let font = theme::body_font(font_size);
    let base_color = match kind {
        ButtonKind::Light => Color32::BLACK,
        ButtonKind::Glass | ButtonKind::Danger => Color32::WHITE,
    };
    let galley = text_galley(ui, label, font, base_color);
    let icon_size = if large { 21.0 } else { 16.0 };
    let gap = if icon.is_some() { 9.0 } else { 0.0 };
    let pad_x = if large { 30.0 } else { 21.0 };
    let height = if large { 48.0 } else { 38.0 };
    let width = (pad_x * 2.0 + galley.size().x + icon_size * (icon.is_some() as i32 as f32) + gap)
        .max(if large { 104.0 } else { 74.0 });
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let id = response.id.with("btn");
    let hover = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered(), 0.12);
    let press = if response.is_pointer_button_down_on() {
        0.96
    } else {
        1.0
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * press);
    let fill = match kind {
        ButtonKind::Light => theme::mix(Color32::WHITE, Color32::from_rgb(209, 209, 209), hover),
        ButtonKind::Glass => theme::mix(
            Color32::from_rgba_unmultiplied(109, 109, 110, 178),
            Color32::from_rgba_unmultiplied(109, 109, 110, 128),
            hover,
        ),
        ButtonKind::Danger => theme::mix(
            Color32::from_rgb(178, 22, 32),
            Color32::from_rgb(229, 9, 20),
            hover,
        ),
    };
    ui.painter()
        .rect_filled(draw_rect, CornerRadius::same(4), fill);
    let text_color = if response.enabled() {
        base_color
    } else {
        theme::alpha(base_color, 0.5)
    };
    let total_w = galley.size().x + icon_size * (icon.is_some() as i32 as f32) + gap;
    let mut x = draw_rect.center().x - total_w * 0.5;
    if let Some(icon) = icon {
        paint_icon(
            ui.painter(),
            Pos2::new(x + icon_size * 0.5, draw_rect.center().y),
            icon_size,
            icon,
            text_color,
            true,
        );
        x += icon_size + gap;
    }
    ui.painter().galley(
        Pos2::new(x, draw_rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

pub fn round_icon_button(
    ui: &mut Ui,
    size: f32,
    icon: Icon,
    style: RoundStyle,
    tooltip: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("round"), response.hovered(), 0.14);
    let center = rect.center();
    let radius = size * 0.5;
    let (bg, border, fg) = match style {
        RoundStyle::White => (
            theme::mix(Color32::WHITE, Color32::from_rgb(209, 209, 209), hover),
            theme::mix(Color32::WHITE, Color32::from_rgb(209, 209, 209), hover),
            Color32::BLACK,
        ),
        RoundStyle::Glass => (
            theme::mix(
                Color32::from_rgba_unmultiplied(20, 20, 20, 150),
                Color32::from_rgba_unmultiplied(52, 52, 52, 220),
                hover,
            ),
            theme::mix(
                Color32::from_rgba_unmultiplied(255, 255, 255, 120),
                Color32::WHITE,
                hover,
            ),
            Color32::WHITE,
        ),
        RoundStyle::Active => (
            theme::mix(Color32::WHITE, Color32::from_rgb(225, 225, 225), hover),
            Color32::WHITE,
            Color32::BLACK,
        ),
        RoundStyle::Danger => (
            theme::mix(
                Color32::from_rgba_unmultiplied(30, 30, 30, 140),
                Color32::from_rgba_unmultiplied(120, 25, 30, 200),
                hover,
            ),
            theme::mix(
                Color32::from_rgba_unmultiplied(255, 255, 255, 32),
                Color32::from_rgb(255, 120, 120),
                hover,
            ),
            theme::mix(theme::MUTED, Color32::from_rgb(255, 120, 120), hover),
        ),
    };
    let painter = ui.painter();
    painter.circle_filled(center, radius, bg);
    painter.circle_stroke(center, radius - 0.5, Stroke::new(1.0, border));
    paint_icon(
        painter,
        center,
        size * 0.48,
        icon,
        fg,
        style == RoundStyle::Active,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RoundStyle {
    White,
    Glass,
    Active,
    Danger,
}

pub fn nav_link(ui: &mut Ui, label: &str, active: bool) -> bool {
    let font = theme::body_font(14.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(galley.size().x, 30.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("nav-hover"),
        response.hovered() || active,
        0.18,
    );
    let color = theme::mix(Color32::from_rgb(179, 179, 179), Color32::WHITE, hover);
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if active {
        let underline = ui
            .ctx()
            .animate_bool_with_time(response.id.with("nav-active"), true, 0.22);
        let width = rect.width() * underline;
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.bottom() - 3.0),
                Vec2::new(width, 2.0),
            ),
            CornerRadius::same(1),
            theme::ACCENT,
        );
    }
    if response.hovered() || active {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

pub fn switch(ui: &mut Ui, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(42.0, 24.0), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("switch"), on, 0.2);
    let bg = theme::mix(Color32::from_rgb(58, 58, 58), theme::ACCENT, t);
    let border = theme::mix(Color32::from_rgb(92, 92, 92), theme::ACCENT, t);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let thumb_x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    painter.circle_filled(
        Pos2::new(thumb_x, rect.center().y),
        9.0,
        theme::mix(Color32::from_rgb(230, 230, 230), Color32::WHITE, t),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

pub fn search_field(ui: &mut Ui, value: &mut String, width: f32, id_salt: &str) -> bool {
    let desired_height = 58.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, desired_height), Sense::hover());
    let response = ui.interact(rect, Id::unique((id_salt, "field")), Sense::click());
    let input_id = Id::unique((id_salt, "input"));
    let focused = ui.memory(|m| m.has_focus(input_id));
    let hovered = response.hovered();
    let border = if focused {
        Color32::from_rgba_unmultiplied(255, 255, 255, 170)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 70)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 42)
    };
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        if focused {
            Color32::from_rgb(32, 32, 32)
        } else {
            Color32::from_rgb(27, 27, 27)
        },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    paint_icon(
        painter,
        Pos2::new(rect.left() + 26.0, rect.center().y),
        22.0,
        Icon::Search,
        theme::MUTED,
        false,
    );
    let mut changed = false;
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 48.0, rect.top()),
        Pos2::new(rect.right() - 50.0, rect.bottom()),
    );
    let input_id = Id::unique((id_salt, "input"));
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(text_rect.shrink2(Vec2::new(0.0, 10.0))),
        |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let edit = egui::TextEdit::singleline(value)
                    .id(input_id)
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .inner_margin(egui::Margin::same(0)),
                    )
                    .hint_text(RichText::new("Search movies, series, titles…").color(theme::DIM))
                    .font(theme::body_font(20.0))
                    .desired_width(f32::INFINITY);
                let response = ui.add(edit);
                changed = response.changed();
                if response.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && !value.trim().is_empty()
                {
                    changed = true;
                }
            });
        },
    );
    if response.clicked() && !focused {
        ui.memory_mut(|m| m.request_focus(input_id));
    }
    if focused && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.memory_mut(|m| m.surrender_focus(input_id));
    }
    if !value.is_empty() {
        let close_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 28.0, rect.center().y),
            Vec2::splat(34.0),
        );
        let close_resp = ui.interact(close_rect, Id::unique((id_salt, "clear")), Sense::click());
        let close_hover =
            ui.ctx()
                .animate_bool_with_time(close_resp.id.with("h"), close_resp.hovered(), 0.12);
        ui.painter().circle_filled(
            close_rect.center(),
            16.0,
            theme::alpha(Color32::WHITE, 0.12 * close_hover),
        );
        paint_icon(
            ui.painter(),
            close_rect.center(),
            17.0,
            Icon::Close,
            theme::mix(theme::MUTED, Color32::WHITE, close_hover),
            false,
        );
        if close_resp.clicked() {
            value.clear();
            changed = true;
        }
    }
    changed
}

/// Custom red slider. Returns true when the value changed.
pub fn red_slider(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    width: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click_and_drag());
    let enabled = ui.is_enabled();
    let min = *range.start();
    let max = *range.end();
    let mut changed = false;
    if enabled && (response.dragged() || response.clicked()) {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            let new_value = min + (max - min) * t;
            if (new_value - *value).abs() > f32::EPSILON {
                *value = new_value;
                changed = true;
            }
        }
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || response.dragged(),
        0.15,
    );
    let t = ((*value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0);
    let track_h = 3.0 + 2.0 * hover;
    let track = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - track_h * 0.5),
        Vec2::new(rect.width(), track_h),
    );
    let painter = ui.painter();
    painter.rect_filled(
        track,
        CornerRadius::same(3),
        theme::alpha(Color32::WHITE, if enabled { 0.28 } else { 0.15 }),
    );
    let filled_w = track.width() * t;
    if filled_w > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(track.min, Vec2::new(filled_w, track_h)),
            CornerRadius::same(3),
            if enabled {
                theme::ACCENT
            } else {
                theme::ACCENT_DEEP
            },
        );
    }
    let thumb = Pos2::new(track.left() + filled_w, rect.center().y);
    painter.circle_filled(thumb, 6.0, Color32::WHITE);
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    changed
}

/// Compact toggle pill used for filters/sorts across pages and dialogs.
pub fn choice_chip(ui: &mut Ui, label: &str, active: bool) -> bool {
    let font = theme::body_font(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new((galley.size().x + 22.0).max(46.0), 30.0),
        Sense::click(),
    );
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("choice"), response.hovered(), 0.12);
    let (bg, fg) = if active {
        (
            theme::mix(Color32::WHITE, Color32::from_rgb(220, 220, 220), hover),
            Color32::BLACK,
        )
    } else {
        (
            theme::mix(
                Color32::from_rgba_unmultiplied(38, 38, 38, 235),
                Color32::from_rgba_unmultiplied(58, 58, 58, 245),
                hover,
            ),
            theme::mix(theme::MUTED, Color32::WHITE, hover),
        )
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    if !active {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)),
            StrokeKind::Inside,
        );
    }
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

pub fn skeleton(ui: &mut Ui, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let time = ui.input(|i| i.time) as f32;
    let shimmer = ((time * 1.1).sin() * 0.5 + 0.5) * 0.12 + 0.12;
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(27, 27, 27));
    let stripe_w = rect.width() * 0.45;
    let x = rect.left() + (rect.width() + stripe_w) * ((time * 0.35) % 1.0) - stripe_w;
    let stripe = Rect::from_min_max(
        Pos2::new(x.max(rect.left()), rect.top()),
        Pos2::new((x + stripe_w).min(rect.right()), rect.bottom()),
    );
    if stripe.width() > 0.0 {
        painter.rect_filled(
            stripe,
            CornerRadius::same(4),
            theme::alpha(Color32::WHITE, shimmer),
        );
    }
    ui.ctx().request_repaint();
}

pub fn spinner(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    theme::paint_spinner(
        ui.painter(),
        rect.center(),
        size * 0.42,
        ui.input(|i| i.time),
        Color32::WHITE,
    );
    ui.ctx().request_repaint();
}
