mod details;
mod home;
mod pages;
mod player;
pub mod widgets;

use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Id, LayerId, Layout, Margin, Order,
    Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::app::{AnnotatedStream, HoverPanel, HoverSignal, LaflixApp, Page, PlaybackTarget};
use crate::theme;
use eframe::egui::emath::TSTransform;
use laflix_core::models::LibraryEntry;
use widgets::{Icon, RoundStyle};

impl LaflixApp {
    pub(crate) fn tick_hero(&mut self, ctx: &egui::Context, now: f64) {
        if self.page != Page::Home
            || self.details.is_some()
            || self.player.is_some()
            || self.hero_hovered
            || self.hero_items.len() < 2
        {
            return;
        }
        if self.hero_index >= self.hero_items.len() {
            self.hero_index = 0;
        }
        let elapsed = now - self.hero_changed_at;
        let interval = 9.0;
        if elapsed >= interval {
            self.hero_prev_index = Some(self.hero_index);
            self.hero_index = (self.hero_index + 1) % self.hero_items.len();
            self.hero_changed_at = now;
            let items = self.hero_items.clone();
            if let Some(item) = items.get(self.hero_index) {
                if let Some(url) = &item.background {
                    self.ensure_image(ctx, url, crate::app::ImageKind::Backdrop);
                }
                if let Some(url) = &item.poster {
                    self.ensure_image(ctx, url, crate::app::ImageKind::Poster);
                }
            }
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64((interval - elapsed).max(0.05)));
        }
    }

    pub(crate) fn tick_row_scroll(&mut self, ctx: &egui::Context, dt: f32) {
        let mut animating = false;
        for scroll in self.row_scroll.values_mut() {
            let diff = scroll.target - scroll.offset;
            if diff.abs() > 0.35 {
                let factor = 1.0 - (-dt * 10.0).exp();
                scroll.offset += diff * factor;
                animating = true;
            } else if scroll.offset != scroll.target {
                scroll.offset = scroll.target;
            }
        }
        if animating {
            ctx.request_repaint();
        }
    }

    pub(crate) fn navigate_to(&mut self, ctx: &egui::Context, page: Page, now: f64) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.page_changed_at = now;
        self.page_nonce = self.page_nonce.wrapping_add(1);
        self.scroll_offset = 0.0;
        self.clear_hover();
        match page {
            Page::Discover => {
                let len = self.discover_options.len();
                if len > 0 {
                    let selected = self.discover_selected.min(len - 1);
                    let option = self.discover_options[selected].clone();
                    self.ensure_catalog(
                        ctx,
                        &option.key,
                        &option.addon_id,
                        &option.media_type,
                        &option.catalog_id,
                        true,
                    );
                }
            }
            Page::Categories => self.sync_categories_page(ctx),
            Page::Library => self.refresh_library(ctx),
            _ => {}
        }
        ctx.request_repaint();
    }

    pub(crate) fn view_top_nav(&mut self, ctx: &egui::Context, now: f64) {
        let screen = ctx.content_rect();
        let margin = (screen.width() * 0.04).clamp(24.0, 72.0);
        let solid_target = self.page != Page::Home || self.scroll_offset > 28.0;
        let solid = ctx.animate_bool_with_time(Id::unique("nav-solid"), solid_target, 0.25);
        let mut target: Option<Page> = None;

        egui::Area::new(Id::unique("laflix-top-nav"))
            .order(Order::Middle)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(screen.width(), 68.0), Sense::hover());
                let painter = ui.painter();
                let solid_bg = theme::alpha(theme::PAGE, 0.97);
                if solid > 0.001 {
                    painter.rect_filled(rect, 0.0, theme::alpha(solid_bg, solid));
                    if solid > 0.5 {
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(rect.left(), rect.bottom() - 1.0),
                                rect.max,
                            ),
                            0.0,
                            theme::alpha(Color32::WHITE, 0.07 * solid),
                        );
                    }
                }
                let grad = (1.0 - solid).max(0.0);
                if grad > 0.001 {
                    theme::vertical_gradient(
                        painter,
                        rect,
                        theme::alpha(Color32::BLACK, 0.78 * grad),
                        theme::alpha(Color32::BLACK, 0.0),
                    );
                }

                let content_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + margin, rect.top()),
                    Pos2::new(rect.right() - margin, rect.bottom()),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        // Logo

                        let (logo_box, logo_resp) =
                            ui.allocate_exact_size(Vec2::new(124.0, 34.0), Sense::click());
                        let mark_rect = Rect::from_min_size(
                            Pos2::new(logo_box.left(), logo_box.center().y - 15.5),
                            Vec2::splat(31.0),
                        );
                        theme::paint_logo_mark(ui.painter(), mark_rect, 1.0);
                        theme::paint_wordmark(
                            ui.painter(),
                            Pos2::new(logo_box.left() + 40.0, logo_box.center().y - 15.0),
                            22.5,
                            1.0,
                        );
                        if logo_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if logo_resp.clicked() {
                            target = Some(Page::Home);
                        }
                        ui.add_space(18.0);
                        ui.spacing_mut().item_spacing.x = 22.0;

                        if widgets::nav_link(ui, "Home", self.page == Page::Home) {
                            target = Some(Page::Home);
                        }
                        if widgets::nav_link(ui, "Discover", self.page == Page::Discover) {
                            target = Some(Page::Discover);
                        }
                        if widgets::nav_link(ui, "Categories", self.page == Page::Categories) {
                            target = Some(Page::Categories);
                        }
                        if widgets::nav_link(ui, "Search", self.page == Page::Search) {
                            target = Some(Page::Search);
                        }
                        if widgets::nav_link(ui, "My List", self.page == Page::Library) {
                            target = Some(Page::Library);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // Avatar
                            let (avatar_rect, avatar_resp) =
                                ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                            let hov = ctx.animate_bool_with_time(
                                avatar_resp.id.with("avatar"),
                                avatar_resp.hovered(),
                                0.16,
                            );
                            ui.painter().rect_filled(
                                avatar_rect,
                                CornerRadius::same(5),
                                theme::mix(
                                    Color32::from_rgb(190, 20, 28),
                                    theme::ACCENT_HOVER,
                                    hov,
                                ),
                            );
                            ui.painter().rect_stroke(
                                avatar_rect,
                                CornerRadius::same(5),
                                Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.22 + 0.35 * hov)),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                avatar_rect.center(),
                                Align2::CENTER_CENTER,
                                "L",
                                theme::heading_font(15.0),
                                Color32::WHITE,
                            );
                            if avatar_resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if avatar_resp.clicked() {
                                target = Some(Page::Settings);
                            }
                            ui.add_space(6.0);
                            if text_nav_link(ui, "Settings", self.page == Page::Settings) {
                                target = Some(Page::Settings);
                            }
                            ui.add_space(4.0);
                            if text_nav_link(ui, "Add-ons", self.page == Page::Addons) {
                                target = Some(Page::Addons);
                            }
                        });
                    },
                );
            });

        if let Some(page) = target {
            self.navigate_to(ctx, page, now);
        }
    }

    pub(crate) fn view_hover_panel(&mut self, ctx: &egui::Context, _now: f64) {
        let Some(panel) = self.hover_panel.clone() else {
            self.hover_panel_rect = None;
            return;
        };
        let screen = ctx.content_rect();
        let width = 340.0;
        let est_height = 430.0;
        let pos = Pos2::new(
            (panel.rect.center().x - width * 0.5)
                .clamp(16.0, (screen.width() - width - 16.0).max(16.0)),
            (panel.rect.top() - 12.0).clamp(16.0, (screen.height() - est_height - 16.0).max(16.0)),
        );
        let ease = theme::ease_out(panel.anim);
        let scale = if panel.closing {
            0.96 + 0.04 * ease
        } else {
            0.84 + 0.16 * ease
        };
        let center = pos + Vec2::new(width * 0.5, est_height * 0.5);
        let translation = center.to_vec2() * (1.0 - scale) + Vec2::new(0.0, (1.0 - ease) * 10.0);
        let layer = LayerId::new(Order::Foreground, Id::unique("laflix-hover-preview"));
        ctx.set_transform_layer(layer, TSTransform::new(translation, scale));

        let item = panel.item.clone();
        let in_list = self.is_in_list("watchlist", &item);
        let backdrop_url = item
            .background
            .clone()
            .filter(|_| true)
            .or_else(|| item.poster.clone());
        let texture = backdrop_url
            .as_deref()
            .and_then(|url| self.textures.get(url))
            .cloned();
        let mut action: Option<HoverAction> = None;

        let area_response = egui::Area::new(Id::unique("laflix-hover-preview"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.set_opacity(ease.clamp(0.0, 1.0));
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 24, 24))
                    .corner_radius(CornerRadius::same(6))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 38,
                        spread: 0,
                        color: Color32::from_black_alpha(190),
                    })
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        let (art_rect, _) =
                            ui.allocate_exact_size(Vec2::new(width, 192.0), Sense::hover());
                        let painter = ui.painter_at(art_rect);
                        painter.rect_filled(art_rect, 0.0, Color32::from_rgb(34, 34, 34));
                        if let Some(tex) = &texture {
                            theme::paint_cover(&painter, tex, art_rect, Color32::WHITE);
                        } else if let Some(poster) = item
                            .poster
                            .as_deref()
                            .and_then(|url| self.textures.get(url))
                        {
                            theme::paint_cover(&painter, poster, art_rect, Color32::WHITE);
                        }
                        theme::vertical_gradient(
                            &painter,
                            art_rect,
                            Color32::from_rgba_unmultiplied(24, 24, 24, 0),
                            Color32::from_rgb(24, 24, 24),
                        );

                        egui::Frame::new()
                            .inner_margin(Margin {
                                left: 16,
                                right: 16,
                                top: 12,
                                bottom: 16,
                            })
                            .show(ui, |ui| {
                                ui.set_width(width - 32.0);
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(theme::truncate(&item.name, 30))
                                            .font(theme::body_font(20.0))
                                            .color(Color32::WHITE),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        egui::Frame::new()
                                            .fill(Color32::from_rgb(36, 36, 36))
                                            .stroke(Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 48),
                                            ))
                                            .corner_radius(CornerRadius::same(3))
                                            .inner_margin(Margin::symmetric(7, 3))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(if item.media_type == "series" {
                                                        "SERIES"
                                                    } else {
                                                        "FILM"
                                                    })
                                                    .font(theme::body_font(10.5))
                                                    .color(theme::MUTED),
                                                );
                                            });
                                    });
                                });

                                let mut meta_parts: Vec<String> = Vec::new();
                                if let Some(release) = &item.release_info {
                                    meta_parts.push(release.clone());
                                }
                                if let Some(rating) = &item.imdb_rating {
                                    meta_parts.push(format!("IMDb {rating}"));
                                }
                                if let Some(genre) = item.genres.first() {
                                    meta_parts.push(genre.clone());
                                }
                                if !meta_parts.is_empty() {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        ui.painter().circle_filled(
                                            Pos2::new(
                                                ui.cursor().left() + 3.0,
                                                ui.cursor().top() + 9.0,
                                            ),
                                            2.2,
                                            theme::GREEN,
                                        );
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new(meta_parts.join("  ·  "))
                                                .font(theme::body_font(12.5))
                                                .color(theme::MUTED),
                                        );
                                    });
                                }
                                if let Some(description) = &item.description {
                                    let text = theme::truncate(description, 220);
                                    ui.label(
                                        RichText::new(text)
                                            .font(theme::body_font(13.5))
                                            .color(Color32::from_rgb(213, 213, 213)),
                                    );
                                }
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if widgets::round_icon_button(
                                        ui,
                                        42.0,
                                        Icon::Play,
                                        RoundStyle::White,
                                        "Play",
                                    )
                                    .clicked()
                                    {
                                        action = Some(HoverAction::Play(item.clone()));
                                    }
                                    if widgets::round_icon_button(
                                        ui,
                                        42.0,
                                        if in_list { Icon::Check } else { Icon::Plus },
                                        RoundStyle::Glass,
                                        if in_list {
                                            "Remove from My List"
                                        } else {
                                            "Add to My List"
                                        },
                                    )
                                    .clicked()
                                    {
                                        action = Some(HoverAction::ToggleList(item.clone()));
                                    }
                                    if widgets::round_icon_button(
                                        ui,
                                        42.0,
                                        Icon::Info,
                                        RoundStyle::Glass,
                                        "More info",
                                    )
                                    .clicked()
                                    {
                                        action = Some(HoverAction::Details(item.clone()));
                                    }
                                });
                            });
                    });
            });
        self.hover_panel_rect = Some(area_response.response.rect);
        if let Some(action) = action {
            match action {
                HoverAction::Play(item) => {
                    self.clear_hover();
                    self.open_details(ctx, item, true);
                }
                HoverAction::Details(item) => {
                    self.clear_hover();
                    self.open_details(ctx, item, false);
                }
                HoverAction::ToggleList(item) => {
                    self.toggle_library(ctx, "watchlist", &item);
                }
            }
        }
    }

    pub(crate) fn view_toast(&mut self, ctx: &egui::Context, now: f64) {
        let Some(toast) = &self.toast else {
            return;
        };
        let age = now - toast.at;
        if age > 3.6 {
            self.toast = None;
            return;
        }
        let alpha = if age < 0.22 {
            theme::ease_out((age / 0.22) as f32)
        } else if age > 3.1 {
            theme::clamp01(1.0 - ((age - 3.1) / 0.45) as f32)
        } else {
            1.0
        };
        let message = toast.message.clone();
        egui::Area::new(Id::unique("laflix-toast"))
            .order(Order::Tooltip)
            .anchor(
                Align2::RIGHT_BOTTOM,
                Vec2::new(-24.0, -24.0 + (1.0 - alpha) * 12.0),
            )
            .show(ctx, |ui| {
                ui.set_opacity(alpha);
                egui::Frame::new()
                    .fill(Color32::from_rgb(32, 32, 32))
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                    ))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(16, 12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(150),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 3.5, theme::ACCENT);
                            ui.label(
                                RichText::new(message)
                                    .font(theme::body_font(13.5))
                                    .color(Color32::WHITE),
                            );
                        });
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(80));
    }
}

