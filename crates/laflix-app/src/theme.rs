use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Shape, Stroke, TextureHandle, Vec2,
};

// Netflix-inspired palette used across the native interface.
pub const PAGE: Color32 = Color32::from_rgb(20, 20, 20);
pub const SURFACE: Color32 = Color32::from_rgb(24, 24, 24);
pub const SURFACE_3: Color32 = Color32::from_rgb(44, 44, 44);
pub const TEXT: Color32 = Color32::from_rgb(255, 255, 255);
pub const COPY: Color32 = Color32::from_rgb(229, 229, 229);
pub const MUTED: Color32 = Color32::from_rgb(179, 179, 179);
pub const DIM: Color32 = Color32::from_rgb(146, 146, 146);
pub const ACCENT: Color32 = Color32::from_rgb(229, 9, 20);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(246, 18, 29);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(158, 8, 16);
pub const GREEN: Color32 = Color32::from_rgb(70, 211, 105);
pub const ERROR: Color32 = Color32::from_rgb(255, 138, 138);

const ARCHIVO_BLACK: &[u8] = include_bytes!("../assets/fonts/ArchivoBlack-Regular.ttf");
const INTER_VARIABLE: &[u8] = include_bytes!("../assets/fonts/Inter-Variable.ttf");

pub fn heading_family() -> FontFamily {
    FontFamily::Name("heading".into())
}

pub fn heading_font(size: f32) -> FontId {
    FontId::new(size, heading_family())
}

pub fn body_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter".to_owned(),
        Arc::new(FontData::from_static(INTER_VARIABLE)),
    );
    fonts.font_data.insert(
        "archivo_black".to_owned(),
        Arc::new(FontData::from_static(ARCHIVO_BLACK)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    fonts.families.insert(
        heading_family(),
        vec!["archivo_black".to_owned(), "inter".to_owned()],
    );
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(15.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(14.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(egui::TextStyle::Heading, heading_font(28.0));
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        );

        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(14.0, 8.0);
        style.spacing.interact_size.y = 32.0;

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = PAGE;
        visuals.window_fill = SURFACE;
        visuals.faint_bg_color = SURFACE;
        visuals.extreme_bg_color = Color32::from_rgb(18, 18, 18);
        visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(52, 52, 52));
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.hyperlink_color = ACCENT;
        visuals.error_fg_color = ERROR;

        visuals.widgets.noninteractive.bg_fill = SURFACE;
        visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(46, 46, 46));
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, COPY);

        visuals.widgets.inactive.bg_fill = Color32::from_rgb(40, 40, 40);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 40, 40);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(60, 60, 60));
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

        visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 58, 58);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(58, 58, 58);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(96, 96, 96));
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

        visuals.widgets.active.bg_fill = Color32::from_rgb(74, 74, 74);
        visuals.widgets.active.weak_bg_fill = Color32::from_rgb(74, 74, 74);
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, Color32::from_rgb(110, 110, 110));
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.active.corner_radius = CornerRadius::same(4);

        visuals.widgets.open.bg_fill = SURFACE_3;
        visuals.widgets.open.weak_bg_fill = SURFACE_3;
        visuals.widgets.open.corner_radius = CornerRadius::same(4);

        style.visuals = visuals;
    });
}

pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

pub fn ease_out(t: f32) -> f32 {
    let t = clamp01(t);
    1.0 - (1.0 - t).powi(3)
}

pub fn alpha(color: Color32, a: f32) -> Color32 {
    let a = clamp01(a);
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (a * color.a() as f32) as u8,
    )
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = clamp01(t);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

pub fn truncate(text: &str, max_chars: usize) -> String {
    let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max_chars {
        clean
    } else {
        let mut out: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn fmt_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    let total = seconds as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// True per-vertex gradient mesh — smooth, no strip banding.
pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(Pos2::new(rect.left(), rect.top()), top);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.top()), top);
    mesh.colored_vertex(Pos2::new(rect.left(), rect.bottom()), bottom);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.bottom()), bottom);
    mesh.indices.extend_from_slice(&[0, 2, 1, 1, 2, 3]);
    painter.add(Shape::mesh(mesh));
}

pub fn horizontal_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(Pos2::new(rect.left(), rect.top()), left);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.top()), right);
    mesh.colored_vertex(Pos2::new(rect.left(), rect.bottom()), left);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.bottom()), right);
    mesh.indices.extend_from_slice(&[0, 2, 1, 1, 2, 3]);
    painter.add(Shape::mesh(mesh));
}

