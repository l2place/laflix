use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::app::{
    catalog_key, filter_browser_addons, AnnotatedStream, BrowserFilter, CatalogOption,
    CategoryMenu, CategorySort, ImageKind, LaflixApp, LibraryTab, LoadState, Page, SearchKind,
};
use crate::theme;
use crate::ui::home::paint_grid;
use crate::ui::widgets::{self, Icon, RoundStyle};
use laflix_addons::CURATED_ADDONS;
use laflix_core::models::{InstalledAddon, Manifest, MetaPreview};

fn page_scaffold(
    ui: &mut Ui,
    ctx: &egui::Context,
    now: f64,
    page_changed_at: f64,
    page_nonce: u64,
    id: &str,
    body: impl FnOnce(&mut Ui),
) {
    let screen_w = ui.available_width();
    let margin = (screen_w * 0.04).clamp(24.0, 72.0);
    let content_w = (screen_w - margin * 2.0).max(320.0);
    let t = ((now - page_changed_at) / 0.35).clamp(0.0, 1.0) as f32;
    let ease = theme::ease_out(t);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ScrollArea::vertical()
        .id_salt(("page-scroll", id, page_nonce))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(92.0 + (1.0 - ease) * 14.0);
            ui.horizontal(|ui| {
                ui.add_space(margin);
                ui.vertical(|ui| {
                    ui.set_width(content_w);
                    ui.set_opacity(0.22 + 0.78 * ease);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    body(ui);
                    ui.add_space(40.0);
                });
            });
            ui.add_space(30.0);
        });
}