enum HoverAction {
    Play(laflix_core::models::MetaPreview),
    Details(laflix_core::models::MetaPreview),
    ToggleList(laflix_core::models::MetaPreview),
}

fn text_nav_link(ui: &mut Ui, label: &str, active: bool) -> bool {
    let font = theme::body_font(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let size = Vec2::new(galley.size().x, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("texthover"),
        response.hovered() || active,
        0.16,
    );
    let color = theme::mix(
        Color32::from_rgba_unmultiplied(190, 190, 190, 235),
        Color32::WHITE,
        hover,
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.center().y),
        Align2::CENTER_CENTER,
        label,
        font,
        color,
    );
    if response.hovered() || active {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

impl eframe::App for LaflixApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Self::now(&ctx);
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);

        while let Ok(msg) = self.rx.try_recv() {
            self.handle_message(&ctx, msg);
        }
        self.poll_search(&ctx);
        self.poll_category_search(&ctx, now);
        self.tick_player(&ctx, dt);
        self.tick_hero(&ctx, now);
        self.tick_row_scroll(&ctx, dt);
        self.frame_hover_signal = None;
        self.hero_hovered = false;

        if cfg!(debug_assertions) && !self.dev_applied {
            if let Some(page) = self.dev_page.take() {
                let target = match page.as_str() {
                    "discover" => Some(Page::Discover),
                    "categories" => Some(Page::Categories),
                    "search" => Some(Page::Search),
                    "library" => Some(Page::Library),
                    "addons" => Some(Page::Addons),
                    "settings" => Some(Page::Settings),
                    _ => None,
                };
                if let Some(target) = target {
                    self.navigate_to(&ctx, target, now);
                }
            }
            if let Some(url) = self.dev_play.take() {
                self.start_playback(
                    &ctx,
                    crate::app::PlaybackTarget {
                        url,
                        title: "Local HLS test source".into(),
                        media_type: "movie".into(),
                        media_id: "dev-test".into(),
                        poster: None,
                        addon_name: "Local Test Streams".into(),
                        seeders: None,
                        file_size: None,
                        series_id: None,
                        series_name: None,
                        episode_id: None,
                    },
                );
                self.dev_applied = true;
            }
            if let Some(mode) = self.dev_open.clone() {
                if self.page == Page::Home && !self.hero_items.is_empty() {
                    let (item, open_sources) = if mode == "series" {
                        (
                            laflix_core::models::MetaPreview {
                                id: "tt0903747".into(),
                                media_type: "series".into(),
                                name: "Breaking Bad".into(),
                                ..Default::default()
                            },
                            true,
                        )
                    } else {
                        (self.hero_items[0].clone(), mode == "sources")
                    };
                    self.open_details(&ctx, item, open_sources);
                    self.dev_open = None;
                    if mode != "sources" && mode != "series" {
                        self.dev_applied = true;
                    }
                }
            }
            if let Ok(query) = std::env::var("LAFLIX_DEV_SEARCH") {
                if self.page == Page::Search && self.search.query.is_empty() {
                    self.search.query = query.clone();
                    self.trigger_search(&ctx, query);
                    self.dev_applied = true;
                }
            }
            if self.dev_page.is_none() && self.dev_open.is_none() && self.dev_play.is_none() {
                // still waiting for a queued dev action
            } else if self.dev_page.is_none() && self.dev_play.is_none() && self.dev_open.is_none()
            {
                self.dev_applied = true;
            }
        }

        let player_active = self.player.is_some();
        let background = if player_active {
            Color32::BLACK
        } else {
            theme::PAGE
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(background))
            .show(ui, |ui| {
                if player_active {
                    self.view_player(ui, &ctx, now, dt);
                } else {
                    match self.page {
                        Page::Home => self.view_home(ui, &ctx, now, dt),
                        Page::Discover => self.view_discover(ui, &ctx, now, dt),
                        Page::Categories => self.view_categories(ui, &ctx, now, dt),
                        Page::Search => self.view_search(ui, &ctx, now, dt),
                        Page::Library => self.view_library(ui, &ctx, now, dt),
                        Page::Addons => self.view_addons(ui, &ctx, now, dt),
                        Page::Settings => self.view_settings(ui, &ctx, now, dt),
                    }
                }
            });

        if self.player.is_some() {
            return;
        }

        let onboarding_visible = self.page == Page::Home && self.addons.is_empty();
        if !onboarding_visible {
            self.view_top_nav(&ctx, now);
        }

        if self.details.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.details = None;
                self.clear_hover();
            } else {
                self.ensure_detail_streams(&ctx);
                self.view_details_modal(&ctx, now, dt);
            }
        }

        if self.details.is_some() || self.player.is_some() {
            self.clear_hover();
        } else {
            let signal = self.frame_hover_signal.take();
            self.update_hover(&ctx, signal, dt);
            self.view_hover_panel(&ctx, now);
        }
        self.view_toast(&ctx, now);
    }
}

// Keep referenced types available to submodules without warnings.
#[allow(dead_code)]
fn _type_refs(
    _: HoverPanel,
    _: HoverSignal,
    _: AnnotatedStream,
    _: LibraryEntry,
    _: PlaybackTarget,
) {
}