/// UV rect that crops an image to cover `target` without distortion.
pub fn cover_uv(tex_size: Vec2, target: Rect) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || target.width() <= 0.0 || target.height() <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let target_aspect = target.width() / target.height();
    if tex_aspect > target_aspect {
        let w = target_aspect / tex_aspect;
        let x = (1.0 - w) * 0.5;
        Rect::from_min_max(Pos2::new(x, 0.0), Pos2::new(x + w, 1.0))
    } else {
        let h = tex_aspect / target_aspect;
        let y = (1.0 - h) * 0.35;
        Rect::from_min_max(Pos2::new(0.0, y), Pos2::new(1.0, y + h))
    }
}

pub fn paint_cover(painter: &Painter, texture: &TextureHandle, rect: Rect, tint: Color32) {
    let uv = cover_uv(texture.resolution_vec2(), rect);
    painter.image(texture.id(), rect, uv, tint);
}

pub fn paint_logo_mark(painter: &Painter, rect: Rect, opacity: f32) {
    let o = clamp01(opacity);
    let radius = CornerRadius::same((rect.width() * 0.22).round().clamp(1.0, 255.0) as u8);
    painter.rect_filled(rect, radius, alpha(ACCENT, o));

    let fold = rect.width() * 0.29;
    let triangle = vec![
        Pos2::new(rect.right() - fold, rect.top()),
        Pos2::new(rect.right(), rect.top() + fold),
        Pos2::new(rect.right() - fold, rect.top() + fold),
    ];
    painter.add(Shape::convex_polygon(
        triangle,
        alpha(ACCENT_DEEP, o),
        Stroke::new(
            rect.width() * 0.012,
            alpha(Color32::from_rgb(125, 6, 12), o),
        ),
    ));

    let left = rect.left() + rect.width() * 0.21;
    let top = rect.top() + rect.height() * 0.23;
    let stem = Rect::from_min_size(
        Pos2::new(left, top),
        Vec2::new(rect.width() * 0.32, rect.height() * 0.55),
    );
    let foot = Rect::from_min_size(
        Pos2::new(left, rect.top() + rect.height() * 0.55),
        Vec2::new(rect.width() * 0.57, rect.height() * 0.23),
    );
    painter.rect_filled(stem, 0.0, alpha(Color32::WHITE, o));
    painter.rect_filled(foot, 0.0, alpha(Color32::WHITE, o));
}

pub fn paint_spinner(painter: &Painter, center: Pos2, radius: f32, time: f64, color: Color32) {
    let segments = 10;
    let rotation = (time * 2.6) % (std::f32::consts::TAU as f64);
    for i in 0..segments {
        let t = i as f32 / segments as f32;
        let angle = i as f64 * std::f64::consts::TAU / segments as f64 + rotation;
        let pos = Pos2::new(
            center.x + (angle.cos() as f32) * radius,
            center.y + (angle.sin() as f32) * radius,
        );
        let arc_radius = radius * 0.55;
        let stroke = Stroke::new(radius * 0.22, alpha(color, 0.15 + 0.85 * t));
        let a0 = angle as f32;
        let a1 = a0 + 0.35;
        let p0 = Pos2::new(pos.x + a0.cos() * arc_radius * 0.0, pos.y);
        let _ = p0;
        let arc_points: Vec<Pos2> = (0..4)
            .map(|k| {
                let a = a0 + (a1 - a0) * (k as f32 / 3.0);
                Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
            })
            .collect();
        for pair in arc_points.windows(2) {
            painter.line_segment([pair[0], pair[1]], stroke);
        }
    }
}

// ---- vector icons ----------------------------------------------------------

pub fn icon_play(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.92;
    let w = size * 0.8;
    let tri = vec![
        Pos2::new(center.x - w * 0.34, center.y - h * 0.5),
        Pos2::new(center.x + w * 0.62, center.y),
        Pos2::new(center.x - w * 0.34, center.y + h * 0.5),
    ];
    painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
}

pub fn icon_pause(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let bar_w = size * 0.24;
    let bar_h = size * 0.86;
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(center.x - size * 0.22, center.y),
            Vec2::new(bar_w, bar_h),
        ),
        CornerRadius::same(1),
        color,
    );
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(center.x + size * 0.22, center.y),
            Vec2::new(bar_w, bar_h),
        ),
        CornerRadius::same(1),
        color,
    );
}

pub fn icon_plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.42;
    let stroke = Stroke::new(size * 0.15, color);
    painter.line_segment(
        [
            Pos2::new(center.x - half, center.y),
            Pos2::new(center.x + half, center.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - half),
            Pos2::new(center.x, center.y + half),
        ],
        stroke,
    );
}

pub fn icon_check(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(size * 0.15, color);
    let p0 = Pos2::new(center.x - size * 0.4, center.y + size * 0.02);
    let p1 = Pos2::new(center.x - size * 0.1, center.y + size * 0.32);
    let p2 = Pos2::new(center.x + size * 0.44, center.y - size * 0.3);
    painter.line_segment([p0, p1], stroke);
    painter.line_segment([p1, p2], stroke);
}