impl LaflixApp {
    pub(crate) fn view_discover(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        if self.discover_options.is_empty() {
            self.rebuild_discovery();
        }
        if self.discover_options.is_empty() {
            let mut open_addons = false;
            page_scaffold(
                ui,
                ctx,
                now,
                self.page_changed_at,
                self.page_nonce,
                "discover",
                |ui| {
                    page_header(
                        ui,
                        "Discover",
                        "Every catalog from every add-on you have enabled.",
                    );
                    if empty_state_with_button(
                        ui,
                        ctx,
                        "No catalogs available",
                        "Install a metadata add-on such as Cinemeta to unlock Discover.",
                        "Browse add-ons",
                    ) {
                        open_addons = true;
                    }
                },
            );
            if open_addons {
                self.navigate_to(ctx, Page::Addons, now);
            }
            return;
        }
        let options = self.discover_options.clone();
        let selected_idx = self.discover_selected.min(options.len() - 1);
        let selected = options[selected_idx].clone();
        self.ensure_catalog(
            ctx,
            &selected.key,
            &selected.addon_id,
            &selected.media_type,
            &selected.catalog_id,
            true,
        );
        let mut poster_urls: Vec<String> = Vec::new();
        if let Some(LoadState::Ready(items)) = self.discover_items.get(&selected.key) {
            poster_urls.extend(items.iter().take(48).filter_map(|item| item.poster.clone()));
        }
        for url in poster_urls {
            self.ensure_image(ctx, &url, ImageKind::Poster);
        }

        let mut new_selected: Option<usize> = None;
        let mut clicked: Option<MetaPreview> = None;
        let mut retry = false;
        let textures = &self.textures;
        page_scaffold(
            ui,
            ctx,
            now,
            self.page_changed_at,
            self.page_nonce,
            "discover",
            |ui| {
                page_header(
                    ui,
                    "Discover",
                    "Every catalog from every add-on you have enabled.",
                );
                ui.add_space(4.0);
                if let Some(index) = discover_tab_row(ui, &options, selected_idx) {
                    new_selected = Some(index);
                }
                let (line, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter()
                    .rect_filled(line, 0.0, theme::alpha(Color32::WHITE, 0.1));
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {}",
                        selected.addon_name, selected.label, selected.type_label
                    ))
                    .font(theme::body_font(14.0))
                    .color(theme::MUTED),
                );
                ui.add_space(10.0);

                match self.discover_items.get(&selected.key) {
                    Some(LoadState::Ready(items)) => {
                        if items.is_empty() {
                            empty_state_simple(
                                ui,
                                ctx,
                                "This catalog is empty",
                                "Try another catalog tab above.",
                            );
                        } else {
                            let result = paint_grid(
                                ui,
                                ctx,
                                &format!("discover-{}", selected.key),
                                items,
                                textures,
                            );
                            clicked = result.clicked;
                        }
                    }
                    Some(LoadState::Loading) | None => {
                        paint_skeleton_grid(ui, ctx, 14);
                    }
                    Some(LoadState::Error(err)) => {
                        ui.label(
                            RichText::new(theme::truncate(err, 200))
                                .font(theme::body_font(14.0))
                                .color(theme::ERROR),
                        );
                        ui.add_space(10.0);
                        if widgets::glass_button(ui, "Retry", false, Some(Icon::RotateForward)) {
                            retry = true;
                        }
                    }
                }
            },
        );

        if let Some(index) = new_selected {
            self.discover_selected = index;
            let option = self.discover_options[index].clone();
            self.ensure_catalog(
                ctx,
                &option.key,
                &option.addon_id,
                &option.media_type,
                &option.catalog_id,
                true,
            );
        }
        if retry {
            self.discover_items.remove(&selected.key);
        }
        if let Some(item) = clicked {
            self.open_details(ctx, item, false);
        }
    }

    pub(crate) fn view_categories(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        if self.discover_options.is_empty() {
            self.rebuild_discovery();
        }
        if self.discover_options.is_empty() {
            let mut open_addons = false;
            page_scaffold(
                ui,
                ctx,
                now,
                self.page_changed_at,
                self.page_nonce,
                "categories",
                |ui| {
                    page_header(
                        ui,
                        "Categories",
                        "Browse every catalog, genre and year from your add-ons.",
                    );
                    if empty_state_with_button(
                        ui,
                        ctx,
                        "No catalogs available",
                        "Install a catalog add-on such as Cinemeta to unlock Categories.",
                        "Browse add-ons",
                    ) {
                        open_addons = true;
                    }
                },
            );
            if open_addons {
                self.navigate_to(ctx, Page::Addons, now);
            }
            return;
        }
        self.sync_categories_page(ctx);

        let options: Vec<CatalogOption> = self
            .discover_options
            .iter()
            .filter(|option| option.supported)
            .cloned()
            .collect();
        let types = self.category_types();
        let active_type = self.categories_type.clone();
        let selected = match self.category_catalog() {
            Some(option) => option,
            None => return,
        };
        let selected_key = selected.key.clone();
        let current_genre = self.categories.genre.clone();
        let current_sort = self.categories.sort;
        let genre_required = selected.genre_required;
        let paginated = selected.paginated;
        let genres = selected.genres.clone();
        let loading = self.categories.loading;
        let loading_more = self.categories.loading_more;
        let exhausted = self.categories.exhausted;
        let load_error = self.categories.error.clone();
        let item_count = self.categories.items.len();
        let genres_are_years = !genres.is_empty()
            && genres
                .iter()
                .all(|value| value.len() == 4 && value.chars().all(|c| c.is_ascii_digit()));

        let mut new_type: Option<String> = None;
        let mut new_catalog: Option<String> = None;
        let mut new_genre: Option<String> = None;
        let mut new_sort: Option<CategorySort> = None;
        let mut clear_filters = false;
        let mut retry = false;
        let mut load_more = false;
        let mut clicked: Option<MetaPreview> = None;
        let mut swallow_click = false;
        let textures = &self.textures;
        let category_items = &self.categories.items;
        let category_genre = &mut self.categories.genre;
        let filters_hidden_ref = &mut self.categories.filters_hidden;
        let open_menu_ref = &mut self.categories.open_menu;

        page_scaffold(
            ui,
            ctx,
            now,
            self.page_changed_at,
            self.page_nonce,
            "categories",
            |ui| {
                page_header(
                    ui,
                    "Categories",
                    "Every catalog, genre and year from all of your add-ons — browse, filter, sort and keep loading.",
                );

                // Content type pills on the left, filter controls on the right.
                let default_genre = if genre_required {
                    genres.first().cloned().unwrap_or_default()
                } else {
                    String::new()
                };
                let genre_is_custom = *category_genre != default_genre && !genres.is_empty();
                let panel_active = usize::from(genre_is_custom)
                    + usize::from(current_sort != CategorySort::Default);
                let any_active = panel_active > 0;
                let hiding = *filters_hidden_ref;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for (value, label) in &types {
                        if widgets::choice_chip(ui, label, active_type == *value) {
                            new_type = Some(value.clone());
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        if filter_toggle(ui, !hiding, panel_active) {
                            *filters_hidden_ref = !hiding;
                        }
                        if any_active && widgets::choice_chip(ui, "Clear", false) {
                            clear_filters = true;
                        }
                    });
                });

                // Filter selects — Catalog, Genre/Year and Sort each open a dropdown list.
                if !hiding {
                    ui.add_space(12.0);
                    let mut menu_state = *open_menu_ref;
                    let mut opened_fresh = false;
                    let mut cat_rect: Option<Rect> = None;
                    let mut genre_rect: Option<Rect> = None;
                    let mut sort_rect: Option<Rect> = None;
                    Frame::new()
                        .fill(Color32::from_rgb(21, 21, 21))
                        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.08)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let gap = 10.0;
                            let slots: f32 = if genres.is_empty() { 2.0 } else { 3.0 };
                            let select_w =
                                ((ui.available_width() - gap * (slots - 1.0)) / slots).floor();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
                                let cat_res = filter_select(
                                    ui,
                                    "category-select-catalog",
                                    "Catalog",
                                    &format!("{} · {}", selected.label, selected.type_label),
                                    select_w,
                                    menu_state == Some(CategoryMenu::Catalog),
                                );
                                cat_rect = Some(cat_res.rect);
                                if cat_res.clicked() {
                                    menu_state = if menu_state == Some(CategoryMenu::Catalog) {
                                        None
                                    } else {
                                        Some(CategoryMenu::Catalog)
                                    };
                                    opened_fresh = menu_state.is_some();
                                }
                                if !genres.is_empty() {
                                    let genre_title =
                                        if genres_are_years { "Year" } else { "Genre" };
                                    let genre_value = if current_genre.is_empty() {
                                        "All".to_string()
                                    } else {
                                        current_genre.clone()
                                    };
                                    let genre_res = filter_select(
                                        ui,
                                        "category-select-genre",
                                        genre_title,
                                        &genre_value,
                                        select_w,
                                        menu_state == Some(CategoryMenu::Genre),
                                    );
                                    genre_rect = Some(genre_res.rect);
                                    if genre_res.clicked() {
                                        menu_state = if menu_state == Some(CategoryMenu::Genre) {
                                            None
                                        } else {
                                            Some(CategoryMenu::Genre)
                                        };
                                        opened_fresh = menu_state.is_some();
                                    }
                                }
                                let sort_res = filter_select(
                                    ui,
                                    "category-select-sort",
                                    "Sort",
                                    current_sort.label(),
                                    select_w,
                                    menu_state == Some(CategoryMenu::Sort),
                                );
                                sort_rect = Some(sort_res.rect);
                                if sort_res.clicked() {
                                    menu_state = if menu_state == Some(CategoryMenu::Sort) {
                                        None
                                    } else {
                                        Some(CategoryMenu::Sort)
                                    };
                                    opened_fresh = menu_state.is_some();
                                }
                            });
                        });

                    if let Some(menu) = menu_state {
                        let trigger_rect = match menu {
                            CategoryMenu::Catalog => cat_rect,
                            CategoryMenu::Genre => genre_rect,
                            CategoryMenu::Sort => sort_rect,
                        };
                        if let Some(anchor) = trigger_rect {
                            let result = filter_menu_popup(
                                ctx,
                                anchor,
                                menu,
                                &options,
                                &genres,
                                &selected_key,
                                &current_genre,
                                genre_required,
                                current_sort,
                                opened_fresh,
                            );
                            match result.selection {
                                FilterMenuSelection::None => {}
                                FilterMenuSelection::Catalog(key) => {
                                    new_catalog = Some(key);
                                    menu_state = None;
                                }
                                FilterMenuSelection::Genre(genre) => {
                                    new_genre = Some(genre);
                                    menu_state = None;
                                }
                                FilterMenuSelection::Sort(sort) => {
                                    new_sort = Some(sort);
                                    menu_state = None;
                                }
                            }
                            let pointer = ui.input(|i| i.pointer.interact_pos());
                            let trigger_rects = [cat_rect, genre_rect, sort_rect];
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                menu_state = None;
                            } else if ui.input(|i| i.pointer.any_click()) {
                                let inside_popup =
                                    pointer.is_some_and(|pos| result.popup_rect.contains(pos));
                                let inside_trigger = pointer.is_some_and(|pos| {
                                    trigger_rects
                                        .into_iter()
                                        .flatten()
                                        .any(|rect| rect.contains(pos))
                                });
                                if !inside_popup && !inside_trigger {
                                    menu_state = None;
                                    swallow_click = true;
                                }
                            }
                        }
                    }
                    *open_menu_ref = menu_state;
                } else {
                    *open_menu_ref = None;
                }
                // Divider + result meta
                ui.add_space(12.0);
                let (line, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter()
                    .rect_filled(line, 0.0, theme::alpha(Color32::WHITE, 0.1));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
                    ui.label(
                        RichText::new(format!("{} · {}", selected.addon_name, selected.label))
                            .font(theme::body_font(16.0))
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(selected.type_label.clone())
                            .font(theme::body_font(11.5))
                            .color(theme::MUTED),
                    );
                    if !loading {
                        ui.label(
                            RichText::new(if item_count == 1 {
                                "1 title".to_string()
                            } else {
                                format!("{item_count} titles")
                            })
                            .font(theme::body_font(12.5))
                            .color(theme::MUTED),
                        );
                    }
                    if genre_is_custom && !current_genre.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{} {}",
                                if genres_are_years { "Year" } else { "Genre" },
                                current_genre
                            ))
                            .font(theme::body_font(12.5))
                            .color(theme::MUTED),
                        );
                    }
                    if current_sort != CategorySort::Default {
                        ui.label(
                            RichText::new(format!("Sort · {}", current_sort.label()))
                                .font(theme::body_font(12.5))
                                .color(theme::MUTED),
                        );
                    }
                });
                ui.add_space(12.0);

                if loading && category_items.is_empty() {
                    paint_skeleton_grid(ui, ctx, 14);
                } else if let Some(err) = load_error.as_ref().filter(|_| category_items.is_empty())
                {
                    ui.label(
                        RichText::new(theme::truncate(err, 220))
                            .font(theme::body_font(14.0))
                            .color(theme::ERROR),
                    );
                    ui.add_space(10.0);
                    if widgets::glass_button(ui, "Retry", false, Some(Icon::RotateForward)) {
                        retry = true;
                    }
                } else if category_items.is_empty() {
                    empty_state_simple(
                        ui,
                        ctx,
                        "No titles found",
                        "Try another genre, year, or catalog.",
                    );
                } else {
                    let display = sorted_category_items(category_items, "", true, current_sort);
                    let sort_tag = match current_sort {
                        CategorySort::Default => "default",
                        CategorySort::Rating => "rating",
                        CategorySort::Year => "year",
                        CategorySort::Name => "name",
                    };
                    let grid_key = format!(
                        "categories-{}-{}-{}",
                        selected_key, category_genre, sort_tag
                    );
                    if display.is_empty() {
                        empty_state_simple(
                            ui,
                            ctx,
                            "Nothing matched in this catalog",
                            "Try a different search term.",
                        );
                    } else {
                        let result = paint_grid(ui, ctx, &grid_key, &display, textures);
                        clicked = result.clicked;
                    }
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        if loading_more {
                            widgets::spinner(ui, 18.0);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Loading more titles…")
                                    .font(theme::body_font(13.5))
                                    .color(theme::MUTED),
                            );
                        } else if let Some(err) = load_error.as_ref() {
                            ui.label(
                                RichText::new(format!(
                                    "Couldn't load more: {}",
                                    theme::truncate(err, 120)
                                ))
                                .font(theme::body_font(13.0))
                                .color(theme::ERROR),
                            );
                            ui.add_space(8.0);
                            if widgets::glass_button(ui, "Retry", false, Some(Icon::RotateForward))
                            {
                                load_more = true;
                            }
                        } else if !exhausted && paginated {
                            if widgets::glass_button(ui, "Load more", false, None) {
                                load_more = true;
                            }
                        } else if exhausted && item_count >= 20 {
                            ui.label(
                                RichText::new("You've reached the end of this catalog.")
                                    .font(theme::body_font(13.0))
                                    .color(theme::DIM),
                            );
                        }
                    });
                }
            },
        );

        if let Some(media_type) = new_type {
            self.set_category_type(ctx, media_type);
        }
        if let Some(key) = new_catalog {
            self.select_category_catalog(ctx, key);
        }
        if let Some(genre) = new_genre {
            if genre_required && genre.is_empty() {
                self.select_category_genre(ctx, selected.default_genre());
            } else {
                self.select_category_genre(ctx, genre);
            }
        }
        if let Some(sort) = new_sort {
            self.categories.sort = sort;
        }
        if clear_filters {
            self.categories.query.clear();
            self.categories.query_dirty = false;
            self.categories.sort = CategorySort::Default;
            let default_genre = if selected.genre_required {
                selected.default_genre()
            } else {
                String::new()
            };
            if self.categories.genre != default_genre {
                self.select_category_genre(ctx, default_genre);
            } else {
                self.reset_category_feed();
                self.request_category_page(ctx, false);
            }
        }
        if retry {
            self.request_category_page(ctx, false);
        }
        if load_more {
            self.request_category_page(ctx, true);
        }
        if let Some(item) = clicked {
            // A click that dismisses an open dropdown should not also open a title.
            if !swallow_click {
                self.open_details(ctx, item, false);
            }
        }
    }

    pub(crate) fn view_search(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        let mut clicked: Option<MetaPreview> = None;
        let mut new_kind: Option<SearchKind> = None;
        page_scaffold(
            ui,
            ctx,
            now,
            self.page_changed_at,
            self.page_nonce,
            "search",
            |ui| {
                page_header(
                    ui,
                    "Search",
                    "Type in the top search bar to search across every add-on.",
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for kind in SearchKind::ALL {
                        if widgets::choice_chip(ui, kind.label(), self.search.kind == kind) {
                            new_kind = Some(kind);
                        }
                    }
                });
                ui.add_space(14.0);
                let query = self.search.query.trim().to_string();
                if query.len() < 2 {
                    ui.add_space(50.0);
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 200.0),
                        Sense::hover(),
                    );
                    widgets::paint_icon(
                        ui.painter(),
                        Pos2::new(rect.center().x, rect.center().y - 34.0),
                        46.0,
                        Icon::Search,
                        Color32::from_rgb(146, 146, 146),
                        false,
                    );
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Find something to watch")
                                .font(theme::body_font(21.0))
                                .color(Color32::WHITE),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Use the search bar in the top bar — results appear here as you type.",
                            )
                            .font(theme::body_font(14.0))
                            .color(theme::MUTED),
                        );
                    });
                } else if self.search.loading {
                    ui.horizontal(|ui| {
                        widgets::spinner(ui, 20.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("Searching for “{query}”…"))
                                .font(theme::body_font(14.0))
                                .color(theme::MUTED),
                        );
                    });
                    ui.add_space(12.0);
                    paint_skeleton_grid(ui, ctx, 12);
                } else if let Some(err) = self.search_error_text(&query) {
                    ui.label(
                        RichText::new(err)
                            .font(theme::body_font(14.0))
                            .color(theme::MUTED),
                    );
                    ui.add_space(8.0);
                    empty_state_simple(
                        ui,
                        ctx,
                        "Nothing matched",
                        "Try a shorter title or check the spelling.",
                    );
                } else {
                    ui.label(
                        RichText::new(format!("Results for “{query}”"))
                            .font(theme::body_font(14.0))
                            .color(theme::MUTED),
                    );
                    if self.search.errors > 0 {
                        ui.label(
                            RichText::new(format!(
                                "{} catalog{} didn't respond",
                                self.search.errors,
                                if self.search.errors > 1 { "s" } else { "" }
                            ))
                            .font(theme::body_font(12.5))
                            .color(theme::ERROR),
                        );
                    }
                    ui.add_space(8.0);
                    let kind = self.search.kind;
                    let items: Vec<MetaPreview> = self
                        .search
                        .results
                        .iter()
                        .filter(|(_, item)| kind.matches(&item.media_type))
                        .map(|(_, item)| item.clone())
                        .collect();
                    if items.is_empty() {
                        empty_state_simple(
                            ui,
                            ctx,
                            "Nothing matched",
                            "Try a shorter title or check the spelling.",
                        );
                    } else {
                        let result = paint_grid(
                            ui,
                            ctx,
                            &format!("search-{:?}", self.search.generation),
                            &items,
                            &self.textures,
                        );
                        clicked = result.clicked;
                    }
                }
            },
        );
        if let Some(kind) = new_kind {
            self.search.kind = kind;
        }
        if let Some(item) = clicked {
            self.open_details(ctx, item, false);
        }
    }

    fn search_error_text(&self, _query: &str) -> Option<String> {
        None
    }

    pub(crate) fn view_library(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        let previews: Vec<MetaPreview> = match self.library_tab {
            LibraryTab::Continue => self
                .progress
                .iter()
                .map(Self::preview_for_progress)
                .collect(),
            LibraryTab::Watchlist => self
                .watchlist
                .iter()
                .map(Self::preview_for_library_entry)
                .collect(),
            LibraryTab::Watched => self
                .watched
                .iter()
                .map(Self::preview_for_library_entry)
                .collect(),
            LibraryTab::Favorite => self
                .favorites
                .iter()
                .map(Self::preview_for_library_entry)
                .collect(),
            LibraryTab::History => self
                .history
                .iter()
                .map(Self::preview_for_library_entry)
                .collect(),
        };
        for item in &previews {
            if let Some(url) = &item.poster {
                self.ensure_image(ctx, url, ImageKind::Poster);
            }
        }
        let mut new_tab: Option<LibraryTab> = None;
        let mut open_addons = false;
        let mut clicked: Option<MetaPreview> = None;
        let textures = &self.textures;
        page_scaffold(
            ui,
            ctx,
            now,
            self.page_changed_at,
            self.page_nonce,
            "library",
            |ui| {
                page_header(
                    ui,
                    "My List",
                    "Everything you've saved and watched, stored only on this machine.",
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (tab, label, icon, count) in [
                        (
                            LibraryTab::Continue,
                            "Continue",
                            Icon::Play,
                            self.progress.len(),
                        ),
                        (
                            LibraryTab::Watchlist,
                            "My List",
                            Icon::Plus,
                            self.watchlist.len(),
                        ),
                        (
                            LibraryTab::Watched,
                            "Watched",
                            Icon::Check,
                            self.watched.len(),
                        ),
                        (
                            LibraryTab::Favorite,
                            "Favorites",
                            Icon::Star,
                            self.favorites.len(),
                        ),
                        (
                            LibraryTab::History,
                            "History",
                            Icon::RotateBack,
                            self.history.len(),
                        ),
                    ] {
                        if pill_tab(ui, label, count, self.library_tab == tab, icon) {
                            new_tab = Some(tab);
                        }
                    }
                });
                ui.add_space(18.0);
                match self.library_tab {
                    LibraryTab::Continue if previews.is_empty() => {
                        empty_state_simple(
                            ui,
                            ctx,
                            "Nothing in progress",
                            "Start a title and it will show up here so you can pick up where you left off.",
                        );
                    }
                    LibraryTab::Watchlist if previews.is_empty() => {
                        if empty_state_with_button(
                            ui,
                            ctx,
                            "Your list is empty",
                            "Add films and series with the + button to save them here.",
                            "Find something to watch",
                        ) {
                            open_addons = true;
                        }
                    }
                    LibraryTab::Watched if previews.is_empty() => {
                        empty_state_simple(
                            ui,
                            ctx,
                            "Nothing watched yet",
                            "Finish a title or mark it as watched from its details page.",
                        );
                    }
                    LibraryTab::Favorite if previews.is_empty() => {
                        empty_state_simple(
                            ui,
                            ctx,
                            "No favorites yet",
                            "Star the titles you love from their details page.",
                        );
                    }
                    LibraryTab::History if previews.is_empty() => {
                        empty_state_simple(
                            ui,
                            ctx,
                            "Nothing watched yet",
                            "Your viewing history will show up here.",
                        );
                    }
                    _ => {
                        let result = paint_grid(
                            ui,
                            ctx,
                            &format!("library-{:?}-{}", self.library_tab, previews.len()),
                            &previews,
                            textures,
                        );
                        clicked = result.clicked;
                    }
                }
            },
        );
        if let Some(tab) = new_tab {
            self.library_tab = tab;
        }
        if open_addons {
            self.navigate_to(ctx, Page::Addons, now);
        }
        if let Some(item) = clicked {
            self.open_details(ctx, item, false);
        }
    }

    pub(crate) fn view_addons(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        let addons = self.addons.clone();
        let browser_all = self.browser_addons.clone();
        let browser_loading = self.browser_loading;
        let browser_error = self.browser_error.clone();
        let mut browser_query = self.browser_query.clone();
        let mut browser_filter = self.browser_filter;
        let mut browser_page = self.browser_page;
        let filtered_now = filter_browser_addons(&browser_all, &browser_query, browser_filter);
        let logo_urls: Vec<String> = addons
            .iter()
            .filter_map(|addon| addon.manifest.logo.clone())
            .chain(
                filtered_now
                    .iter()
                    .take(36)
                    .filter_map(|addon| addon.manifest.logo.clone()),
            )
            .collect();
        for url in logo_urls {
            self.ensure_image(ctx, &url, ImageKind::Poster);
        }
        let textures = self.textures.clone();

        let mut custom_url = self.custom_addon_url.clone();
        let busy_url = self.install_busy.clone();
        let mut install_custom = false;
        let mut toggle_action: Option<(String, bool)> = None;
        let mut remove_action: Option<String> = None;
        let mut install_url: Option<String> = None;
        let mut browser_retry = false;
        let error = self.addon_error.clone();
        let installed_ids: Vec<String> = addons.iter().map(|a| a.manifest.id.clone()).collect();

        page_scaffold(
            ui,
            ctx,
            now,
            self.page_changed_at,
            self.page_nonce,
            "addons",
            |ui| {
                page_header(
                    ui,
                    "Add-ons",
                    "Stremio-compatible add-ons supply catalogs, metadata, streams and subtitles. LAFLIX only reads their JSON — add-on code is never executed.",
                );
                ui.add_space(4.0);

                // Install from manifest URL
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    Frame::new()
                        .fill(Color32::from_rgb(29, 29, 29))
                        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.16)))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 4))
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 140.0).clamp(200.0, 640.0));
                            ui.horizontal(|ui| {
                                paint_small_link_icon(ui);
                                ui.add(
                                    egui::TextEdit::singleline(&mut custom_url)
                                        .frame(
                                            egui::Frame::new()
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::NONE)
                                                .inner_margin(egui::Margin::same(0)),
                                        )
                                        .hint_text(
                                            RichText::new("https://addon.example/manifest.json")
                                                .color(Color32::from_rgb(140, 140, 140)),
                                        )
                                        .font(theme::body_font(14.0))
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        });
                    let busy = self.install_busy.is_some();
                    if busy {
                        widgets::spinner(ui, 18.0);
                        ui.label(
                            RichText::new("Installing…")
                                .font(theme::body_font(14.0))
                                .color(theme::MUTED),
                        );
                    } else if widgets::light_button(ui, "Install", false, Some(Icon::Plus)) {
                        install_custom = true;
                    }
                });
                if let Some(err) = &error {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(theme::truncate(err, 240))
                            .font(theme::body_font(13.5))
                            .color(theme::ERROR),
                    );
                }

                // Installed add-ons
                ui.add_space(18.0);
                section_heading(ui, "Installed", Some(addons.len()));
                if addons.is_empty() {
                    empty_state_simple(
                        ui,
                        ctx,
                        "No add-ons installed yet",
                        "Install Cinemeta from the browser below to get catalogs, search and metadata.",
                    );
                } else {
                    Frame::new()
                        .fill(theme::SURFACE)
                        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.08)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                            let total = addons.len();
                            let row_width = ui.available_width();
                            for (index, addon) in addons.iter().enumerate() {
                                let manifest = &addon.manifest;
                                let text_x_offset = 88.0;
                                let actions_w = 140.0;
                                let text_w =
                                    (row_width - text_x_offset - actions_w - 12.0).max(180.0);
                                let desc_text = manifest
                                    .description
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|text| !text.is_empty())
                                    .map(|text| theme::truncate(text, 190));
                                let desc_galley = desc_text.map(|text| {
                                    ui.painter().layout(
                                        text,
                                        theme::body_font(13.5),
                                        Color32::from_rgb(171, 171, 171),
                                        text_w,
                                    )
                                });
                                let desc_h = desc_galley
                                    .as_ref()
                                    .map(|galley| galley.size().y)
                                    .unwrap_or(0.0);
                                let row_h = 16.0
                                    + 22.0
                                    + 6.0
                                    + 18.0
                                    + if desc_h > 0.0 { 8.0 + desc_h } else { 0.0 }
                                    + 14.0;
                                let (row_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(row_width, row_h),
                                    Sense::hover(),
                                );
                                if index + 1 < total {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            Pos2::new(row_rect.left(), row_rect.bottom() - 1.0),
                                            row_rect.max,
                                        ),
                                        0.0,
                                        theme::alpha(Color32::WHITE, 0.08),
                                    );
                                }
                                let disabled = !addon.enabled;
                                let alpha = if disabled { 0.55 } else { 1.0 };
                                let painter = ui.painter();
                                // Logo
                                let logo_rect = Rect::from_min_size(
                                    Pos2::new(row_rect.left() + 20.0, row_rect.top() + 16.0),
                                    Vec2::splat(52.0),
                                );
                                painter.rect_filled(
                                    logo_rect,
                                    CornerRadius::same(8),
                                    Color32::from_rgb(36, 36, 36),
                                );
                                painter.rect_stroke(
                                    logo_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.1)),
                                    StrokeKind::Inside,
                                );
                                if let Some(tex) =
                                    manifest.logo.as_deref().and_then(|url| textures.get(url))
                                {
                                    let inner = logo_rect.shrink(5.0);
                                    theme::paint_cover(
                                        painter,
                                        tex,
                                        inner,
                                        theme::alpha(Color32::WHITE, alpha),
                                    );
                                } else {
                                    let initial = manifest
                                        .name
                                        .chars()
                                        .next()
                                        .unwrap_or('L')
                                        .to_uppercase()
                                        .to_string();
                                    painter.text(
                                        logo_rect.center(),
                                        Align2::CENTER_CENTER,
                                        initial,
                                        theme::heading_font(22.0),
                                        theme::alpha(theme::ACCENT, alpha),
                                    );
                                }

                                // Title line + version/disabled chips
                                let text_x = row_rect.left() + text_x_offset;
                                let title = theme::truncate(&manifest.name, 30);
                                let title_galley = painter.layout_no_wrap(
                                    title,
                                    theme::body_font(16.5),
                                    theme::alpha(Color32::WHITE, alpha),
                                );
                                let title_top = row_rect.top() + 16.0;
                                painter.galley(
                                    Pos2::new(text_x, title_top),
                                    title_galley.clone(),
                                    theme::alpha(Color32::WHITE, alpha),
                                );
                                let mut chip_x = text_x + title_galley.size().x + 8.0;
                                let version = format!("v{}", manifest.version);
                                let version_galley = painter.layout_no_wrap(
                                    version.clone(),
                                    theme::body_font(11.5),
                                    theme::alpha(theme::MUTED, alpha),
                                );
                                let v_rect = Rect::from_min_size(
                                    Pos2::new(chip_x, title_top + 1.0),
                                    Vec2::new(version_galley.size().x + 12.0, 20.0),
                                );
                                painter.rect_filled(
                                    v_rect,
                                    CornerRadius::same(3),
                                    theme::alpha(Color32::WHITE, 0.08),
                                );
                                painter.galley(
                                    Pos2::new(
                                        v_rect.left() + 6.0,
                                        v_rect.center().y - version_galley.size().y * 0.5,
                                    ),
                                    version_galley.clone(),
                                    theme::alpha(theme::MUTED, alpha),
                                );
                                chip_x = v_rect.right() + 8.0;
                                if disabled {
                                    let off_rect = Rect::from_min_size(
                                        Pos2::new(chip_x, title_top + 1.0),
                                        Vec2::new(66.0, 20.0),
                                    );
                                    painter.rect_stroke(
                                        off_rect,
                                        CornerRadius::same(3),
                                        Stroke::new(
                                            1.0,
                                            Color32::from_rgba_unmultiplied(255, 120, 120, 80),
                                        ),
                                        StrokeKind::Inside,
                                    );
                                    painter.text(
                                        off_rect.center(),
                                        Align2::CENTER_CENTER,
                                        "Disabled",
                                        theme::body_font(11.5),
                                        Color32::from_rgb(255, 154, 154),
                                    );
                                }

                                // Types + URL meta line, clipped so long URLs never collide with the actions.
                                let meta = format!(
                                    "{}   ·   {}",
                                    manifest.types.join(" · "),
                                    addon.manifest_url
                                );
                                let meta_rect = Rect::from_min_max(
                                    Pos2::new(text_x, row_rect.top() + 39.0),
                                    Pos2::new(row_rect.right() - actions_w, row_rect.top() + 61.0),
                                );
                                let meta_painter = painter.with_clip_rect(meta_rect);
                                meta_painter.text(
                                    Pos2::new(text_x, meta_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    meta,
                                    theme::body_font(12.0),
                                    theme::alpha(Color32::from_rgb(150, 150, 150), alpha),
                                );

                                // Wrapped description below the meta line.
                                if let Some(galley) = desc_galley {
                                    painter.galley(
                                        Pos2::new(text_x, row_rect.top() + 66.0),
                                        galley,
                                        theme::alpha(theme::MUTED, alpha),
                                    );
                                }

                                // Actions on the right
                                let actions_rect = Rect::from_min_max(
                                    Pos2::new(row_rect.right() - actions_w, row_rect.top()),
                                    row_rect.max,
                                );
                                ui.scope_builder(
                                    UiBuilder::new()
                                        .max_rect(actions_rect)
                                        .layout(Layout::right_to_left(Align::Center)),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        if widgets::round_icon_button(
                                            ui,
                                            36.0,
                                            Icon::Trash,
                                            RoundStyle::Danger,
                                            "Remove add-on",
                                        )
                                        .clicked()
                                        {
                                            remove_action = Some(manifest.id.clone());
                                        }
                                        if widgets::switch(ui, addon.enabled) {
                                            toggle_action =
                                                Some((manifest.id.clone(), !addon.enabled));
                                        }
                                    },
                                );
                            }
                        });
                }

                // Community Add-on browser
                ui.add_space(24.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(
                        RichText::new("Add-on browser")
                            .font(theme::body_font(20.0))
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(if browser_all.is_empty() {
                            "Community collection".to_string()
                        } else {
                            format!("{} community add-ons", browser_all.len())
                        })
                        .font(theme::body_font(12.5))
                        .color(theme::DIM),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::glass_button(ui, "Refresh", false, Some(Icon::RotateForward)) {
                            browser_retry = true;
                        }
                        if browser_loading {
                            widgets::spinner(ui, 16.0);
                            ui.label(
                                RichText::new("Syncing…")
                                    .font(theme::body_font(12.0))
                                    .color(theme::DIM),
                            );
                        }
                    });
                });
                ui.add_space(10.0);

                if let Some(err) = &browser_error {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(229, 9, 20, 18))
                        .stroke(Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(229, 9, 20, 80),
                        ))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Community browser unavailable: {}",
                                        theme::truncate(err, 160)
                                    ))
                                    .font(theme::body_font(13.0))
                                    .color(theme::ERROR),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::glass_button(ui, "Retry", false, None) {
                                        browser_retry = true;
                                    }
                                });
                            });
                        });
                    ui.add_space(8.0);
                }

                // Browser search + filter pills
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    Frame::new()
                        .fill(Color32::from_rgb(29, 29, 29))
                        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(11, 6))
                        .show(ui, |ui| {
                            ui.set_width(280.0_f32.min(ui.available_width() - 20.0).max(160.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                                widgets::paint_icon(
                                    ui.painter(),
                                    icon_rect.center(),
                                    16.0,
                                    Icon::Search,
                                    theme::DIM,
                                    false,
                                );
                                let search_changed = ui
                                    .add(
                                        egui::TextEdit::singleline(&mut browser_query)
                                            .frame(
                                                egui::Frame::new()
                                                    .fill(Color32::TRANSPARENT)
                                                    .stroke(Stroke::NONE)
                                                    .inner_margin(egui::Margin::same(0)),
                                            )
                                            .hint_text(
                                                RichText::new("Search community add-ons…")
                                                    .color(Color32::from_rgb(140, 140, 140)),
                                            )
                                            .font(theme::body_font(13.5))
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed();
                                if search_changed {
                                    browser_page = 0;
                                }
                            });
                        });
                    let mut new_filter: Option<BrowserFilter> = None;
                    for filter in BrowserFilter::ALL {
                        if filter_pill(ui, filter.label(), browser_filter == filter) {
                            new_filter = Some(filter);
                        }
                    }
                    if let Some(filter) = new_filter {
                        if browser_filter != filter {
                            browser_page = 0;
                        }
                        browser_filter = filter;
                    }
                });
                ui.add_space(10.0);

                let filtered = filter_browser_addons(&browser_all, &browser_query, browser_filter);
                if browser_all.is_empty() {
                    if browser_loading {
                        ui.horizontal(|ui| {
                            widgets::spinner(ui, 18.0);
                            ui.label(
                                RichText::new("Loading the community add-on collection…")
                                    .font(theme::body_font(13.5))
                                    .color(theme::MUTED),
                            );
                        });
                    } else {
                        empty_state_simple(
                            ui,
                            ctx,
                            "Add-on browser is empty",
                            "Press Refresh to fetch the community collection, or install a manifest URL above.",
                        );
                    }
                } else if filtered.is_empty() {
                    empty_state_simple(
                        ui,
                        ctx,
                        "No add-ons match",
                        "Try another search term or switch the filter.",
                    );
                } else {
                    let page_size = 8usize;
                    let page_count = filtered.len().div_ceil(page_size).max(1);
                    browser_page = browser_page.min(page_count - 1);
                    let start = browser_page * page_size;
                    let page_end = (start + page_size).min(filtered.len());
                    let shown: Vec<&InstalledAddon> = filtered[start..page_end].iter().collect();
                    let gap = 12.0;
                    let columns: usize = if ui.available_width() >= 860.0 { 2 } else { 1 };
                    let card_w = ((ui.available_width()
                        - gap * (columns.saturating_sub(1)) as f32)
                        / columns as f32)
                        .max(280.0);
                    let rows = shown.len().div_ceil(columns);
                    for row in 0..rows {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for column in 0..columns {
                                let index = row * columns + column;
                                let Some(addon) = shown.get(index) else {
                                    continue;
                                };
                                ui.allocate_ui_with_layout(
                                    Vec2::new(card_w, 156.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_width(card_w);
                                        browser_card(
                                            ui,
                                            addon,
                                            installed_ids.iter().any(|id| id == &addon.manifest.id),
                                            busy_url.as_deref()
                                                == Some(addon.manifest_url.as_str()),
                                            &textures,
                                            &mut install_url,
                                        );
                                    },
                                );
                            }
                        });
                        ui.add_space(10.0);
                    }
                    let mut goto_page: Option<usize> = None;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Showing {}-{} of {} add-ons",
                                if filtered.is_empty() { 0 } else { start + 1 },
                                page_end,
                                filtered.len()
                            ))
                            .font(theme::body_font(12.0))
                            .color(theme::DIM),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if page_count > 1 {
                                if browser_page + 1 < page_count
                                    && widgets::glass_button(
                                        ui,
                                        "Next",
                                        false,
                                        Some(Icon::ChevronRight),
                                    )
                                {
                                    goto_page = Some(browser_page + 1);
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "Page {} / {}",
                                        browser_page + 1,
                                        page_count
                                    ))
                                    .font(theme::body_font(12.0))
                                    .color(theme::MUTED),
                                );
                                if browser_page > 0
                                    && widgets::glass_button(
                                        ui,
                                        "Prev",
                                        false,
                                        Some(Icon::ChevronLeft),
                                    )
                                {
                                    goto_page = Some(browser_page - 1);
                                }
                            }
                        });
                    });
                    if let Some(page) = goto_page {
                        browser_page = page;
                    }
                }

                // Featured curated quick picks
                ui.add_space(22.0);
                section_heading(ui, "Featured picks", None);
                let columns =
                    (((ui.available_width() + 16.0) / 300.0).floor() as usize).clamp(1, 3);
                let card_w = ((ui.available_width() - 16.0 * (columns.saturating_sub(1)) as f32)
                    / columns as f32
                    - 36.0)
                    .max(220.0);
                ui.columns(columns, |cols| {
                    for (index, entry) in CURATED_ADDONS.iter().enumerate() {
                        let col = &mut cols[index % columns];
                        let installed = installed_ids.iter().any(|id| id == entry.id);
                        let busy_this = busy_url.as_deref() == Some(entry.manifest_url);
                        Frame::new()
                            .fill(theme::SURFACE)
                            .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.08)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(18))
                            .show(col, |ui| {
                                ui.set_width(card_w - 36.0);
                                ui.set_min_height(126.0);
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(entry.name)
                                                .font(theme::body_font(17.0))
                                                .color(Color32::WHITE),
                                        );
                                        ui.label(
                                            RichText::new(entry.id)
                                                .font(theme::body_font(11.5))
                                                .color(Color32::from_rgb(150, 150, 150)),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if installed {
                                            Frame::new()
                                                .fill(Color32::from_rgba_unmultiplied(
                                                    70, 211, 105, 20,
                                                ))
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    Color32::from_rgba_unmultiplied(
                                                        70, 211, 105, 76,
                                                    ),
                                                ))
                                                .corner_radius(CornerRadius::same(4))
                                                .inner_margin(Margin::symmetric(8, 5))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("Installed")
                                                            .font(theme::body_font(12.5))
                                                            .color(theme::GREEN),
                                                    );
                                                });
                                        } else if busy_this {
                                            widgets::spinner(ui, 18.0);
                                        } else if widgets::light_button(ui, "Install", false, None)
                                        {
                                            install_url = Some(entry.manifest_url.to_string());
                                        }
                                    });
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(entry.description)
                                        .font(theme::body_font(13.5))
                                        .color(Color32::from_rgb(176, 176, 176)),
                                );
                            });
                    }
                });
            },
        );

        self.custom_addon_url = custom_url;
        self.browser_query = browser_query;
        self.browser_filter = browser_filter;
        self.browser_page = browser_page;
        if install_custom && !self.custom_addon_url.trim().is_empty() {
            let url = self.custom_addon_url.trim().to_string();
            self.install_addon(ctx, url);
        }
        if let Some(url) = install_url {
            self.install_addon(ctx, url);
        }
        if browser_retry {
            self.load_addon_browser(ctx);
        }
        if let Some((id, enabled)) = toggle_action {
            self.set_addon_enabled(ctx, &id, enabled);
        }
        if let Some(id) = remove_action {
            self.remove_addon(ctx, &id);
            self.show_toast(ctx, "Add-on removed");
        }
    }

    pub(crate) fn view_settings(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        let mut dirty = self.settings.clone();
        let _ = &mut dirty;
        let is_dirty = self.settings != self.saved_settings;
        let mut save = false;
        let mut clear = false;
        let mut do_export = false;
        let mut do_import = false;
        let mut do_reset = false;
        let mut confirm_reset = self.reset_confirm;
        let data_dir = self.paths.data_dir.display().to_string();
        let config_path = self.paths.config_path.display().to_string();
        let library_path = self.paths.library_path.display().to_string();
        let version = self.version;
        page_scaffold(
            ui,
            ctx,
            now,
            self.page_changed_at,
            self.page_nonce,
            "settings",
            |ui| {
                ui.add_space(4.0);
                page_header(
                    ui,
                    "Settings",
                    "Playback, network and local storage. Everything stays on this machine.",
                );
                ui.add_space(8.0);

                // Playback
                settings_panel(ui, "Playback", |ui| {
                    let mut skip = self.settings.skip_seconds as f32;
                    let label_w = (ui.available_width() - 300.0).max(200.0);
                    setting_row(
                        ui,
                        label_w,
                        "Skip forward / back",
                        "Used by the player's skip buttons and arrow keys (1–60 s).",
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if widgets::red_slider(ui, &mut skip, 1.0..=60.0, 200.0) {
                                self.settings.skip_seconds = (skip.round() as u32).clamp(1, 60);
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("s")
                                    .font(theme::body_font(13.0))
                                    .color(Color32::from_rgb(180, 180, 180)),
                            );
                            let _ = widgets::number_input(
                                ui,
                                "setting-skip-seconds",
                                &mut self.settings.skip_seconds,
                                1,
                                60,
                                36.0,
                            );
                        },
                    );
                    let mut long_skip = self.settings.skip_long_seconds as f32;
                    setting_row(
                        ui,
                        label_w,
                        "Long skip",
                        "For bigger jumps when you know where you are going (1–60 s).",
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if widgets::red_slider(ui, &mut long_skip, 1.0..=60.0, 200.0) {
                                self.settings.skip_long_seconds =
                                    (long_skip.round() as u32).clamp(1, 60);
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("s")
                                    .font(theme::body_font(13.0))
                                    .color(Color32::from_rgb(180, 180, 180)),
                            );
                            let _ = widgets::number_input(
                                ui,
                                "setting-skip-long",
                                &mut self.settings.skip_long_seconds,
                                1,
                                60,
                                36.0,
                            );
                        },
                    );
                    setting_row(
                        ui,
                        label_w,
                        "Autoplay next episode",
                        "When an episode ends, count down five seconds and play the next episode.",
                        |ui| {
                            if widgets::switch(ui, self.settings.autoplay_next) {
                                self.settings.autoplay_next = !self.settings.autoplay_next;
                            }
                        },
                    );
                });
                ui.add_space(14.0);

                // Network
                settings_panel(ui, "Network", |ui| {
                    let label_w = ui.available_width() - 76.0;
                    setting_row(
                    ui,
                    label_w,
                    "Allow local-network add-ons",
                    "Add-on and stream requests to private, loopback and link-local addresses are blocked by default. Enable only for add-ons running on your own network.",
                    |ui| {
                        if widgets::switch(ui, self.settings.allow_local_addons) {
                            self.settings.allow_local_addons = !self.settings.allow_local_addons;
                        }
                    },
                );
                });
                ui.add_space(14.0);

                // Storage
                settings_panel(ui, "Storage", |ui| {
                    ui.label(
                        RichText::new("DATA & DATABASE")
                            .font(theme::body_font(11.5))
                            .color(Color32::from_rgb(150, 150, 150)),
                    );
                    path_box(ui, &data_dir);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("CONFIG FILE (settings, playback speed, subtitle sync)")
                            .font(theme::body_font(11.5))
                            .color(Color32::from_rgb(150, 150, 150)),
                    );
                    path_box(ui, &config_path);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("LIBRARY FILE (watchlist, watched, favorites, progress, history, add-ons)")
                            .font(theme::body_font(11.5))
                            .color(Color32::from_rgb(150, 150, 150)),
                    );
                    path_box(ui, &library_path);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Both files are written automatically on every change and merged back on start if the database is missing entries.")
                            .font(theme::body_font(12.5))
                            .color(Color32::from_rgb(145, 145, 145)),
                    );
                    ui.add_space(14.0);
                    let (line, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter()
                        .rect_filled(line, 0.0, theme::alpha(Color32::WHITE, 0.07));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 190.0).max(200.0));
                        ui.label(
                            RichText::new("Clear watch history")
                                .font(theme::body_font(15.0))
                                .color(Color32::from_rgb(242, 242, 242)),
                        );
                        ui.label(
                            RichText::new("Removes history and resume points. Your list and add-ons stay untouched.")
                                .font(theme::body_font(13.0))
                                .color(Color32::from_rgb(151, 151, 151)),
                        );
                    });
                    if widgets::glass_button(ui, "Clear history", false, Some(Icon::Trash)) {
                        clear = true;
                    }
                });
                });
                ui.add_space(14.0);

                // Backup, import & fresh reset
                settings_panel(ui, "Backup & reset", |ui| {
                    let text_w = (ui.available_width() - 250.0).max(200.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(text_w);
                            ui.label(
                                RichText::new("Export or import profile")
                                    .font(theme::body_font(15.0))
                                    .color(Color32::from_rgb(242, 242, 242)),
                            );
                            ui.label(
                                RichText::new("Export settings, add-ons, My List, Watched, favorites, resume points and history as one JSON backup. Import restores a backup, config.json or library.json.")
                                    .font(theme::body_font(13.0))
                                    .color(theme::DIM),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if widgets::glass_button(ui, "Import", false, Some(Icon::Upload)) {
                                do_import = true;
                            }
                            if widgets::glass_button(ui, "Export", false, Some(Icon::Download)) {
                                do_export = true;
                            }
                        });
                    });
                    ui.add_space(12.0);
                    let (line, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter()
                        .rect_filled(line, 0.0, theme::alpha(Color32::WHITE, 0.07));
                    ui.add_space(12.0);

                    if !confirm_reset {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(text_w);
                                ui.label(
                                    RichText::new("Reset to fresh profile")
                                        .font(theme::body_font(15.0))
                                        .color(Color32::from_rgb(242, 242, 242)),
                                );
                                ui.label(
                                    RichText::new("Clears add-ons, lists, watched titles, history, resume points, settings, playback speed and subtitle sync. Fresh config.json and library.json are written afterwards.")
                                        .font(theme::body_font(13.0))
                                        .color(theme::DIM),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::danger_button(
                                    ui,
                                    "Reset everything",
                                    Some(Icon::Reset),
                                ) {
                                    confirm_reset = true;
                                }
                            });
                        });
                    } else {
                        Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(229, 9, 20, 18))
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(229, 9, 20, 110),
                            ))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width((ui.available_width() - 280.0).max(180.0));
                                        ui.label(
                                            RichText::new("Reset everything to a fresh profile?")
                                                .font(theme::body_font(15.0))
                                                .color(Color32::WHITE),
                                        );
                                        ui.label(
                                            RichText::new("This cannot be undone unless you exported a backup. The app will return to the onboarding screen.")
                                                .font(theme::body_font(13.0))
                                                .color(Color32::from_rgb(205, 190, 190)),
                                        );
                                    });
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            if widgets::glass_button(ui, "Cancel", false, None) {
                                                confirm_reset = false;
                                            }
                                            if widgets::danger_button(
                                                ui,
                                                "Yes, reset all",
                                                Some(Icon::Reset),
                                            ) {
                                                do_reset = true;
                                            }
                                        },
                                    );
                                });
                            });
                    }
                });
                ui.add_space(14.0);

                // About
                settings_panel(ui, "About", |ui| {
                    ui.label(
                        RichText::new(format!("LAFLIX {version}"))
                            .font(theme::body_font(15.0))
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new("Native Rust interface · FFmpeg playback · SQLite library · JSON config & library backups · subtitles · up to 100× speed")
                            .font(theme::body_font(13.0))
                            .color(Color32::from_rgb(168, 168, 168)),
                    );
                    ui.add_space(6.0);
                    ui.label(
                    RichText::new("Playback needs FFmpeg and FFprobe. Install them on your PATH, set LAFLIX_FFMPEG_PATH, or place them in %LOCALAPPDATA%\\LAFLIX\\ffmpeg\\bin. No accounts, no telemetry.")
                        .font(theme::body_font(13.0))
                        .color(Color32::from_rgb(151, 151, 151)),
                );
                });
                ui.add_space(16.0);

                // Save bar
                Frame::new()
                    .fill(Color32::from_rgb(24, 24, 24))
                    .stroke(Stroke::new(
                        1.0,
                        if is_dirty {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 64)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 30)
                        },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_dirty {
                                    "You have unsaved changes"
                                } else {
                                    "All changes saved"
                                })
                                .font(theme::body_font(13.5))
                                .color(if is_dirty {
                                    Color32::WHITE
                                } else {
                                    Color32::from_rgb(160, 160, 160)
                                }),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if is_dirty
                                    && widgets::light_button(ui, "Save changes", false, None)
                                {
                                    save = true;
                                }
                            });
                        });
                    });
            },
        );
        self.reset_confirm = confirm_reset;
        if save {
            self.save_settings(ctx);
        }
        if clear {
            self.clear_history(ctx);
        }
        if do_export {
            self.export_backup(ctx);
        }
        if do_import {
            self.import_backup(ctx);
        }
        if do_reset {
            self.reset_fresh_profile(ctx);
        }
    }
}

