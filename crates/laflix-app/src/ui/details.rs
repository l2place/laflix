use std::collections::HashMap;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Order, Pos2,
    Rect, RichText, ScrollArea, Sense, Stroke, TextureHandle, Ui, UiBuilder, Vec2,
};

use crate::app::{
    is_episodic_type, meta_key, AnnotatedStream, DetailsState, ImageKind, LaflixApp, LoadState,
    PlaybackTarget, StreamFilter, StreamSort,
};
use crate::theme;
use crate::ui::widgets::{self, Icon, RoundStyle};
use eframe::egui::emath::TSTransform;
use laflix_core::models::{MetaDetail, MetaPreview, Video};

enum ModalAction {
    Close,
    ToggleList(&'static str),
    ToggleWatched,
    Play,
    RetryMeta,
    SelectSeason(u32),
    SelectEpisode(String),
    RetryStreams(String),
    PlayStream(Box<PlaybackTarget>),
    ScrollDone,
    SetStreamFilter(StreamFilter),
    SetStreamSort(StreamSort),
    ShowAllStreams,
}

impl LaflixApp {
    pub(crate) fn view_details_modal(&mut self, ctx: &egui::Context, now: f64, _dt: f32) {
        let Some(details) = self.details.clone() else {
            return;
        };
        let screen = ctx.content_rect();
        let key = meta_key(&details.media_type, &details.id);
        let meta_state = self.metas.get(&key).cloned().unwrap_or(LoadState::Loading);

        let meta_for_images = match &meta_state {
            LoadState::Ready(meta) => Some(meta.preview.clone()),
            _ => Some(details.preview.clone()),
        };
        if let Some(item) = &meta_for_images {
            if let Some(url) = &item.background {
                self.ensure_image(ctx, url, ImageKind::Backdrop);
            }
            if let Some(url) = &item.poster {
                self.ensure_image(ctx, url, ImageKind::Poster);
            }
        }
        // Prefetch thumbnails for the episode list that is about to be shown.
        if let LoadState::Ready(meta) = &meta_state {
            if is_episodic_type(&details.media_type) {
                let seasons: Vec<u32> = {
                    let mut s: Vec<u32> =
                        meta.videos.iter().map(|v| v.season.unwrap_or(1)).collect();
                    s.sort_unstable();
                    s.dedup();
                    s
                };
                let current_season = details
                    .season
                    .filter(|s| seasons.contains(s))
                    .or_else(|| seasons.first().copied());
                if let Some(season) = current_season {
                    for video in meta
                        .videos
                        .iter()
                        .filter(|v| v.season.unwrap_or(1) == season)
                        .take(24)
                    {
                        if let Some(url) = &video.thumbnail {
                            self.ensure_image(ctx, url, ImageKind::Poster);
                        }
                    }
                }
            }
        }

        let elapsed = (now - details.opened_at).max(0.0) as f32;
        let t = (elapsed / 0.30).clamp(0.0, 1.0);
        let ease = theme::ease_out(t);
        if t < 1.0 {
            ctx.request_repaint();
        }

        let width = (screen.width() - 72.0).clamp(640.0, 920.0);
        let pos = Pos2::new(screen.center().x - width * 0.5, 36.0);
        let max_h = (screen.height() - 72.0).max(320.0);
        let modal_id = Id::unique(("details-modal", details.nonce));

        let mut actions: Vec<ModalAction> = Vec::new();

        // Backdrop: dim the page and close on click outside the panel.
        egui::Area::new(Id::unique(("details-backdrop", details.nonce)))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, (188.0 * ease) as u8),
                );
                if response.clicked() {
                    actions.push(ModalAction::Close);
                }
            });

        // Scale/fade the modal panel around the screen center.
        let scale = 0.94 + 0.06 * ease;
        let translation =
            screen.center().to_vec2() * (1.0 - scale) + Vec2::new(0.0, (1.0 - ease) * 22.0);
        let layer = egui::LayerId::new(Order::Foreground, modal_id);
        ctx.set_transform_layer(layer, TSTransform::new(translation, scale));

        let textures = &self.textures;
        let meta_ready = matches!(meta_state, LoadState::Ready(_));
        let list_item = match &meta_state {
            LoadState::Ready(meta) => meta.preview.clone(),
            _ => details.preview.clone(),
        };
        let watchlisted = self.is_in_list("watchlist", &list_item);
        let favorited = self.is_in_list("favorite", &list_item);
        let watched = self.is_watched(&list_item.media_type, &list_item.id);

        egui::Area::new(modal_id)
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.set_opacity(ease.clamp(0.0, 1.0));
                let frame = Frame::new()
                    .fill(Color32::from_rgb(24, 24, 24))
                    .corner_radius(CornerRadius::same(8))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 16],
                        blur: 64,
                        spread: 0,
                        color: Color32::from_black_alpha(205),
                    })
                    .inner_margin(Margin::same(0));
                frame.show(ui, |ui| {
                    let max_rect = Rect::from_min_size(
                        ui.available_rect_before_wrap().min,
                        Vec2::new(width, max_h),
                    );
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(max_rect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                            ScrollArea::vertical()
                                .id_salt(("details-scroll", details.nonce))
                                .max_height(max_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.set_width(width);
                                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                                    self.details_scroll_content(
                                        ui,
                                        ctx,
                                        &details,
                                        &meta_state,
                                        &list_item,
                                        watchlisted,
                                        favorited,
                                        watched,
                                        meta_ready,
                                        textures,
                                        &mut actions,
                                    );
                                });
                        },
                    );
                });
            });
        // Fixed close button, pinned to the modal corner while content scrolls.
        let close_layer = Id::unique(("details-close", details.nonce));
        egui::Area::new(close_layer)
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(pos.x + width - 54.0, pos.y + 14.0))
            .show(ctx, |ui| {
                ui.set_opacity(ease.clamp(0.0, 1.0));
                if widgets::round_icon_button(ui, 36.0, Icon::Close, RoundStyle::Glass, "Close")
                    .clicked()
                {
                    actions.push(ModalAction::Close);
                }
            });
        let _ = modal_id;

        // Apply collected actions after all immutable borrows ended.
        for action in actions {
            match action {
                ModalAction::Close => {
                    self.details = None;
                    self.clear_hover();
                }
                ModalAction::ToggleList(kind) => {
                    self.toggle_library(ctx, kind, &list_item);
                }
                ModalAction::ToggleWatched => {
                    self.toggle_watched(ctx, &list_item);
                }
                ModalAction::Play => {
                    if let Some(details) = self.details.as_mut() {
                        if is_episodic_type(&details.media_type) && details.episode_id.is_none() {
                            continue;
                        }
                        details.streams_open = true;
                        details.scroll_to_sources = true;
                    }
                }
                ModalAction::RetryMeta => {
                    self.metas.remove(&key);
                    self.ensure_meta(ctx, &details.media_type, &details.id);
                }
                ModalAction::SelectSeason(season) => {
                    let first_episode = match &meta_state {
                        LoadState::Ready(meta) => meta
                            .videos
                            .iter()
                            .filter(|video| video.season.unwrap_or(1) == season)
                            .min_by_key(|video| video.episode.unwrap_or(u32::MAX))
                            .map(|video| video.id.clone()),
                        _ => None,
                    };
                    if let Some(details) = self.details.as_mut() {
                        details.season = Some(season);
                        details.episode_id = first_episode;
                        details.streams_open = true;
                        details.scroll_to_sources = true;
                        details.stream_show_all = false;
                    }
                }
                ModalAction::SelectEpisode(episode_id) => {
                    let season = match &meta_state {
                        LoadState::Ready(meta) => meta
                            .videos
                            .iter()
                            .find(|video| video.id == episode_id)
                            .map(|video| video.season.unwrap_or(1)),
                        _ => None,
                    };
                    if let Some(details) = self.details.as_mut() {
                        details.episode_id = Some(episode_id);
                        if let Some(season) = season {
                            details.season = Some(season);
                        }
                        details.streams_open = true;
                        details.scroll_to_sources = true;
                        details.stream_show_all = false;
                    }
                }
                ModalAction::RetryStreams(target) => {
                    if let Some(details) = self.details.as_mut() {
                        details.streams.remove(&target);
                    }
                }
                ModalAction::PlayStream(target) => {
                    self.start_playback(ctx, *target);
                }
                ModalAction::ScrollDone => {
                    if let Some(details) = self.details.as_mut() {
                        details.scroll_to_sources = false;
                    }
                }
                ModalAction::SetStreamFilter(filter) => {
                    if let Some(details) = self.details.as_mut() {
                        details.stream_filter = filter;
                        details.stream_show_all = false;
                    }
                }
                ModalAction::SetStreamSort(sort) => {
                    if let Some(details) = self.details.as_mut() {
                        details.stream_sort = sort;
                        details.stream_show_all = false;
                    }
                }
                ModalAction::ShowAllStreams => {
                    if let Some(details) = self.details.as_mut() {
                        details.stream_show_all = true;
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn details_scroll_content(
        &self,
        ui: &mut Ui,
        ctx: &egui::Context,
        details: &DetailsState,
        meta_state: &LoadState<MetaDetail>,
        list_item: &MetaPreview,
        watchlisted: bool,
        favorited: bool,
        watched: bool,
        meta_ready: bool,
        textures: &HashMap<String, TextureHandle>,
        actions: &mut Vec<ModalAction>,
    ) {
        let width = ui.available_width();
        let screen_h = ctx.content_rect().height();
        let hero_h = (screen_h * 0.36).clamp(250.0, 360.0);
        let (hero_rect, _) = ui.allocate_exact_size(Vec2::new(width, hero_h), Sense::hover());

        let meta_preview = match meta_state {
            LoadState::Ready(meta) => Some(&meta.preview),
            _ => None,
        };
        let preview = meta_preview.unwrap_or(&details.preview);
        let backdrop_url = preview.background.as_deref().or(preview.poster.as_deref());
        let backdrop_tex = backdrop_url.and_then(|url| textures.get(url));
        let painter = ui.painter_at(hero_rect);
        painter.rect_filled(hero_rect, 0.0, Color32::from_rgb(28, 28, 28));
        if let Some(tex) = backdrop_tex {
            theme::paint_cover(&painter, tex, hero_rect, Color32::WHITE);
        } else {
            theme::vertical_gradient(
                &painter,
                hero_rect,
                Color32::from_rgb(38, 18, 20),
                Color32::from_rgb(24, 24, 24),
            );
        }
        theme::vertical_gradient(
            &painter,
            Rect::from_min_max(
                Pos2::new(hero_rect.left(), hero_rect.top() + hero_h * 0.42),
                hero_rect.max,
            ),
            Color32::from_rgba_unmultiplied(24, 24, 24, 0),
            Color32::from_rgb(24, 24, 24),
        );
        theme::vertical_gradient(
            &painter,
            Rect::from_min_size(hero_rect.min, Vec2::new(hero_rect.width(), 110.0)),
            Color32::from_rgba_unmultiplied(0, 0, 0, 120),
            Color32::from_rgba_unmultiplied(0, 0, 0, 0),
        );

        // Title and action buttons
        let title_font = theme::heading_font((width * 0.050).clamp(30.0, 50.0));
        let title_galley = painter.layout(
            preview.name.clone(),
            title_font,
            Color32::WHITE,
            width - 88.0,
        );
        let title_h = title_galley.size().y;
        let buttons_h = if meta_ready { 48.0 } else { 0.0 };
        let title_y =
            hero_rect.bottom() - 24.0 - buttons_h - if meta_ready { 16.0 } else { 0.0 } - title_h;
        let title_x = hero_rect.left() + 44.0;
        painter.galley(
            Pos2::new(title_x, title_y.max(hero_rect.top() + 60.0)),
            title_galley,
            Color32::WHITE,
        );
        if meta_ready {
            let button_rect = Rect::from_min_size(
                Pos2::new(title_x, hero_rect.bottom() - 24.0 - 48.0),
                Vec2::new(440.0, 48.0),
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(button_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if widgets::light_button(ui, "Play", true, Some(Icon::Play)) {
                        actions.push(ModalAction::Play);
                    }
                    if widgets::round_icon_button(
                        ui,
                        44.0,
                        if watchlisted { Icon::Check } else { Icon::Plus },
                        if watchlisted {
                            RoundStyle::Active
                        } else {
                            RoundStyle::Glass
                        },
                        if watchlisted {
                            "Remove from My List"
                        } else {
                            "Add to My List"
                        },
                    )
                    .clicked()
                    {
                        actions.push(ModalAction::ToggleList("watchlist"));
                    }
                    if widgets::round_icon_button(
                        ui,
                        44.0,
                        Icon::Star,
                        if favorited {
                            RoundStyle::Active
                        } else {
                            RoundStyle::Glass
                        },
                        if favorited {
                            "Remove from favorites"
                        } else {
                            "Add to favorites"
                        },
                    )
                    .clicked()
                    {
                        actions.push(ModalAction::ToggleList("favorite"));
                    }
                    if widgets::round_icon_button(
                        ui,
                        44.0,
                        Icon::Check,
                        if watched {
                            RoundStyle::Active
                        } else {
                            RoundStyle::Glass
                        },
                        if watched {
                            "Mark as unwatched"
                        } else {
                            "Mark as watched"
                        },
                    )
                    .clicked()
                    {
                        actions.push(ModalAction::ToggleWatched);
                    }
                },
            );
        }

        // Body
        Frame::new()
            .inner_margin(Margin {
                left: 44,
                right: 44,
                top: 8,
                bottom: 38,
            })
            .show(ui, |ui| {
                ui.set_width(width - 88.0);
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);

                match meta_state {
                    LoadState::Loading | LoadState::Error(_) if !meta_ready => {}
                    _ => {}
                }
                match meta_state {
                    LoadState::Loading => {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            widgets::spinner(ui, 20.0);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Loading details…")
                                    .font(theme::body_font(14.0))
                                    .color(theme::MUTED),
                            );
                        });
                        ui.add_space(20.0);
                    }
                    LoadState::Error(err) => {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(err.clone())
                                .font(theme::body_font(14.0))
                                .color(theme::ERROR),
                        );
                        ui.add_space(12.0);
                        if widgets::glass_button(ui, "Retry", false, Some(Icon::RotateForward)) {
                            actions.push(ModalAction::RetryMeta);
                        }
                        ui.add_space(18.0);
                    }
                    LoadState::Ready(meta) => {
                        self.modal_meta_body(ui, ctx, details, meta, textures, actions);
                        return;
                    }
                }

                // Even if metadata failed, allow sources for movies when they were loaded.
                self.modal_sources(ui, details, meta_state, textures, list_item, actions);
            });
    }

    fn modal_meta_body(
        &self,
        ui: &mut Ui,
        _ctx: &egui::Context,
        details: &DetailsState,
        meta: &MetaDetail,
        textures: &HashMap<String, TextureHandle>,
        actions: &mut Vec<ModalAction>,
    ) {
        let body_w = ui.available_width();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(70, 211, 105, 20))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(70, 211, 105, 90),
                ))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(match details.media_type.as_str() {
                            "series" => "SERIES",
                            "anime" => "ANIME",
                            _ => "FILM",
                        })
                        .font(theme::body_font(11.0))
                        .color(theme::GREEN),
                    );
                });
            let mut parts: Vec<String> = Vec::new();
            if let Some(release) = &meta.preview.release_info {
                parts.push(release.clone());
            }
            if let Some(runtime) = &meta.runtime {
                parts.push(runtime.clone());
            }
            if let Some(rating) = &meta.preview.imdb_rating {
                parts.push(format!("IMDb {rating}"));
            }
            if !parts.is_empty() {
                ui.label(
                    RichText::new(parts.join("  ·  "))
                        .font(theme::body_font(14.0))
                        .color(Color32::from_rgb(188, 188, 188)),
                );
            }
        });
        ui.add_space(14.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 28.0;
            ui.vertical(|ui| {
                ui.set_width(body_w * 0.60);
                ui.spacing_mut().item_spacing.y = 8.0;
                if let Some(description) = &meta.preview.description {
                    ui.label(
                        RichText::new(description)
                            .font(theme::body_font(15.5))
                            .color(Color32::from_rgb(231, 231, 231)),
                    );
                }
            });
            ui.vertical(|ui| {
                ui.set_width(body_w * 0.36);
                ui.spacing_mut().item_spacing.y = 7.0;
                if !meta.preview.genres.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        ui.label(
                            RichText::new("Genres:")
                                .font(theme::body_font(13.5))
                                .color(theme::DIM),
                        );
                        ui.label(
                            RichText::new(meta.preview.genres.join(", "))
                                .font(theme::body_font(13.5))
                                .color(theme::MUTED),
                        );
                    });
                }
                if !meta.director.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Director: {}",
                            meta.director
                                .iter()
                                .take(3)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                        .font(theme::body_font(13.5))
                        .color(theme::MUTED),
                    );
                }
                if !meta.cast.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Cast: {}",
                            meta.cast
                                .iter()
                                .take(5)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                        .font(theme::body_font(13.5))
                        .color(theme::MUTED),
                    );
                }
            });
        });
        ui.add_space(18.0);

        if is_episodic_type(&details.media_type) && !meta.videos.is_empty() {
            self.modal_episodes(ui, details, meta, textures, actions);
        }
        ui.add_space(8.0);
        self.modal_sources(
            ui,
            details,
            &LoadState::Ready(meta.clone()),
            textures,
            &meta.preview,
            actions,
        );
    }

    fn modal_episodes(
        &self,
        ui: &mut Ui,
        details: &DetailsState,
        meta: &MetaDetail,
        textures: &HashMap<String, TextureHandle>,
        actions: &mut Vec<ModalAction>,
    ) {
        let mut seasons: Vec<u32> = meta.videos.iter().map(|v| v.season.unwrap_or(1)).collect();
        seasons.sort_unstable();
        seasons.dedup();
        let current_season = details
            .season
            .filter(|s| seasons.contains(s))
            .or_else(|| {
                details
                    .episode_id
                    .as_deref()
                    .and_then(|id| meta.videos.iter().find(|v| v.id == id))
                    .map(|v| v.season.unwrap_or(1))
            })
            .or_else(|| seasons.first().copied());

        let (sep_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter()
            .rect_filled(sep_rect, 0.0, theme::alpha(Color32::WHITE, 0.08));
        ui.add_space(16.0);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Episodes")
                    .font(theme::body_font(19.0))
                    .color(Color32::WHITE),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(season) = current_season {
                    let selected_text = format!("Season {season}");
                    egui::ComboBox::from_id_salt(("season-select", details.nonce))
                        .selected_text(
                            RichText::new(selected_text)
                                .font(theme::body_font(13.5))
                                .color(Color32::WHITE),
                        )
                        .width(128.0)
                        .show_ui(ui, |ui| {
                            for option in &seasons {
                                if ui
                                    .selectable_label(*option == season, format!("Season {option}"))
                                    .clicked()
                                    && *option != season
                                {
                                    actions.push(ModalAction::SelectSeason(*option));
                                }
                            }
                        });
                }
            });
        });
        ui.add_space(8.0);

        let Some(season) = current_season else {
            return;
        };
        let mut episodes: Vec<&Video> = meta
            .videos
            .iter()
            .filter(|video| video.season.unwrap_or(1) == season)
            .collect();
        episodes.sort_by_key(|video| video.episode.unwrap_or(u32::MAX));

        let (list_top, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter()
            .rect_filled(list_top, 0.0, theme::alpha(Color32::WHITE, 0.08));
        let row_h = 88.0;
        for video in episodes {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
            let selected = details.episode_id.as_deref() == Some(video.id.as_str());
            let hover = ui.ctx().animate_bool_with_time(
                response.id.with("hover"),
                response.hovered(),
                0.14,
            );
            let painter = ui.painter();
            if selected {
                painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(229, 9, 20, 23));
                painter.rect_filled(
                    Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                    0.0,
                    theme::ACCENT,
                );
            } else if hover > 0.01 {
                painter.rect_filled(
                    rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (16.0 * hover) as u8),
                );
            }
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 1.0), rect.max),
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            );

            // Number
            let num = video
                .episode
                .map(|ep| format!("{ep:02}"))
                .unwrap_or_else(|| "—".into());
            painter.text(
                Pos2::new(rect.left() + 30.0, rect.center().y),
                Align2::CENTER_CENTER,
                num,
                theme::body_font(16.0),
                theme::MUTED,
            );

            // Thumbnail
            let thumb_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 54.0, rect.center().y - 35.0),
                Vec2::new(124.0, 70.0),
            );
            painter.rect_filled(
                thumb_rect,
                CornerRadius::same(3),
                Color32::from_rgb(44, 44, 44),
            );
            if let Some(tex) = video.thumbnail.as_deref().and_then(|url| textures.get(url)) {
                theme::paint_cover(painter, tex, thumb_rect, Color32::WHITE);
            } else {
                painter.circle_stroke(
                    thumb_rect.center(),
                    12.0,
                    Stroke::new(1.5, Color32::from_rgb(146, 146, 146)),
                );
            }

            // Title + overview
            let text_x = thumb_rect.right() + 16.0;
            let text_w = (rect.right() - text_x - 56.0).max(80.0);
            let title = video
                .title
                .clone()
                .unwrap_or_else(|| format!("Episode {}", video.episode.unwrap_or(0)));
            let title_galley = painter.layout_no_wrap(
                theme::truncate(&title, 58),
                theme::body_font(14.5),
                Color32::from_rgb(243, 243, 243),
            );
            let title_y = if video.overview.is_some() {
                rect.center().y - 26.0
            } else {
                rect.center().y - title_galley.size().y * 0.5
            };
            painter.galley(Pos2::new(text_x, title_y), title_galley, Color32::WHITE);
            if let Some(overview) = &video.overview {
                let galley = painter.layout(
                    theme::truncate(overview, 170),
                    theme::body_font(12.5),
                    Color32::from_rgb(168, 168, 168),
                    text_w,
                );
                painter.galley(Pos2::new(text_x, title_y + 22.0), galley, theme::MUTED);
            }

            // Hover play affordance
            if hover > 0.05 || selected {
                let alpha = if selected { 1.0 } else { hover };
                let center = Pos2::new(rect.right() - 32.0, rect.center().y);
                painter.circle_stroke(
                    center,
                    17.0,
                    Stroke::new(1.0, theme::alpha(Color32::WHITE, alpha * 0.7)),
                );
                super::widgets::paint_icon(
                    painter,
                    center,
                    17.0,
                    Icon::Play,
                    theme::alpha(Color32::WHITE, alpha),
                    true,
                );
            }

            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                actions.push(ModalAction::SelectEpisode(video.id.clone()));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn modal_sources(
        &self,
        ui: &mut Ui,
        details: &DetailsState,
        meta_state: &LoadState<MetaDetail>,
        textures: &HashMap<String, TextureHandle>,
        list_item: &MetaPreview,
        actions: &mut Vec<ModalAction>,
    ) {
        let _ = textures;
        if !details.streams_open {
            return;
        }
        let Some(target) = (if is_episodic_type(&details.media_type) {
            details.episode_id.clone()
        } else {
            Some(details.id.clone())
        }) else {
            return;
        };

        let (sep_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter()
            .rect_filled(sep_rect, 0.0, theme::alpha(Color32::WHITE, 0.08));
        ui.add_space(18.0);
        let heading_top = ui.cursor().top();
        ui.label(
            RichText::new("Sources")
                .font(theme::body_font(19.0))
                .color(Color32::WHITE),
        );
        let subtitle = if is_episodic_type(&details.media_type) {
            let video = match meta_state {
                LoadState::Ready(meta) => meta.videos.iter().find(|v| v.id == target),
                _ => None,
            };
            if let Some(video) = video {
                let label = match (video.season, video.episode) {
                    (Some(s), Some(e)) => format!("S{s}E{e}"),
                    _ => String::new(),
                };
                let title = video.title.clone().unwrap_or_default();
                format!(
                    "{label}{}{}",
                    if title.is_empty() { "" } else { " · " },
                    theme::truncate(&title, 64)
                )
            } else {
                list_item.name.clone()
            }
        } else {
            list_item.name.clone()
        };
        ui.label(
            RichText::new(subtitle)
                .font(theme::body_font(13.0))
                .color(theme::MUTED),
        );
        ui.add_space(10.0);

        if details.scroll_to_sources {
            let heading_rect = Rect::from_min_size(
                Pos2::new(ui.min_rect().left(), heading_top),
                Vec2::new(ui.available_width(), 54.0),
            );
            ui.scroll_to_rect(heading_rect, Some(Align::Min));
            actions.push(ModalAction::ScrollDone);
        }

        match details.streams.get(&target) {
            Some(LoadState::Ready(list)) if !list.is_empty() => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for filter in StreamFilter::ALL {
                        if widgets::choice_chip(ui, filter.label(), details.stream_filter == filter)
                        {
                            actions.push(ModalAction::SetStreamFilter(filter));
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    ui.label(
                        RichText::new("Sort")
                            .font(theme::body_font(12.5))
                            .color(theme::MUTED),
                    );
                    for sort in StreamSort::ALL {
                        if widgets::choice_chip(ui, sort.label(), details.stream_sort == sort) {
                            actions.push(ModalAction::SetStreamSort(sort));
                        }
                    }
                });
                ui.add_space(10.0);
                let mut entries: Vec<&AnnotatedStream> = list
                    .iter()
                    .filter(|entry| details.stream_filter.matches(&entry.stream))
                    .collect();
                match details.stream_sort {
                    StreamSort::Default => {}
                    StreamSort::Seeders => {
                        entries.sort_by(|a, b| {
                            b.stream
                                .seeders()
                                .unwrap_or(0)
                                .cmp(&a.stream.seeders().unwrap_or(0))
                        });
                    }
                    StreamSort::Size => {
                        entries.sort_by(|a, b| {
                            b.stream
                                .size_bytes()
                                .unwrap_or(0)
                                .cmp(&a.stream.size_bytes().unwrap_or(0))
                        });
                    }
                    StreamSort::Quality => {
                        entries.sort_by(|a, b| {
                            b.stream
                                .quality_rank()
                                .cmp(&a.stream.quality_rank())
                                .then_with(|| {
                                    b.stream
                                        .seeders()
                                        .unwrap_or(0)
                                        .cmp(&a.stream.seeders().unwrap_or(0))
                                })
                        });
                    }
                }
                if entries.is_empty() {
                    ui.label(
                        RichText::new("No sources match this filter.")
                            .font(theme::body_font(14.0))
                            .color(theme::MUTED),
                    );
                } else {
                    // Rendering hundreds of immediate-mode rows every frame
                    // stalls the UI; show the first page instantly and let the
                    // user expand the rest on demand.
                    let total = entries.len();
                    let visible = if details.stream_show_all {
                        total
                    } else {
                        total.min(40)
                    };
                    for (index, entry) in entries.into_iter().take(visible).enumerate() {
                        self.modal_stream_row(
                            ui, details, meta_state, list_item, entry, index, actions,
                        );
                        ui.add_space(8.0);
                    }
                    if !details.stream_show_all && total > visible {
                        if widgets::glass_button(
                            ui,
                            &format!("Show all {total} sources"),
                            false,
                            Some(Icon::ChevronRight),
                        ) {
                            actions.push(ModalAction::ShowAllStreams);
                        }
                        ui.add_space(8.0);
                    }
                }
            }
            Some(LoadState::Ready(_)) => {
                ui.label(
                    RichText::new("No playable sources found for this title.")
                        .font(theme::body_font(14.0))
                        .color(theme::MUTED),
                );
            }
            Some(LoadState::Loading) | None => {
                for _ in 0..2 {
                    widgets::skeleton(ui, Vec2::new(ui.available_width(), 72.0));
                    ui.add_space(8.0);
                }
                ui.horizontal(|ui| {
                    widgets::spinner(ui, 18.0);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Asking add-ons for sources…")
                            .font(theme::body_font(13.0))
                            .color(theme::MUTED),
                    );
                });
                ctx_repaint(ui);
            }
            Some(LoadState::Error(err)) => {
                ui.label(
                    RichText::new(theme::truncate(err, 220))
                        .font(theme::body_font(13.5))
                        .color(theme::ERROR),
                );
                ui.add_space(8.0);
                if widgets::glass_button(ui, "Retry", false, Some(Icon::RotateForward)) {
                    actions.push(ModalAction::RetryStreams(target.clone()));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn modal_stream_row(
        &self,
        ui: &mut Ui,
        details: &DetailsState,
        meta_state: &LoadState<MetaDetail>,
        list_item: &MetaPreview,
        entry: &AnnotatedStream,
        index: usize,
        actions: &mut Vec<ModalAction>,
    ) {
        let stream = &entry.stream;
        Frame::new()
            .fill(Color32::from_rgb(32, 32, 32))
            .stroke(Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            ))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 150.0).max(120.0));
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            badge(ui, &entry.addon_name.to_uppercase(), true);
                            if let Some(name) = &stream.name {
                                if !name.trim().is_empty() {
                                    badge(ui, &name.to_uppercase(), false);
                                }
                            }
                            if stream.info_hash.is_some() && stream.url.is_none() {
                                badge(ui, "TORRENT", false);
                            }
                            if let Some(seeders) = stream.seeders() {
                                badge(ui, &format!("SEEDERS {seeders}"), false);
                            }
                            if let Some(size) = stream.file_size_label() {
                                badge(ui, &size.to_uppercase(), false);
                            }
                            if let Some(provider) = stream.provider_label() {
                                badge(ui, &provider.to_uppercase(), false);
                            }
                        });
                        let title = stream
                            .title
                            .clone()
                            .filter(|t| !t.trim().is_empty())
                            .unwrap_or_else(|| "Source".into());
                        ui.label(
                            RichText::new(title)
                                .font(theme::body_font(14.5))
                                .color(Color32::WHITE),
                        );
                        if let Some(desc) = &stream.description {
                            if !desc.trim().is_empty() {
                                ui.label(
                                    RichText::new(theme::truncate(desc, 190))
                                        .font(theme::body_font(12.5))
                                        .color(Color32::from_rgb(169, 169, 169)),
                                );
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let blocked = stream
                            .description
                            .as_deref()
                            .map(|d| d.contains("blocked by LAFLIX"))
                            .unwrap_or(false);
                        let torrent =
                            !blocked && stream.url.is_none() && stream.info_hash.is_some();
                        let playable = !blocked && (stream.url.is_some() || torrent);
                        if playable {
                            if widgets::light_button(ui, "Play", false, Some(Icon::Play)) {
                                let title = {
                                    let base = list_item.name.clone();
                                    if is_episodic_type(&details.media_type) {
                                        if let LoadState::Ready(meta) = meta_state {
                                            if let Some(video) = meta.videos.iter().find(|v| {
                                                Some(v.id.as_str()) == details.episode_id.as_deref()
                                            }) {
                                                let label = match (video.season, video.episode) {
                                                    (Some(s), Some(e)) => format!("S{s}E{e}"),
                                                    (None, Some(e)) => format!("E{e}"),
                                                    _ => String::new(),
                                                };
                                                let ep_title =
                                                    video.title.clone().unwrap_or_default();
                                                format!(
                                                    "{base} · {label}{}{}",
                                                    if ep_title.is_empty() { "" } else { " · " },
                                                    ep_title
                                                )
                                            } else {
                                                base
                                            }
                                        } else {
                                            base
                                        }
                                    } else {
                                        base
                                    }
                                };
                                actions.push(ModalAction::PlayStream(Box::new(PlaybackTarget {
                                    url: stream.url.clone().unwrap_or_default(),
                                    title,
                                    media_type: details.media_type.clone(),
                                    media_id: details.id.clone(),
                                    poster: list_item.poster.clone(),
                                    addon_name: entry.addon_name.clone(),
                                    seeders: stream.seeders(),
                                    file_size: stream.file_size_label(),
                                    series_id: if is_episodic_type(&details.media_type) {
                                        Some(details.id.clone())
                                    } else {
                                        None
                                    },
                                    series_name: if is_episodic_type(&details.media_type) {
                                        Some(list_item.name.clone())
                                    } else {
                                        None
                                    },
                                    episode_id: if is_episodic_type(&details.media_type) {
                                        details.episode_id.clone()
                                    } else {
                                        None
                                    },
                                    torrent_hash: if torrent {
                                        stream.info_hash.clone()
                                    } else {
                                        None
                                    },
                                    torrent_file_index: if torrent {
                                        stream.file_idx
                                    } else {
                                        None
                                    },
                                })));
                            }
                        } else {
                            let label = if blocked {
                                "Blocked"
                            } else if stream.external_url.is_some() {
                                "External only"
                            } else {
                                "Unavailable"
                            };
                            Frame::new()
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                                ))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(label)
                                            .font(theme::body_font(12.5))
                                            .color(Color32::from_rgb(141, 141, 141)),
                                    );
                                });
                        }
                    });
                });
            });
        let _ = index;
    }
}

fn badge(ui: &mut Ui, text: &str, red: bool) {
    let (fill, stroke, color) = if red {
        (
            Color32::from_rgba_unmultiplied(229, 9, 20, 46),
            Color32::from_rgba_unmultiplied(229, 9, 20, 100),
            Color32::from_rgb(255, 122, 128),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            Color32::from_rgb(216, 216, 216),
        )
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .font(theme::body_font(10.5))
                    .color(color),
            );
        });
}

fn ctx_repaint(ui: &Ui) {
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(60));
}
