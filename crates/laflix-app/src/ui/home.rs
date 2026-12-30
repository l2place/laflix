use std::collections::HashMap;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, Vec2,
};

use crate::app::{
    catalog_key, media_type_label, HoverSignal, ImageKind, LaflixApp, LoadState, Page,
};
use crate::theme;
use crate::ui::widgets::{self, paint_icon, Icon};
use laflix_core::models::MetaPreview;

pub(crate) struct CarouselResult {
    pub clicked: Option<MetaPreview>,
    pub hover: Option<HoverSignal>,
    pub scroll_delta: f32,
    pub max_scroll: f32,
}

pub(crate) struct GridResult {
    pub clicked: Option<MetaPreview>,
}

impl LaflixApp {
    pub(crate) fn view_home(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, dt: f32) {
        if self.addons.is_empty() {
            self.view_onboarding(ui, ctx, now);
            return;
        }

        // Request textures up front so the paint closures only need immutable borrows.
        // Queue order matches visual priority: hero art, Continue Watching posters,
        // then catalog rows in display order. Disk-cache hits skip the network queue.
        let hero_items = self.hero_items.clone();
        for item in &hero_items {
            if let Some(url) = &item.background {
                self.ensure_image(ctx, url, ImageKind::Backdrop);
            }
            if let Some(url) = &item.poster {
                self.ensure_image(ctx, url, ImageKind::Poster);
            }
        }
        let mut poster_urls = Vec::new();
        for entry in &self.progress {
            if let Some(url) = &entry.poster {
                poster_urls.push(url.clone());
            }
        }
        for row in &self.home_rows {
            if let Some(LoadState::Ready(items)) = self.catalogs.get(&row.key) {
                for item in items.iter().take(crate::app::ROW_PREFETCH_POSTERS) {
                    if let Some(url) = &item.poster {
                        poster_urls.push(url.clone());
                    }
                }
            }
        }
        for url in poster_urls {
            self.ensure_image(ctx, &url, ImageKind::Poster);
        }

        let screen_w = ui.available_width();
        let output = egui::ScrollArea::vertical()
            .id_salt(("home-scroll", self.page_nonce))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.home_content(ui, ctx, now, dt, screen_w);
            });
        self.scroll_offset = output.state.clamped_offset().y;
    }

    fn home_content(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, dt: f32, screen_w: f32) {
        let _ = dt;
        let margin = (screen_w * 0.04).clamp(24.0, 72.0);

        if !self.hero_items.is_empty() {
            self.render_hero(ui, ctx, now, margin);
        } else if !self.addons.is_empty() {
            let screen_h = ctx.content_rect().height();
            let hero_h = (screen_h * 0.62).clamp(280.0, 470.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(screen_w, hero_h), Sense::hover());
            let painter = ui.painter();
            theme::vertical_gradient(painter, rect, Color32::from_rgb(24, 8, 10), theme::PAGE);
            let has_rows = !self.home_rows.is_empty();
            if !has_rows {
                let text = if self.enabled_addons().is_empty() {
                    "Enable or install an add-on to populate Home."
                } else {
                    "Your add-ons do not expose any catalogs yet."
                };
                painter.text(
                    Pos2::new(rect.center().x, rect.center().y),
                    Align2::CENTER_CENTER,
                    text,
                    theme::body_font(16.0),
                    theme::MUTED,
                );
            }
        }

        // Continue Watching row
        let continue_items: Vec<MetaPreview> = self
            .progress
            .iter()
            .filter(|entry| entry.position_seconds > 5.0)
            .map(Self::preview_for_progress)
            .collect();
        let continue_progress: Vec<f32> = self
            .progress
            .iter()
            .filter(|entry| entry.position_seconds > 5.0)
            .map(|entry| {
                entry
                    .duration_seconds
                    .filter(|d| *d > 0.0)
                    .map(|d| (entry.position_seconds / d) as f32)
                    .unwrap_or(0.0)
            })
            .collect();
        if !continue_items.is_empty() {
            let key = "continue".to_string();
            let offset = self.row_scroll.get(&key).map(|s| s.offset).unwrap_or(0.0);
            let result = paint_carousel(
                ui,
                ctx,
                &key,
                "Continue Watching",
                &continue_items,
                Some(&continue_progress),
                offset,
                &self.textures,
                true,
            );
            self.apply_carousel_result(ctx, key, result);
        }

        // Catalog rows
        let rows = self.home_rows.clone();
        for row in rows {
            let state = self.catalogs.get(&row.key);
            match state {
                Some(LoadState::Ready(items)) => {
                    let offset = self
                        .row_scroll
                        .get(&row.key)
                        .map(|s| s.offset)
                        .unwrap_or(0.0);
                    let result = {
                        if items.is_empty() {
                            CarouselResult {
                                clicked: None,
                                hover: None,
                                scroll_delta: 0.0,
                                max_scroll: 0.0,
                            }
                        } else {
                            paint_carousel(
                                ui,
                                ctx,
                                &row.key,
                                &row.label,
                                items,
                                None,
                                offset,
                                &self.textures,
                                true,
                            )
                        }
                    };
                    self.apply_carousel_result(ctx, row.key.clone(), result);
                }
                Some(LoadState::Loading) | None => {
                    paint_skeleton_row(ui, ctx, &row.label, screen_w, margin);
                }
                Some(LoadState::Error(err)) => {
                    paint_error_row(ui, &row.label, err, screen_w, margin);
                }
            }
        }

        // Footer
        ui.add_space(18.0);
        let (footer_rect, _) = ui.allocate_exact_size(Vec2::new(screen_w, 72.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(margin, footer_rect.top()),
                Pos2::new(screen_w - margin, footer_rect.top() + 1.0),
            ),
            0.0,
            theme::alpha(Color32::WHITE, 0.08),
        );
        painter.text(
            Pos2::new(margin, footer_rect.top() + 34.0),
            Align2::LEFT_CENTER,
            "LAFLIX",
            theme::heading_font(13.0),
            Color32::from_rgb(185, 185, 185),
        );
        painter.text(
            Pos2::new(screen_w - margin, footer_rect.top() + 34.0),
            Align2::RIGHT_CENTER,
            "Local-first · no accounts · no telemetry",
            theme::body_font(12.5),
            Color32::from_rgb(146, 146, 146),
        );
    }

    fn apply_carousel_result(&mut self, ctx: &egui::Context, key: String, result: CarouselResult) {
        if result.scroll_delta != 0.0 {
            let entry = self
                .row_scroll
                .entry(key.clone())
                .or_insert(crate::app::RowScroll {
                    offset: 0.0,
                    target: 0.0,
                });
            let target = (entry.target + result.scroll_delta).clamp(0.0, result.max_scroll);
            entry.target = target;
            ctx.request_repaint();
        }
        if let Some(signal) = result.hover {
            self.frame_hover_signal = Some(signal);
        }
        if let Some(item) = result.clicked {
            self.open_details(ctx, item, false);
        }
    }

    fn render_hero(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, margin: f32) {
        let items = self.hero_items.clone();
        if items.is_empty() {
            return;
        }
        let idx = self.hero_index.min(items.len() - 1);
        let item = items[idx].clone();
        let prev_item = self.hero_prev_index.and_then(|i| items.get(i)).cloned();
        let screen = ctx.content_rect();
        let screen_w = screen.width();
        let hero_h = (screen.height() * 0.78).clamp(520.0, 760.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(screen_w, hero_h), Sense::hover());

        if ctx
            .pointer_hover_pos()
            .map(|p| rect.contains(p))
            .unwrap_or(false)
        {
            self.hero_hovered = true;
        }

        let tex_current = self.item_texture(&item);
        let tex_prev = prev_item.as_ref().and_then(|it| self.item_texture(it));
        let elapsed = (now - self.hero_changed_at).max(0.0) as f32;
        let transition = (elapsed / 0.9).clamp(0.0, 1.0);
        let trans_ease = theme::ease_out(transition);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(12, 7, 8));

        let clip_painter = painter.with_clip_rect(rect);
        let zoom = 1.04 + 0.04 * (elapsed / 22.0).clamp(0.0, 1.0);
        let zoom_rect =
            Rect::from_center_size(rect.center(), rect.size() * zoom + Vec2::new(4.0, 4.0));
        if let Some(tex) = &tex_prev {
            if transition < 0.999 {
                theme::paint_cover(
                    &clip_painter,
                    tex,
                    zoom_rect,
                    theme::alpha(Color32::WHITE, 1.0 - trans_ease),
                );
            }
        }
        if let Some(tex) = &tex_current {
            theme::paint_cover(
                &clip_painter,
                tex,
                zoom_rect,
                theme::alpha(Color32::WHITE, trans_ease),
            );
        } else {
            theme::vertical_gradient(
                &clip_painter,
                rect,
                Color32::from_rgb(22, 12, 14),
                Color32::from_rgb(8, 5, 6),
            );
        }

        // Gradients: top shade, left vignette, bottom fade into page background.
        let top_h = 160.0_f32.min(hero_h * 0.4);
        theme::vertical_gradient(
            &clip_painter,
            Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h)),
            Color32::from_rgba_unmultiplied(0, 0, 0, 165),
            Color32::from_rgba_unmultiplied(0, 0, 0, 0),
        );
        let left_w = (screen_w * 0.72).max(520.0);
        theme::horizontal_gradient(
            &clip_painter,
            Rect::from_min_size(rect.min, Vec2::new(left_w, rect.height())),
            Color32::from_rgba_unmultiplied(0, 0, 0, 225),
            Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
        let bottom_y = rect.top() + hero_h * 0.5;
        theme::vertical_gradient(
            &clip_painter,
            Rect::from_min_max(
                Pos2::new(rect.left(), bottom_y),
                Pos2::new(rect.right(), rect.bottom()),
            ),
            theme::alpha(theme::PAGE, 0.0),
            theme::alpha(theme::PAGE, 1.0),
        );

        // Content
        let content_t = (elapsed / 0.5).clamp(0.0, 1.0);
        let appear = theme::ease_out(content_t);
        let content_alpha = if self.hero_prev_index.is_some() {
            appear
        } else {
            1.0
        };
        let title_size = (screen_w * 0.056).clamp(46.0, 84.0);
        let title_font = theme::heading_font(title_size);
        let title_galley = clip_painter.layout(
            item.name.clone(),
            title_font,
            theme::alpha(Color32::WHITE, content_alpha),
            820.0,
        );
        let mut meta_parts: Vec<String> = Vec::new();
        if let Some(release) = &item.release_info {
            meta_parts.push(release.clone());
        }
        if let Some(rating) = &item.imdb_rating {
            meta_parts.push(format!("IMDb {rating}"));
        }
        if let Some(genres) = item.genres.get(0..item.genres.len().min(3)) {
            if !genres.is_empty() {
                meta_parts.push(genres.join(" · "));
            }
        }
        let meta_line = meta_parts.join("  ·  ");
        let meta_galley = clip_painter.layout_no_wrap(
            meta_line.clone(),
            theme::body_font(14.5),
            theme::alpha(Color32::from_rgb(233, 233, 233), content_alpha),
        );
        let description = item
            .description
            .as_deref()
            .map(|d| theme::truncate(d, 300))
            .unwrap_or_default();
        let desc_galley = clip_painter.layout(
            description.clone(),
            theme::body_font(16.5),
            theme::alpha(Color32::from_rgb(241, 241, 241), content_alpha),
            640.0,
        );

        let mut block_h = title_galley.size().y;
        if !meta_line.is_empty() {
            block_h += 10.0 + meta_galley.size().y;
        }
        if !description.is_empty() {
            block_h += 12.0 + desc_galley.size().y;
        }
        block_h += 24.0 + 48.0;
        let start_y = (rect.bottom() - 96.0 - block_h).max(rect.top() + 96.0);
        let x = rect.left() + margin;
        let mut y = start_y + (1.0 - appear) * 16.0;

        clip_painter.galley(Pos2::new(x, y), title_galley.clone(), theme::TEXT);
        y += title_galley.size().y;
        if !meta_line.is_empty() {
            y += 10.0;
            clip_painter.galley(Pos2::new(x, y), meta_galley.clone(), theme::MUTED);
            y += meta_galley.size().y;
        }
        if !description.is_empty() {
            y += 12.0;
            clip_painter.galley(Pos2::new(x, y), desc_galley.clone(), theme::TEXT);
            y += desc_galley.size().y;
        }
        y += 24.0;

        let mut action: Option<bool> = None;
        if content_alpha > 0.15 {
            let button_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(540.0, 48.0));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(button_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if widgets::light_button(ui, "Play", true, Some(Icon::Play)) {
                        action = Some(true);
                    }
                    if widgets::glass_button(ui, "More Info", true, Some(Icon::Info)) {
                        action = Some(false);
                    }
                },
            );
        }

        // Slide indicator dots
        let mut jump_to: Option<usize> = None;
        if items.len() > 1 {
            let dot_y = rect.bottom() - 34.0;
            let active_t: Vec<f32> = (0..items.len())
                .map(|i| ctx.animate_bool_with_time(Id::unique(("hero-dot", i)), i == idx, 0.3))
                .collect();
            let widths: Vec<f32> = active_t.iter().map(|t| 8.0 + 16.0 * *t).collect();
            let gap = 7.0;
            let total = widths.iter().sum::<f32>() + gap * (items.len() - 1) as f32;
            let mut dx = rect.right() - margin - total;
            for (i, w) in widths.iter().enumerate() {
                let hit = Rect::from_center_size(
                    Pos2::new(dx + w * 0.5, dot_y),
                    Vec2::new((*w).max(14.0), 20.0),
                );
                let resp = ui.interact(hit, Id::unique(("hero-dot-hit", i)), Sense::click());
                let hov = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                let color = if i == idx {
                    theme::ACCENT
                } else {
                    theme::mix(
                        Color32::from_rgba_unmultiplied(255, 255, 255, 90),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 180),
                        hov,
                    )
                };
                clip_painter.rect_filled(
                    Rect::from_center_size(Pos2::new(dx + w * 0.5, dot_y), Vec2::new(*w, 8.0)),
                    CornerRadius::same(4),
                    color,
                );
                if resp.clicked() {
                    jump_to = Some(i);
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                dx += w + gap;
            }
        }

        // Keep slow Ken Burns motion alive while the home billboard is visible.
        ctx.request_repaint_after(Duration::from_millis(33));
        if transition >= 0.999 && self.hero_prev_index.is_some() {
            self.hero_prev_index = None;
        }
        if let Some(i) = jump_to {
            if i != idx {
                self.hero_prev_index = Some(idx);
                self.hero_index = i;
                self.hero_changed_at = now;
            }
        }
        match action {
            Some(true) => self.open_details(ctx, item, true),
            Some(false) => self.open_details(ctx, item, false),
            None => {}
        }
    }

    fn item_texture(&self, item: &MetaPreview) -> Option<TextureHandle> {
        item.background
            .as_deref()
            .and_then(|url| self.textures.get(url))
            .or_else(|| {
                item.poster
                    .as_deref()
                    .and_then(|url| self.textures.get(url))
            })
            .cloned()
    }

    fn view_onboarding(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64) {
        let screen = ctx.content_rect();
        let t = ((now - self.page_changed_at) / 0.8).clamp(0.0, 1.0) as f32;
        let ease = theme::ease_out(t);
        if t < 1.0 {
            ctx.request_repaint();
        }

        // Ambient background with slow breathing red glow.
        let painter = ui.painter();
        painter.rect_filled(screen, 0.0, Color32::from_rgb(5, 5, 5));
        theme::vertical_gradient(
            painter,
            screen,
            Color32::from_rgb(6, 6, 6),
            Color32::from_rgb(11, 5, 6),
        );
        let breathe = ((now as f32 * 0.55).sin() * 0.5 + 0.5) * 0.08 + 0.92;
        let glow_center = Pos2::new(screen.center().x, screen.top() + screen.height() * 0.05);
        let glow_radius = screen.width() * 0.62;
        // 56 thin layers approximate a smooth radial glow without visible rings.
        for layer in 0..56 {
            let t = layer as f32 / 55.0;
            let r = glow_radius * (1.0 - t * 0.92);
            let alpha = (2.2 * breathe * (0.35 + 0.65 * (1.0 - t))) as u8;
            painter.circle_filled(
                glow_center,
                r,
                Color32::from_rgba_unmultiplied(229, 9, 20, alpha),
            );
        }
        theme::vertical_gradient(
            painter,
            Rect::from_min_size(
                Pos2::new(screen.left(), screen.bottom() - 140.0),
                Vec2::new(screen.width(), 140.0),
            ),
            Color32::from_rgba_unmultiplied(0, 0, 0, 0),
            Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        );

        // Centered content column.
        let content_w = 940.0_f32.min(screen.width() - 48.0);
        let content_rect = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.center().y),
            Vec2::new(content_w, screen.height() - 40.0),
        );
        let mut install_cinemeta = false;
        let mut browse = false;
        let mut restore_backup = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(content_rect)
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                ui.set_opacity(0.15 + 0.85 * ease);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
                ui.add_space((1.0 - ease) * 20.0 + screen.height() * 0.07);

                // Brand lockup
                ui.allocate_ui_with_layout(
                    Vec2::new(240.0, 56.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (mark_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(51.0), Sense::hover());
                        theme::paint_logo_mark(ui.painter(), mark_rect, 1.0);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("LAFLIX")
                                .font(theme::heading_font(40.0))
                                .color(Color32::WHITE),
                        );
                    },
                );
                ui.add_space(12.0);
                let headline_size = (screen.width() * 0.044).clamp(38.0, 64.0);
                ui.label(
                    RichText::new("Unlimited films, series")
                        .font(theme::heading_font(headline_size))
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new("and more. From your sources.")
                        .font(theme::heading_font(headline_size))
                        .color(Color32::WHITE),
                );
                ui.add_space(12.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(680.0_f32.min(content_w), 0.0),
                    Layout::top_down(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new("LAFLIX is a private, local-first media shell. Install Stremio-compatible add-ons and bring the catalogs, metadata and streams you already use — no bundled content, no accounts, no telemetry.")
                                .font(theme::body_font(16.5))
                                .color(Color32::from_rgb(207, 207, 207)),
                        );
                    },
                );
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if self.onboarding_busy || self.install_busy.is_some() {
                        widgets::spinner(ui, 24.0);
                        ui.label(
                            RichText::new("Installing Cinemeta…")
                                .font(theme::body_font(15.0))
                                .color(theme::MUTED),
                        );
                    } else if widgets::light_button(ui, "Get started with Cinemeta", true, None) {
                        install_cinemeta = true;
                    }
                    if widgets::glass_button(ui, "Browse add-ons", true, None) {
                        browse = true;
                    }
                    if widgets::glass_button(ui, "Restore backup", true, Some(Icon::Upload)) {
                        restore_backup = true;
                    }
                });
                if let Some(err) = &self.onboarding_error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(theme::truncate(err, 180))
                            .font(theme::body_font(13.5))
                            .color(theme::ERROR),
                    );
                }
                ui.add_space(20.0);
                let (divider_rect, _) = ui.allocate_exact_size(
                    Vec2::new(720.0_f32.min(content_w), 1.0),
                    Sense::hover(),
                );
                ui.painter().rect_filled(
                    divider_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for feature in [
                        "Stremio add-ons",
                        "Native in-window player",
                        "Local SQLite · no tracking",
                    ] {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 3.0, theme::ACCENT);
                        ui.label(
                            RichText::new(feature)
                                .font(theme::body_font(13.5))
                                .color(Color32::from_rgb(168, 168, 168)),
                        );
                    }
                });
            },
        );

        if install_cinemeta {
            let url = laflix_addons::CURATED_ADDONS
                .iter()
                .find(|entry| entry.id == "com.linvo.cinemeta")
                .or_else(|| laflix_addons::CURATED_ADDONS.first())
                .map(|entry| entry.manifest_url.to_string());
            if let Some(url) = url {
                self.onboarding_busy = true;
                self.onboarding_error = None;
                self.install_addon(ctx, url);
            }
        }
        if browse {
            self.navigate_to(ctx, Page::Addons, now);
        }
        if restore_backup {
            self.import_backup(ctx);
        }
    }
}