fn paint_filters_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    for (dy, knob) in [(-0.32f32, 0.22f32), (0.0, -0.26), (0.32, 0.08)] {
        let y = center.y + dy * size;
        painter.line_segment(
            [
                Pos2::new(center.x - size * 0.5, y),
                Pos2::new(center.x + size * 0.5, y),
            ],
            stroke,
        );
        painter.circle_filled(Pos2::new(center.x + knob * size, y), size * 0.14, color);
    }
}

/// Draws a disclosure chevron morphing from right (0.0) to down (1.0).
fn paint_disclosure_chevron(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    down: f32,
    color: Color32,
) {
    let angle = down.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = angle.sin_cos();
    let rotate =
        |x: f32, y: f32| Pos2::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos);
    let top = rotate(-0.18 * size, -0.42 * size);
    let mid = rotate(0.22 * size, 0.0);
    let bot = rotate(-0.18 * size, 0.42 * size);
    let stroke = Stroke::new((size * 0.16).max(1.4), color);
    painter.line_segment([top, mid], stroke);
    painter.line_segment([mid, bot], stroke);
}

fn filter_toggle(ui: &mut Ui, open: bool, active_count: usize) -> bool {
    let font = theme::body_font(13.5);
    let label = "Filters";
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let count_text = active_count.to_string();
    let count_galley =
        ui.painter()
            .layout_no_wrap(count_text.clone(), theme::body_font(11.0), Color32::WHITE);
    let count_w = if active_count > 0 {
        count_galley.size().x + 14.0
    } else {
        0.0
    };
    let badge_gap = if active_count > 0 { 8.0 + count_w } else { 0.0 };
    let width = 16.0 + 18.0 + 8.0 + galley.size().x + badge_gap + 10.0 + 16.0 + 10.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hov"), response.hovered(), 0.14);
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("open"), open, 0.2);
    let base_hover: f32 = if open { 0.35 } else { 0.0 };
    let bg = theme::mix(
        if open {
            Color32::from_rgb(40, 40, 40)
        } else {
            Color32::from_rgb(24, 24, 24)
        },
        Color32::from_rgb(54, 54, 54),
        hover.max(base_hover),
    );
    let border = if open {
        theme::mix(
            theme::alpha(Color32::WHITE, 0.28),
            theme::alpha(Color32::WHITE, 0.52),
            hover,
        )
    } else {
        theme::mix(
            theme::alpha(Color32::WHITE, 0.14),
            theme::alpha(Color32::WHITE, 0.34),
            hover,
        )
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let fg = theme::mix(
        Color32::from_rgb(205, 205, 205),
        Color32::WHITE,
        hover.max(if open { 0.6 } else { 0.0 }),
    );
    paint_filters_icon(
        painter,
        Pos2::new(rect.left() + 16.0 + 7.0, rect.center().y),
        15.0,
        fg,
    );
    let text_x = rect.left() + 16.0 + 18.0 + 8.0;
    painter.text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    let mut x = text_x + galley.size().x;
    if active_count > 0 {
        let badge = Rect::from_min_size(
            Pos2::new(x + 8.0, rect.center().y - 9.0),
            Vec2::new(count_w, 18.0),
        );
        painter.rect_filled(badge, CornerRadius::same(9), theme::ACCENT);
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            count_text,
            theme::body_font(11.0),
            Color32::WHITE,
        );
        x += 8.0 + count_w;
    }
    let _ = x;
    paint_disclosure_chevron(
        painter,
        Pos2::new(rect.right() - 18.0, rect.center().y),
        11.0,
        t,
        theme::mix(theme::MUTED, Color32::WHITE, hover),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn paint_select_chevron(painter: &egui::Painter, center: Pos2, size: f32, up: f32, color: Color32) {
    let angle = up.clamp(0.0, 1.0) * std::f32::consts::PI;
    let (sin, cos) = angle.sin_cos();
    let rotate =
        |x: f32, y: f32| Pos2::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos);
    let left = rotate(-0.42 * size, -0.18 * size);
    let mid = rotate(0.0, 0.24 * size);
    let right = rotate(0.42 * size, -0.18 * size);
    let stroke = Stroke::new((size * 0.18).max(1.5), color);
    painter.line_segment([left, mid], stroke);
    painter.line_segment([mid, right], stroke);
}