pub fn icon_info(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let radius = size * 0.46;
    painter.circle_stroke(center, radius, Stroke::new(size * 0.1, color));
    painter.circle_filled(
        Pos2::new(center.x, center.y - radius * 0.42),
        size * 0.075,
        color,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - radius * 0.05),
            Pos2::new(center.x, center.y + radius * 0.48),
        ],
        Stroke::new(size * 0.11, color),
    );
}

pub fn icon_close(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.38;
    let stroke = Stroke::new(size * 0.13, color);
    painter.line_segment(
        [
            Pos2::new(center.x - half, center.y - half),
            Pos2::new(center.x + half, center.y + half),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + half, center.y - half),
            Pos2::new(center.x - half, center.y + half),
        ],
        stroke,
    );
}

pub fn icon_search(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let radius = size * 0.3;
    let c = Pos2::new(center.x - size * 0.08, center.y - size * 0.08);
    painter.circle_stroke(c, radius, Stroke::new(size * 0.13, color));
    painter.line_segment(
        [
            Pos2::new(c.x + radius * 0.72, c.y + radius * 0.72),
            Pos2::new(center.x + size * 0.44, center.y + size * 0.44),
        ],
        Stroke::new(size * 0.15, color),
    );
}

pub fn icon_chevron(painter: &Painter, center: Pos2, size: f32, left: bool, color: Color32) {
    let dir = if left { -1.0 } else { 1.0 };
    let top = Pos2::new(center.x - dir * size * 0.18, center.y - size * 0.42);
    let mid = Pos2::new(center.x + dir * size * 0.22, center.y);
    let bot = Pos2::new(center.x - dir * size * 0.18, center.y + size * 0.42);
    let stroke = Stroke::new(size * 0.16, color);
    painter.line_segment([top, mid], stroke);
    painter.line_segment([mid, bot], stroke);
}

pub fn icon_star(painter: &Painter, center: Pos2, size: f32, color: Color32, filled: bool) {
    let mut points = Vec::with_capacity(10);
    let outer = size * 0.48;
    let inner = size * 0.21;
    for i in 0..10 {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { outer } else { inner };
        points.push(Pos2::new(
            center.x + angle.cos() * r,
            center.y + angle.sin() * r,
        ));
    }
    if filled {
        painter.add(Shape::convex_polygon(
            points,
            color,
            Stroke::new(size * 0.06, color),
        ));
    } else {
        for i in 0..10 {
            painter.line_segment(
                [points[i], points[(i + 1) % 10]],
                Stroke::new(size * 0.09, color),
            );
        }
    }
}

pub fn icon_rotate(painter: &Painter, center: Pos2, size: f32, forward: bool, color: Color32) {
    let radius = size * 0.34;
    let stroke = Stroke::new(size * 0.13, color);
    let start = if forward { -2.45f32 } else { -0.7f32 };
    let sweep = if forward { 2.4f32 } else { -2.4f32 };
    let steps = 14;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + sweep * (i as f32 / steps as f32);
        points.push(Pos2::new(
            center.x + a.cos() * radius,
            center.y + a.sin() * radius,
        ));
    }
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], stroke);
    }
    let tip = points[0];
    let dir = if forward { 1.0 } else { -1.0 };
    let arrow = vec![
        Pos2::new(tip.x - dir * size * 0.28, tip.y - size * 0.02),
        Pos2::new(tip.x + dir * size * 0.04, tip.y - size * 0.18),
        Pos2::new(tip.x + dir * size * 0.0, tip.y + size * 0.2),
    ];
    painter.add(Shape::convex_polygon(arrow, color, Stroke::NONE));
}

pub fn icon_download(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(size * 0.11, color);
    let half = size * 0.28;
    let top = center.y - size * 0.38;
    let bottom = center.y + size * 0.16;
    painter.line_segment(
        [Pos2::new(center.x, top), Pos2::new(center.x, bottom)],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - half * 0.72, bottom - half * 0.65),
            Pos2::new(center.x, bottom),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + half * 0.72, bottom - half * 0.65),
            Pos2::new(center.x, bottom),
        ],
        stroke,
    );
    let tray_y = center.y + size * 0.34;
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.36, tray_y - size * 0.1),
            Pos2::new(center.x - size * 0.36, tray_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.36, tray_y),
            Pos2::new(center.x + size * 0.36, tray_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + size * 0.36, tray_y),
            Pos2::new(center.x + size * 0.36, tray_y - size * 0.1),
        ],
        stroke,
    );
}