fn paint_skeleton_row(ui: &mut Ui, ctx: &egui::Context, label: &str, screen_w: f32, margin: f32) {
    let card_w = (screen_w * 0.128).clamp(152.0, 198.0);
    let card_h = card_w * 1.5;
    let row_h = 36.0 + card_h + 26.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(screen_w, row_h), Sense::hover());
    let painter = ui.painter();
    painter.text(
        Pos2::new(rect.left() + margin, rect.top() + 12.0),
        Align2::LEFT_TOP,
        label,
        FontId::new(20.0, egui::FontFamily::Proportional),
        Color32::from_rgb(230, 230, 230),
    );
    let count = ((screen_w - margin) / (card_w + 8.0)).ceil() as usize;
    for i in 0..count.min(7) {
        let x = rect.left() + margin + i as f32 * (card_w + 8.0);
        if x + card_w > rect.right() {
            break;
        }
        let card_rect =
            Rect::from_min_size(Pos2::new(x, rect.top() + 36.0), Vec2::new(card_w, card_h));
        widgets::skeleton(ui, card_rect.size());
    }
    ctx.request_repaint_after(Duration::from_millis(40));
}

fn paint_error_row(ui: &mut Ui, label: &str, err: &str, screen_w: f32, margin: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(screen_w, 92.0), Sense::hover());
    let painter = ui.painter();
    painter.text(
        Pos2::new(rect.left() + margin, rect.top() + 12.0),
        Align2::LEFT_TOP,
        label,
        FontId::new(20.0, egui::FontFamily::Proportional),
        Color32::from_rgb(230, 230, 230),
    );
    painter.text(
        Pos2::new(rect.left() + margin, rect.top() + 46.0),
        Align2::LEFT_TOP,
        theme::truncate(err, 160),
        theme::body_font(13.5),
        theme::ERROR,
    );
}