/// Dropdown trigger for a category filter: label on top, current value below, chevron right.
fn filter_select(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    value: &str,
    width: f32,
    open: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(Id::unique((id_salt, "hov")), response.hovered(), 0.12);
    let t = ui
        .ctx()
        .animate_bool_with_time(Id::unique((id_salt, "open")), open, 0.16);
    let bg = if open {
        Color32::from_rgb(38, 38, 38)
    } else {
        theme::mix(
            Color32::from_rgb(26, 26, 26),
            Color32::from_rgb(34, 34, 34),
            hover,
        )
    };
    let border = if open {
        theme::mix(
            theme::alpha(Color32::WHITE, 0.32),
            theme::alpha(Color32::WHITE, 0.55),
            hover,
        )
    } else {
        theme::mix(
            theme::alpha(Color32::WHITE, 0.10),
            theme::alpha(Color32::WHITE, 0.30),
            hover,
        )
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
        Align2::LEFT_CENTER,
        label,
        theme::body_font(11.0),
        theme::mix(theme::DIM, Color32::from_rgb(185, 185, 185), hover.max(t)),
    );
    painter.text(
        Pos2::new(rect.left() + 14.0, rect.top() + 35.0),
        Align2::LEFT_CENTER,
        theme::truncate(value, 30),
        theme::body_font(14.0),
        Color32::WHITE,
    );
    paint_select_chevron(
        painter,
        Pos2::new(rect.right() - 18.0, rect.center().y),
        11.0,
        t,
        theme::mix(theme::MUTED, Color32::WHITE, hover.max(t)),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

enum FilterMenuSelection {
    None,
    Catalog(String),
    Genre(String),
    Sort(CategorySort),
}

struct FilterMenuResult {
    selection: FilterMenuSelection,
    popup_rect: Rect,
}

#[allow(clippy::too_many_arguments)]
fn filter_menu_popup(
    ctx: &egui::Context,
    anchor: Rect,
    menu: CategoryMenu,
    options: &[CatalogOption],
    genres: &[String],
    selected_catalog: &str,
    selected_genre: &str,
    genre_required: bool,
    selected_sort: CategorySort,
    scroll_to_selected: bool,
) -> FilterMenuResult {
    let screen = ctx.content_rect();
    let genre_rows = genres.len() + usize::from(!genre_required);
    let rows = match menu {
        CategoryMenu::Catalog => options.len(),
        CategoryMenu::Genre => genre_rows,
        CategoryMenu::Sort => CategorySort::ALL.len(),
    };
    let row_h = match menu {
        CategoryMenu::Catalog => 46.0,
        _ => 36.0,
    };
    let width = match menu {
        CategoryMenu::Catalog => 340.0,
        CategoryMenu::Genre => anchor.width().clamp(240.0, 360.0),
        CategoryMenu::Sort => anchor.width().clamp(200.0, 280.0),
    };
    let max_list_h = match menu {
        CategoryMenu::Catalog => 318.0,
        CategoryMenu::Genre => 342.0,
        CategoryMenu::Sort => 220.0,
    };
    let scrollable = rows as f32 * row_h > max_list_h + 0.5;
    let gutter = if scrollable { 10.0 } else { 0.0 };
    let content_h = (rows as f32 * row_h).min(max_list_h);
    let est_h = content_h + 12.0;
    let min_x = screen.left() + 8.0;
    let max_x = (screen.right() - width - 8.0).max(min_x);
    let x = anchor.left().clamp(min_x, max_x);
    let below = anchor.bottom() + 6.0;
    let y = if below + est_h <= screen.bottom() - 8.0 {
        below
    } else {
        (anchor.top() - est_h - 6.0).max(screen.top() + 8.0)
    };
    let menu_id = match menu {
        CategoryMenu::Catalog => "category-menu-catalog",
        CategoryMenu::Genre => "category-menu-genre",
        CategoryMenu::Sort => "category-menu-sort",
    };
    let mut selection = FilterMenuSelection::None;
    let area = egui::Area::new(Id::unique(menu_id))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(24, 24, 24))
                .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)))
                .corner_radius(CornerRadius::same(8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 10],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_black_alpha(175),
                })
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(width - 12.0 - gutter);
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                    let bar_visibility = if scrollable {
                        egui::scroll_area::ScrollBarVisibility::AlwaysVisible
                    } else {
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                    };
                    ScrollArea::vertical()
                        .id_salt((menu_id, "scroll"))
                        .max_height(max_list_h)
                        .scroll_bar_visibility(bar_visibility)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(width - 12.0 - gutter);
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                            match menu {
                                CategoryMenu::Catalog => {
                                    for option in options {
                                        let selected = option.key == selected_catalog;
                                        let subtitle = format!(
                                            "{} · {}",
                                            option.addon_name, option.type_label
                                        );
                                        if menu_option_row(
                                            ui,
                                            &option.label,
                                            Some(&subtitle),
                                            selected,
                                            46.0,
                                            scroll_to_selected,
                                        ) {
                                            selection =
                                                FilterMenuSelection::Catalog(option.key.clone());
                                        }
                                    }
                                }
                                CategoryMenu::Genre => {
                                    let first_default =
                                        genres.first().map(String::as_str).unwrap_or_default();
                                    let genre_active = |genre: &str| {
                                        if genre_required && selected_genre.is_empty() {
                                            genre == first_default
                                        } else {
                                            selected_genre == genre
                                        }
                                    };
                                    if !genre_required
                                        && menu_option_row(
                                            ui,
                                            "All",
                                            None,
                                            selected_genre.is_empty(),
                                            36.0,
                                            scroll_to_selected,
                                        )
                                    {
                                        selection = FilterMenuSelection::Genre(String::new());
                                    }
                                    for genre in genres {
                                        if menu_option_row(
                                            ui,
                                            genre,
                                            None,
                                            genre_active(genre),
                                            36.0,
                                            scroll_to_selected,
                                        ) {
                                            selection = FilterMenuSelection::Genre(genre.clone());
                                        }
                                    }
                                }
                                CategoryMenu::Sort => {
                                    for sort in CategorySort::ALL {
                                        if menu_option_row(
                                            ui,
                                            sort.label(),
                                            None,
                                            selected_sort == sort,
                                            36.0,
                                            scroll_to_selected,
                                        ) {
                                            selection = FilterMenuSelection::Sort(sort);
                                        }
                                    }
                                }
                            }
                        });
                });
        });
    FilterMenuResult {
        selection,
        popup_rect: area.response.rect,
    }
}