pub fn icon_upload(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(size * 0.11, color);
    let half = size * 0.28;
    let top = center.y - size * 0.24;
    let bottom = center.y + size * 0.2;
    painter.line_segment(
        [Pos2::new(center.x, bottom), Pos2::new(center.x, top)],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - half * 0.72, top + half * 0.65),
            Pos2::new(center.x, top),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + half * 0.72, top + half * 0.65),
            Pos2::new(center.x, top),
        ],
        stroke,
    );
    let tray_y = center.y + size * 0.36;
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.36, tray_y - size * 0.08),
            Pos2::new(center.x - size * 0.36, tray_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.36, tray_y),
            Pos2::new(center.x + size * 0.36, tray_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + size * 0.36, tray_y),
            Pos2::new(center.x + size * 0.36, tray_y - size * 0.08),
        ],
        stroke,
    );
}

pub fn icon_reset(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    icon_rotate(painter, center, size, true, color);
}

pub fn icon_volume(painter: &Painter, center: Pos2, size: f32, muted: bool, color: Color32) {
    let stroke = Stroke::new(size * 0.11, color);
    let sp = size * 0.28;
    let speaker = vec![
        Pos2::new(center.x - size * 0.46, center.y - sp * 0.55),
        Pos2::new(center.x - size * 0.24, center.y - sp * 0.55),
        Pos2::new(center.x + size * 0.06, center.y - size * 0.42),
        Pos2::new(center.x + size * 0.06, center.y + size * 0.42),
        Pos2::new(center.x - size * 0.24, center.y + sp * 0.55),
        Pos2::new(center.x - size * 0.46, center.y + sp * 0.55),
    ];
    painter.add(Shape::convex_polygon(speaker, color, Stroke::NONE));
    if muted {
        let half = size * 0.17;
        let c = Pos2::new(center.x + size * 0.26, center.y);
        painter.line_segment(
            [
                Pos2::new(c.x - half, c.y - half),
                Pos2::new(c.x + half, c.y + half),
            ],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(c.x + half, c.y - half),
                Pos2::new(c.x - half, c.y + half),
            ],
            stroke,
        );
    } else {
        for radius in [size * 0.2, size * 0.36] {
            let c = Pos2::new(center.x + size * 0.08, center.y);
            let arc: Vec<Pos2> = (0..7)
                .map(|i| {
                    let a = -0.9 + 1.8 * (i as f32 / 6.0);
                    Pos2::new(c.x + a.cos() * radius, c.y + a.sin() * radius)
                })
                .collect();
            for pair in arc.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
    }
}

pub fn icon_fullscreen(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.38;
    let corner = size * 0.18;
    let stroke = Stroke::new(size * 0.12, color);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let p = Pos2::new(center.x + sx * half, center.y + sy * half);
        painter.line_segment([p, Pos2::new(p.x - sx * corner, p.y)], stroke);
        painter.line_segment([p, Pos2::new(p.x, p.y - sy * corner)], stroke);
    }
}

pub fn icon_back(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(size * 0.13, color);
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.34, center.y),
            Pos2::new(center.x + size * 0.36, center.y),
        ],
        stroke,
    );
    let p1 = Pos2::new(center.x - size * 0.06, center.y - size * 0.3);
    let p2 = Pos2::new(center.x - size * 0.06, center.y + size * 0.3);
    painter.line_segment([p1, Pos2::new(center.x - size * 0.36, center.y)], stroke);
    painter.line_segment([p2, Pos2::new(center.x - size * 0.36, center.y)], stroke);
}

pub fn icon_trash(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(size * 0.1, color);
    let w = size * 0.32;
    let top = center.y - size * 0.3;
    let bottom = center.y + size * 0.36;
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.42, top),
            Pos2::new(center.x + size * 0.42, top),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - size * 0.16, top - size * 0.1),
            Pos2::new(center.x + size * 0.16, top - size * 0.1),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - w, top + size * 0.1),
            Pos2::new(center.x - w * 0.82, bottom),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + w, top + size * 0.1),
            Pos2::new(center.x + w * 0.82, bottom),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - w * 0.82, bottom),
            Pos2::new(center.x + w * 0.82, bottom),
        ],
        stroke,
    );
}

pub fn paint_wordmark(painter: &Painter, pos: Pos2, size: f32, opacity: f32) -> f32 {
    let font = heading_font(size);
    let g1 = painter.layout_no_wrap("LAFL".into(), font.clone(), alpha(TEXT, opacity));
    let w1 = g1.size().x;
    painter.galley(pos, g1, alpha(TEXT, opacity));
    let g2 = painter.layout_no_wrap("I".into(), font.clone(), alpha(ACCENT, opacity));
    let w2 = g2.size().x;
    painter.galley(Pos2::new(pos.x + w1, pos.y), g2, alpha(ACCENT, opacity));
    let g3 = painter.layout_no_wrap("X".into(), font, alpha(TEXT, opacity));
    let w3 = g3.size().x;
    painter.galley(Pos2::new(pos.x + w1 + w2, pos.y), g3, alpha(TEXT, opacity));
    w1 + w2 + w3
}