/// Paints a horizontal Netflix-style carousel at the current ui cursor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_carousel(
    ui: &mut Ui,
    ctx: &egui::Context,
    key: &str,
    label: &str,
    items: &[MetaPreview],
    progress: Option<&[f32]>,
    offset: f32,
    textures: &HashMap<String, TextureHandle>,
    allow_hover: bool,
) -> CarouselResult {
    let screen_w = ui.available_width();
    let margin = (screen_w * 0.04).clamp(24.0, 72.0);
    let card_w = (screen_w * 0.128).clamp(152.0, 198.0);
    let card_h = card_w * 1.5;
    let gap = 8.0;
    let row_h = 36.0 + card_h + 26.0;
    let (area_rect, _) = ui.allocate_exact_size(Vec2::new(screen_w, row_h), Sense::hover());

    let appear = ctx.animate_bool_with_time(Id::unique(("row-appear", key)), true, 0.45);
    if appear < 0.999 {
        ctx.request_repaint();
    }
    let enter_ease = theme::ease_out(appear);
    let slide_y = (1.0 - enter_ease) * 14.0;
    let alpha = 0.25 + 0.75 * enter_ease;

    let title_y = area_rect.top() + 4.0 + slide_y;
    ui.painter().text(
        Pos2::new(area_rect.left() + margin, title_y),
        Align2::LEFT_TOP,
        label,
        FontId::new(20.0, egui::FontFamily::Proportional),
        theme::alpha(Color32::from_rgb(230, 230, 230), alpha),
    );

    let cards_y = area_rect.top() + 36.0 + slide_y;
    let max_scroll = (margin * 2.0 + items.len() as f32 * (card_w + gap) - gap - screen_w).max(0.0);
    let pointer = ctx.pointer_hover_pos();
    let row_hovered = pointer.map(|p| area_rect.contains(p)).unwrap_or(false);
    let can_left = offset > 1.0;
    let can_right = offset < max_scroll - 1.0;
    let arrow_w = 54.0;
    let left_arrow = Rect::from_min_size(
        Pos2::new(area_rect.left(), cards_y),
        Vec2::new(arrow_w, card_h),
    );
    let right_arrow = Rect::from_min_size(
        Pos2::new(area_rect.right() - arrow_w, cards_y),
        Vec2::new(arrow_w, card_h),
    );
    let show_left = row_hovered && can_left;
    let show_right = row_hovered && can_right;

    let row_clip = Rect::from_min_max(
        Pos2::new(area_rect.left(), cards_y - 12.0),
        Pos2::new(area_rect.right(), cards_y + card_h + 16.0),
    );
    let clip_painter = ui.painter().with_clip_rect(row_clip);

    let mut result = CarouselResult {
        clicked: None,
        hover: None,
        scroll_delta: 0.0,
        max_scroll,
    };

    let arrow_hover = pointer
        .map(|p| (show_left && left_arrow.contains(p)) || (show_right && right_arrow.contains(p)))
        .unwrap_or(false);

    for (index, item) in items.iter().enumerate() {
        let x = area_rect.left() + margin + index as f32 * (card_w + gap) - offset;
        let base_rect = Rect::from_min_size(Pos2::new(x, cards_y), Vec2::new(card_w, card_h));
        if base_rect.right() < area_rect.left() - 16.0
            || base_rect.left() > area_rect.right() + 16.0
        {
            continue;
        }
        let hovering =
            allow_hover && !arrow_hover && pointer.map(|p| base_rect.contains(p)).unwrap_or(false);
        let hover_t =
            ctx.animate_bool_with_time(Id::unique(("card-hover", key, index)), hovering, 0.18);
        let scale = 1.0 + 0.045 * hover_t;
        let center = base_rect.center() + Vec2::new(0.0, -2.0 * hover_t);
        let draw_rect = Rect::from_center_size(center, base_rect.size() * scale);

        // Soft drop shadow on hover.
        if hover_t > 0.01 {
            for layer in 0..3 {
                let grow = 2.0 + layer as f32 * 3.0;
                let shadow = draw_rect.expand(grow);
                clip_painter.rect_filled(
                    shadow,
                    CornerRadius::same(5),
                    Color32::from_black_alpha((26.0 * hover_t) as u8),
                );
            }
        }
        clip_painter.rect_filled(
            draw_rect,
            CornerRadius::same(3),
            Color32::from_rgb(34, 34, 34),
        );
        let texture = item.poster.as_deref().and_then(|url| textures.get(url));
        if let Some(tex) = texture {
            theme::paint_cover(
                &clip_painter,
                tex,
                draw_rect,
                theme::alpha(Color32::WHITE, alpha),
            );
        } else {
            let initial = item
                .name
                .trim()
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "L".into());
            clip_painter.rect_filled(
                draw_rect,
                CornerRadius::same(3),
                Color32::from_rgb(30, 30, 30),
            );
            clip_painter.text(
                draw_rect.center(),
                Align2::CENTER_CENTER,
                initial,
                theme::heading_font(card_w * 0.28),
                theme::alpha(Color32::from_rgb(75, 75, 75), alpha),
            );
        }
        // Cut the corners slightly so the poster reads rounded.
        cut_corners(
            &clip_painter,
            draw_rect,
            4.5,
            theme::alpha(theme::PAGE, alpha),
        );
        clip_painter.rect_stroke(
            draw_rect,
            CornerRadius::same(3),
            Stroke::new(
                1.0,
                theme::alpha(Color32::WHITE, (0.08 + 0.26 * hover_t) * alpha),
            ),
            StrokeKind::Inside,
        );

        if let Some(progress) = progress.and_then(|p| p.get(index)) {
            if *progress > 0.0 {
                let track = Rect::from_min_size(
                    Pos2::new(draw_rect.left() + 9.0, draw_rect.bottom() - 13.0),
                    Vec2::new(draw_rect.width() - 18.0, 4.0),
                );
                clip_painter.rect_filled(
                    track,
                    CornerRadius::same(2),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 70),
                );
                let filled = Rect::from_min_size(
                    track.min,
                    Vec2::new(track.width() * progress.clamp(0.0, 1.0), track.height()),
                );
                clip_painter.rect_filled(filled, CornerRadius::same(2), theme::ACCENT);
            }
        }

        let response = ui.interact(
            base_rect,
            Id::unique(("poster-card", key, index)),
            Sense::click(),
        );
        if response.hovered() && !arrow_hover {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        if allow_hover && hovering {
            result.hover = Some(HoverSignal {
                card_id: format!("{key}:{index}"),
                item: item.clone(),
                rect: base_rect,
            });
        }
        if response.clicked() && !arrow_hover {
            result.clicked = Some(item.clone());
        }
    }

    // Arrow controls
    if show_left {
        draw_row_arrow(
            ui,
            ctx,
            Id::unique(("row-arrow", key, "left")),
            left_arrow,
            true,
            &mut result.scroll_delta,
            -screen_w * 0.82,
        );
    }
    if show_right {
        draw_row_arrow(
            ui,
            ctx,
            Id::unique(("row-arrow", key, "right")),
            right_arrow,
            false,
            &mut result.scroll_delta,
            screen_w * 0.82,
        );
    }

    result
}