fn menu_option_row(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    selected: bool,
    height: f32,
    scroll_into_view: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if scroll_into_view && selected {
        ui.scroll_to_rect(rect, Some(Align::Center));
    }
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hov"), response.hovered(), 0.1);
    let painter = ui.painter();
    if selected || hover > 0.01 {
        let bg = if selected {
            theme::alpha(Color32::WHITE, 0.07 + 0.05 * hover)
        } else {
            theme::alpha(Color32::WHITE, 0.06 * hover)
        };
        painter.rect_filled(rect.shrink2(Vec2::new(0.0, 1.0)), CornerRadius::same(5), bg);
    }
    if selected {
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + 2.0, rect.center().y - 9.0),
                Vec2::new(3.0, 18.0),
            ),
            CornerRadius::same(2),
            theme::ACCENT,
        );
    }
    let text_left = rect.left() + 15.0;
    if let Some(subtitle) = subtitle {
        painter.text(
            Pos2::new(text_left, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            theme::truncate(title, 30),
            theme::body_font(14.0),
            if selected {
                Color32::WHITE
            } else {
                Color32::from_rgb(222, 222, 222)
            },
        );
        painter.text(
            Pos2::new(text_left, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            theme::truncate(subtitle, 36),
            theme::body_font(11.5),
            theme::MUTED,
        );
    } else {
        painter.text(
            Pos2::new(text_left, rect.center().y),
            Align2::LEFT_CENTER,
            theme::truncate(title, 34),
            theme::body_font(13.5),
            if selected {
                Color32::WHITE
            } else {
                Color32::from_rgb(214, 214, 214)
            },
        );
    }
    if selected {
        widgets::paint_icon(
            painter,
            Pos2::new(rect.right() - 18.0, rect.center().y),
            15.0,
            Icon::Check,
            theme::ACCENT,
            false,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn sorted_category_items(
    items: &[MetaPreview],
    query: &str,
    searchable: bool,
    sort: CategorySort,
) -> Vec<MetaPreview> {
    let needle = query.trim().to_lowercase();
    let mut out: Vec<MetaPreview> = items
        .iter()
        .filter(|item| {
            if searchable || needle.is_empty() {
                return true;
            }
            item.name.to_lowercase().contains(&needle)
                || item
                    .genres
                    .iter()
                    .any(|genre| genre.to_lowercase().contains(&needle))
        })
        .cloned()
        .collect();
    match sort {
        CategorySort::Default => {}
        CategorySort::Rating => out.sort_by(|a, b| {
            let rating = |item: &MetaPreview| {
                item.imdb_rating
                    .as_deref()
                    .and_then(|value| value.trim().parse::<f32>().ok())
                    .unwrap_or(-1.0)
            };
            rating(b)
                .partial_cmp(&rating(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        CategorySort::Year => out.sort_by_key(|item| std::cmp::Reverse(year_of(item))),
        CategorySort::Name => out.sort_by_key(|item| item.name.to_lowercase()),
    }
    out
}

fn year_of(item: &MetaPreview) -> i32 {
    let Some(info) = item.release_info.as_deref() else {
        return i32::MIN;
    };
    let digits: String = info.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i32>().unwrap_or(i32::MIN)
}

fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::heading_font(42.0))
            .color(Color32::WHITE),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(subtitle)
            .font(theme::body_font(15.0))
            .color(theme::MUTED),
    );
    ui.add_space(8.0);
}

fn section_heading(ui: &mut Ui, title: &str, count: Option<usize>) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::body_font(20.0))
                .color(Color32::WHITE),
        );
        if let Some(count) = count {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 28))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(count.to_string())
                            .font(theme::body_font(12.0))
                            .color(Color32::from_rgb(216, 216, 216)),
                    );
                });
        }
    });
    ui.add_space(10.0);
}

/// Full-width Discover catalog tabs: every option shares the row equally,
/// with a bold display title and small uppercase type label.
fn discover_tab_row(ui: &mut Ui, options: &[CatalogOption], selected_idx: usize) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let mut clicked_index = None;
    let avail = ui.available_width();
    let gap = 6.0;
    let max_cols = (((avail + gap) / (168.0 + gap)).floor() as usize).max(1);
    let per_row = options.len().min(max_cols);
    let slot_w = ((avail - gap * per_row.saturating_sub(1) as f32) / per_row as f32)
        .floor()
        .max(80.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, 4.0);
        for chunk_start in (0..options.len()).step_by(per_row) {
            let chunk_end = (chunk_start + per_row).min(options.len());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
                for (offset, option) in options[chunk_start..chunk_end].iter().enumerate() {
                    let index = chunk_start + offset;
                    let active = index == selected_idx;
                    if discover_tab(ui, index, option, active, slot_w) {
                        clicked_index = Some(index);
                    }
                }
            });
        }
    });
    clicked_index
}

fn discover_tab(
    ui: &mut Ui,
    index: usize,
    option: &CatalogOption,
    active: bool,
    width: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    let id = Id::unique(("discover-tab", index, &option.key));
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hov"), response.hovered(), 0.14);
    let active_t = ui
        .ctx()
        .animate_bool_with_time(id.with("active"), active, 0.22);

    let label = option.label.clone();
    let type_text = option.type_label.to_uppercase();
    let gap_text = 8.0;
    let max_text_w = (width - 24.0).max(40.0);
    let base_size = 19.0;
    let base_label_w = ui
        .painter()
        .layout_no_wrap(
            label.clone(),
            theme::heading_font(base_size),
            Color32::WHITE,
        )
        .size()
        .x;
    let base_type_w = ui
        .painter()
        .layout_no_wrap(type_text.clone(), theme::body_font(11.5), Color32::WHITE)
        .size()
        .x;
    let needed = base_label_w + gap_text + base_type_w;
    let fit = if needed > max_text_w {
        (max_text_w / needed.max(1.0)).max(0.72)
    } else {
        1.0
    };
    let label_size = base_size * fit;
    let type_size = (11.5 * fit.max(0.88)).max(9.5);
    let label_font = theme::heading_font(label_size);
    let type_font = theme::body_font(type_size);
    let label_galley =
        ui.painter()
            .layout_no_wrap(label.clone(), label_font.clone(), Color32::WHITE);
    let type_galley =
        ui.painter()
            .layout_no_wrap(type_text.clone(), type_font.clone(), Color32::WHITE);
    let text_gap = gap_text * fit;
    let group_w = label_galley.size().x + text_gap + type_galley.size().x;
    let start_x = rect.center().x - group_w * 0.5;
    let center_y = rect.center().y - 2.0;

    let painter = ui.painter();
    let emphasis = hover.max(active_t);
    if emphasis > 0.01 {
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.max.y - 3.0)),
            CornerRadius::same(6),
            theme::alpha(Color32::WHITE, 0.045 * emphasis),
        );
    }
    let label_color = theme::mix(Color32::from_rgb(172, 172, 172), Color32::WHITE, emphasis);
    let type_color = theme::mix(
        Color32::from_rgb(148, 148, 148),
        Color32::from_rgb(232, 232, 232),
        emphasis,
    );
    painter.text(
        Pos2::new(start_x, center_y),
        Align2::LEFT_CENTER,
        label,
        label_font,
        label_color,
    );
    painter.text(
        Pos2::new(start_x + label_galley.size().x + text_gap, center_y + 1.0),
        Align2::LEFT_CENTER,
        type_text,
        type_font,
        type_color,
    );
    if active_t > 0.001 {
        let inset = 14.0;
        let full_w = (rect.width() - inset * 2.0).max(10.0);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + inset, rect.bottom() - 3.0),
                Vec2::new(full_w * active_t, 3.0),
            ),
            CornerRadius::same(2),
            theme::ACCENT,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn pill_tab(ui: &mut Ui, label: &str, count: usize, active: bool, icon: Icon) -> bool {
    let font = theme::body_font(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let count_text = count.to_string();
    let count_galley =
        ui.painter()
            .layout_no_wrap(count_text.clone(), theme::body_font(11.0), Color32::WHITE);
    let width = 16.0 + 17.0 + 7.0 + galley.size().x + 8.0 + count_galley.size().x + 14.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("on"), active, 0.2);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hov"), response.hovered(), 0.15);
    let bg = if active {
        Color32::WHITE
    } else {
        theme::mix(
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            hover,
        )
    };
    let fg = theme::mix(Color32::from_rgb(199, 199, 199), Color32::BLACK, t);
    let border = theme::mix(
        Color32::from_rgba_unmultiplied(255, 255, 255, (46.0 + 26.0 * hover) as u8),
        Color32::WHITE,
        t,
    );
    ui.painter().rect_filled(rect, CornerRadius::same(18), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(18),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    widgets::paint_icon(
        ui.painter(),
        Pos2::new(rect.left() + 24.0, rect.center().y),
        15.0,
        icon,
        fg,
        active && icon == Icon::Star,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 40.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    let badge_bg = theme::mix(
        Color32::from_rgba_unmultiplied(255, 255, 255, 36),
        Color32::from_rgba_unmultiplied(0, 0, 0, 30),
        t,
    );
    let badge_rect = Rect::from_min_size(
        Pos2::new(
            rect.left() + 40.0 + galley.size().x + 8.0,
            rect.center().y - 9.0,
        ),
        Vec2::new(count_galley.size().x + 12.0, 18.0),
    );
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same(9), badge_bg);
    ui.painter().text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        count_text,
        theme::body_font(11.0),
        fg,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn paint_small_link_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let painter = ui.painter();
    painter.circle_stroke(
        rect.center(),
        6.5,
        Stroke::new(1.5, Color32::from_rgb(140, 140, 140)),
    );
    painter.line_segment(
        [
            Pos2::new(rect.center().x + 5.0, rect.center().y + 5.0),
            Pos2::new(rect.center().x + 9.0, rect.center().y + 9.0),
        ],
        Stroke::new(1.6, Color32::from_rgb(140, 140, 140)),
    );
}

pub(crate) fn paint_skeleton_grid(ui: &mut Ui, ctx: &egui::Context, count: usize) {
    let width = ui.available_width();
    let gap = 14.0;
    let cols = (((width + gap) / (148.0 + gap)).floor() as usize).max(2);
    let card_w = ((width - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(80.0);
    let card_h = card_w * 1.5;
    let rows = count.div_ceil(cols);
    for row in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for _ in 0..cols {
                widgets::skeleton(ui, Vec2::new(card_w, card_h));
            }
        });
        if row + 1 < rows {
            ui.add_space(20.0);
        }
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(45));
}