fn draw_row_arrow(
    ui: &mut Ui,
    ctx: &egui::Context,
    id: Id,
    rect: Rect,
    left: bool,
    scroll_delta: &mut f32,
    amount: f32,
) {
    let response = ui.interact(rect, id, Sense::click());
    let hover = ctx.animate_bool_with_time(id.with("hover"), response.hovered(), 0.15);
    let painter = ui.painter();
    if left {
        theme::horizontal_gradient(
            painter,
            rect,
            Color32::from_rgba_unmultiplied(20, 20, 20, (215.0 + 20.0 * hover) as u8),
            Color32::from_rgba_unmultiplied(20, 20, 20, 0),
        );
    } else {
        theme::horizontal_gradient(
            painter,
            rect,
            Color32::from_rgba_unmultiplied(20, 20, 20, 0),
            Color32::from_rgba_unmultiplied(20, 20, 20, (215.0 + 20.0 * hover) as u8),
        );
    }
    paint_icon(
        painter,
        rect.center(),
        46.0,
        if left {
            Icon::ChevronLeft
        } else {
            Icon::ChevronRight
        },
        theme::alpha(Color32::WHITE, 0.88 + 0.12 * hover),
        false,
    );
    if response.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.clicked() {
        *scroll_delta = amount;
    }
}