fn empty_state_simple(ui: &mut Ui, _ctx: &egui::Context, title: &str, text: &str) {
    ui.add_space(34.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::body_font(21.0))
                .color(Color32::WHITE),
        );
        ui.label(
            RichText::new(text)
                .font(theme::body_font(14.0))
                .color(Color32::from_rgb(163, 163, 163)),
        );
    });
    ui.add_space(30.0);
}

fn empty_state(
    ui: &mut Ui,
    ctx: &egui::Context,
    title: &str,
    text: &str,
    button: Option<&str>,
) -> (bool, Rect) {
    let mut clicked = false;
    ui.add_space(28.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::body_font(21.0))
                .color(Color32::WHITE),
        );
        ui.label(
            RichText::new(text)
                .font(theme::body_font(14.0))
                .color(Color32::from_rgb(163, 163, 163)),
        );
        if let Some(label) = button {
            ui.add_space(8.0);
            if widgets::light_button(ui, label, false, None) {
                clicked = true;
            }
        }
    });
    let _ = ctx;
    ui.add_space(24.0);
    (clicked, Rect::NOTHING)
}

pub(crate) fn empty_state_with_button(
    ui: &mut Ui,
    ctx: &egui::Context,
    title: &str,
    text: &str,
    button: &str,
) -> bool {
    empty_state(ui, ctx, title, text, Some(button)).0
}

fn setting_row(
    ui: &mut Ui,
    label_width: f32,
    label: &str,
    hint: &str,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(label_width.max(180.0));
            ui.label(
                RichText::new(label)
                    .font(theme::body_font(15.0))
                    .color(Color32::from_rgb(242, 242, 242)),
            );
            ui.label(
                RichText::new(hint)
                    .font(theme::body_font(13.0))
                    .color(Color32::from_rgb(151, 151, 151)),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            control(ui);
        });
    });
}

fn settings_panel(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.08)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(26, 22))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            ui.label(
                RichText::new(title)
                    .font(theme::body_font(20.0))
                    .color(Color32::WHITE),
            );
            ui.add_space(4.0);
            let (line, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .rect_filled(line, 0.0, theme::alpha(Color32::WHITE, 0.08));
            ui.add_space(8.0);
            body(ui);
        });
}

fn path_box(ui: &mut Ui, path: &str) {
    Frame::new()
        .fill(Color32::from_rgb(17, 17, 17))
        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.08)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(path)
                    .font(egui::FontId::monospace(12.5))
                    .color(Color32::from_rgb(207, 207, 207)),
            );
        });
}

fn filter_pill(ui: &mut Ui, label: &str, active: bool) -> bool {
    let font = theme::body_font(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let size = Vec2::new(galley.size().x + 24.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("pill"), response.hovered(), 0.12);
    let bg = if active {
        Color32::WHITE
    } else {
        theme::mix(
            Color32::from_rgba_unmultiplied(36, 36, 36, 220),
            Color32::from_rgba_unmultiplied(54, 54, 54, 235),
            hover,
        )
    };
    ui.painter().rect_filled(rect, 0.0, Color32::TRANSPARENT);
    ui.painter().rect_filled(
        Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 30.0)),
        CornerRadius::same(4),
        bg,
    );
    let fg = if active {
        Color32::BLACK
    } else {
        theme::mix(theme::MUTED, Color32::WHITE, hover)
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn browser_resource_tags(manifest: &Manifest) -> Vec<String> {
    let mut tags = Vec::new();
    if manifest.supports_resource_any("catalog") {
        tags.push("Catalogs".into());
    }
    if manifest.supports_resource_any("stream") {
        tags.push("Streams".into());
    }
    if manifest.supports_resource_any("subtitles") {
        tags.push("Subtitles".into());
    }
    if manifest.supports_resource_any("meta") && tags.len() < 3 {
        tags.push("Metadata".into());
    }
    if tags.is_empty() {
        tags.push("Other".into());
    }
    tags
}

fn browser_card(
    ui: &mut Ui,
    addon: &InstalledAddon,
    installed: bool,
    busy: bool,
    textures: &std::collections::HashMap<String, eframe::egui::TextureHandle>,
    install_url: &mut Option<String>,
) {
    let manifest = &addon.manifest;
    Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.08)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(138.0);
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            ui.horizontal(|ui| {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(
                    logo_rect,
                    CornerRadius::same(8),
                    Color32::from_rgb(36, 36, 36),
                );
                painter.rect_stroke(
                    logo_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.1)),
                    StrokeKind::Inside,
                );
                if let Some(tex) = manifest.logo.as_deref().and_then(|url| textures.get(url)) {
                    theme::paint_cover(painter, tex, logo_rect.shrink(4.0), Color32::WHITE);
                } else {
                    let initial = manifest
                        .name
                        .chars()
                        .next()
                        .unwrap_or('L')
                        .to_uppercase()
                        .to_string();
                    painter.text(
                        logo_rect.center(),
                        Align2::CENTER_CENTER,
                        initial,
                        theme::heading_font(20.0),
                        theme::ACCENT,
                    );
                }
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        ui.label(
                            RichText::new(theme::truncate(&manifest.name, 28))
                                .font(theme::body_font(16.0))
                                .color(Color32::WHITE),
                        );
                        Frame::new()
                            .fill(theme::alpha(Color32::WHITE, 0.08))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("v{}", manifest.version))
                                        .font(theme::body_font(10.5))
                                        .color(theme::MUTED),
                                );
                            });
                    });
                    ui.label(
                        RichText::new(theme::truncate(&manifest.id, 36))
                            .font(theme::body_font(11.0))
                            .color(Color32::from_rgb(150, 150, 150)),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if installed {
                        Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(70, 211, 105, 20))
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(70, 211, 105, 76),
                            ))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Installed")
                                        .font(theme::body_font(12.0))
                                        .color(theme::GREEN),
                                );
                            });
                    } else if busy {
                        widgets::spinner(ui, 18.0);
                    } else if widgets::light_button(ui, "Install", false, None) {
                        *install_url = Some(addon.manifest_url.clone());
                    }
                });
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                for tag in browser_resource_tags(manifest) {
                    Frame::new()
                        .fill(Color32::from_rgb(38, 38, 38))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tag)
                                    .font(theme::body_font(10.5))
                                    .color(Color32::from_rgb(176, 176, 176)),
                            );
                        });
                }
                let types = manifest
                    .types
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                if !types.is_empty() {
                    ui.label(
                        RichText::new(types)
                            .font(theme::body_font(10.5))
                            .color(theme::DIM),
                    );
                }
            });
            let desc = manifest.description.as_deref().unwrap_or("").trim();
            if !desc.is_empty() {
                ui.label(
                    RichText::new(theme::truncate(desc, 190))
                        .font(theme::body_font(12.5))
                        .color(Color32::from_rgb(166, 166, 166)),
                );
            }
        });
}

#[allow(dead_code)]
fn _unused(_: AnnotatedStream) {
    let _ = catalog_key;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, rating: &str, year: &str, media_type: &str) -> MetaPreview {
        MetaPreview {
            id: name.to_string(),
            media_type: media_type.to_string(),
            name: name.to_string(),
            imdb_rating: Some(rating.to_string()),
            release_info: Some(year.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn category_sorting_orders_by_rating_year_and_name() {
        let items = vec![
            item("Alpha", "7.1", "2020", "movie"),
            item("Gamma", "9.2", "2018", "series"),
            item("Beta", "8.4", "2024", "movie"),
        ];
        let names = |sort| -> Vec<String> {
            sorted_category_items(&items, "", true, sort)
                .into_iter()
                .map(|item| item.name)
                .collect()
        };
        assert_eq!(names(CategorySort::Default), vec!["Alpha", "Gamma", "Beta"]);
        assert_eq!(names(CategorySort::Rating), vec!["Gamma", "Beta", "Alpha"]);
        assert_eq!(names(CategorySort::Year), vec!["Beta", "Alpha", "Gamma"]);
        assert_eq!(names(CategorySort::Name), vec!["Alpha", "Beta", "Gamma"]);
    }

    #[test]
    fn category_local_search_filters_only_when_catalog_is_not_searchable() {
        let items = vec![
            item("Dune", "8.0", "2021", "movie"),
            item("Arrival", "7.9", "2016", "movie"),
        ];
        let searched = sorted_category_items(&items, "du", false, CategorySort::Default);
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].name, "Dune");
        let server_searched = sorted_category_items(&items, "du", true, CategorySort::Default);
        assert_eq!(server_searched.len(), 2);
    }
}