fn cut_corners(painter: &egui::Painter, rect: Rect, radius: f32, color: Color32) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    for (cx, cy, sx, sy) in [
        (rect.left(), rect.top(), 1.0f32, 1.0f32),
        (rect.right(), rect.top(), -1.0f32, 1.0f32),
        (rect.left(), rect.bottom(), 1.0f32, -1.0f32),
        (rect.right(), rect.bottom(), -1.0f32, -1.0f32),
    ] {
        let corner = Pos2::new(cx, cy);
        let p1 = Pos2::new(cx + sx * r, cy);
        let p2 = Pos2::new(cx, cy + sy * r);
        painter.add(egui::Shape::convex_polygon(
            vec![corner, p1, p2],
            color,
            Stroke::NONE,
        ));
    }
}

/// Grid used by Discover, Search and Library.
pub(crate) fn paint_grid(
    ui: &mut Ui,
    ctx: &egui::Context,
    key: &str,
    items: &[MetaPreview],
    textures: &HashMap<String, TextureHandle>,
) -> GridResult {
    let width = ui.available_width();
    let gap = 14.0;
    let min_card = 148.0;
    let cols = (((width + gap) / (min_card + gap)).floor() as usize).max(2);
    let card_w = ((width - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(80.0);
    let card_h = card_w * 1.5;
    let row_gap = 22.0;
    let rows = items.len().div_ceil(cols);
    let total_h = if rows == 0 {
        0.0
    } else {
        rows as f32 * card_h + (rows.saturating_sub(1)) as f32 * row_gap
    };
    let (area_rect, _) = ui.allocate_exact_size(Vec2::new(width, total_h.max(1.0)), Sense::hover());
    let appear = ctx.animate_bool_with_time(Id::unique(("grid-appear", key)), true, 0.5);
    if appear < 0.999 {
        ctx.request_repaint();
    }
    let enter_ease = theme::ease_out(appear);
    let pointer = ctx.pointer_hover_pos();
    let mut result = GridResult { clicked: None };

    for (index, item) in items.iter().enumerate() {
        let col = index % cols;
        let row = index / cols;
        let x = area_rect.left() + col as f32 * (card_w + gap);
        let y = area_rect.top() + row as f32 * (card_h + row_gap) + (1.0 - enter_ease) * 12.0;
        let base_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(card_w, card_h));
        let hovering = pointer.map(|p| base_rect.contains(p)).unwrap_or(false);
        let hover_t =
            ctx.animate_bool_with_time(Id::unique(("grid-hover", key, index)), hovering, 0.18);
        let scale = 1.0 + 0.05 * hover_t;
        let draw_rect = Rect::from_center_size(
            base_rect.center() + Vec2::new(0.0, -2.0 * hover_t),
            base_rect.size() * scale,
        );
        let painter = ui.painter();
        let alpha = 0.2 + 0.8 * enter_ease;
        if hover_t > 0.01 {
            for layer in 0..3 {
                painter.rect_filled(
                    draw_rect.expand(2.0 + layer as f32 * 3.0),
                    CornerRadius::same(5),
                    Color32::from_black_alpha((28.0 * hover_t) as u8),
                );
            }
        }
        painter.rect_filled(
            draw_rect,
            CornerRadius::same(3),
            Color32::from_rgb(34, 34, 34),
        );
        if let Some(tex) = item.poster.as_deref().and_then(|url| textures.get(url)) {
            theme::paint_cover(painter, tex, draw_rect, theme::alpha(Color32::WHITE, alpha));
        } else {
            // While the poster is loading (or missing) show the title instead of a lone initial.
            let title_font = theme::heading_font((card_w * 0.11).clamp(13.0, 17.0));
            let title_color = theme::alpha(Color32::from_rgb(140, 140, 140), alpha);
            let galley = painter.layout(
                theme::truncate(&item.name, 48),
                title_font,
                title_color,
                card_w - 26.0,
            );
            let pos = Pos2::new(
                draw_rect.center().x - galley.size().x * 0.5,
                draw_rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(pos, galley, title_color);
        }
        cut_corners(painter, draw_rect, 4.5, theme::alpha(theme::PAGE, alpha));
        painter.rect_stroke(
            draw_rect,
            CornerRadius::same(3),
            Stroke::new(
                1.0,
                theme::alpha(Color32::WHITE, (0.08 + 0.26 * hover_t) * alpha),
            ),
            StrokeKind::Inside,
        );
        let response = ui.interact(
            base_rect,
            Id::unique(("grid-card", key, index)),
            Sense::click(),
        );
        if response.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() {
            result.clicked = Some(item.clone());
        }
    }
    result
}

#[allow(dead_code)]
fn _never() {
    let _ = catalog_key;
    let _ = media_type_label;
    let _ = Page::Home;
}
