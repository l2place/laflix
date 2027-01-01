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

/// Horizontal space kept clear at the top-right for the custom window controls.
pub(crate) const WINDOW_CHROME_RESERVED: f32 = 144.0;
const WINDOW_CONTROL_W: f32 = 42.0;
const WINDOW_CONTROL_H: f32 = 32.0;
const WINDOW_CONTROLS_RIGHT_MARGIN: f32 = 8.0;
const WINDOW_CONTROLS_TOP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowControl {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn toggle_maximized(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
}

fn window_control_button(ui: &mut Ui, id_salt: &str, kind: WindowControl) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(WINDOW_CONTROL_W, WINDOW_CONTROL_H),
        Sense::click(),
    );
    let hover =
        ui.ctx()
            .animate_bool_with_time(Id::unique((id_salt, "h")), response.hovered(), 0.12);
    let is_close = kind == WindowControl::Close;
    if hover > 0.01 {
        let (rgb, base_alpha) = if is_close {
            (Color32::from_rgb(196, 43, 28), 1.0)
        } else {
            (Color32::WHITE, 0.12)
        };
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            theme::alpha(rgb, base_alpha * hover),
        );
    }
    let color = theme::mix(Color32::from_rgb(215, 215, 215), Color32::WHITE, hover);
    let painter = ui.painter();
    let center = rect.center();
    let stroke = Stroke::new(1.4, color);
    match kind {
        WindowControl::Minimize => {
            painter.line_segment(
                [
                    Pos2::new(center.x - 5.0, center.y),
                    Pos2::new(center.x + 5.0, center.y),
                ],
                stroke,
            );
        }
        WindowControl::Maximize => {
            let box_rect = Rect::from_center_size(center, Vec2::splat(10.0));
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(1),
                Stroke::new(1.3, color),
                StrokeKind::Inside,
            );
        }
        WindowControl::Restore => {
            let back =
                Rect::from_min_size(Pos2::new(center.x - 2.0, center.y - 5.5), Vec2::splat(7.5));
            let front =
                Rect::from_min_size(Pos2::new(center.x - 5.0, center.y - 2.5), Vec2::splat(7.5));
            painter.rect_stroke(
                front,
                CornerRadius::same(1),
                Stroke::new(1.3, color),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(back.left() + 0.5, back.top()),
                    Pos2::new(back.right(), back.top()),
                ],
                Stroke::new(1.3, color),
            );
            painter.line_segment(
                [
                    Pos2::new(back.right(), back.top()),
                    Pos2::new(back.right(), back.bottom() - 0.5),
                ],
                Stroke::new(1.3, color),
            );
        }
        WindowControl::Close => {
            let d = 4.6;
            painter.line_segment(
                [
                    Pos2::new(center.x - d, center.y - d),
                    Pos2::new(center.x + d, center.y + d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + d, center.y - d),
                    Pos2::new(center.x - d, center.y + d),
                ],
                stroke,
            );
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn resize_handle(
    ctx: &egui::Context,
    id_salt: &str,
    rect: Rect,
    cursor: CursorIcon,
    direction: egui::ResizeDirection,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    egui::Area::new(Id::unique(id_salt))
        .order(Order::Tooltip)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
            if response.hovered() || response.dragged() {
                ctx.set_cursor_icon(cursor);
            }
            if response.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        });
}

fn view_window_resize_handles(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let screen = ctx.content_rect();
    let b = 6.0;
    let c = 12.0;
    use egui::CursorIcon as Cur;
    use egui::ResizeDirection as Dir;
    let l = screen.left();
    let r = screen.right();
    let t = screen.top();
    let bt = screen.bottom();
    // Edges
    resize_handle(
        ctx,
        "laflix-resize-n",
        Rect::from_min_max(Pos2::new(l + c, t), Pos2::new(r - c, t + b)),
        Cur::ResizeVertical,
        Dir::North,
    );
    resize_handle(
        ctx,
        "laflix-resize-s",
        Rect::from_min_max(Pos2::new(l + c, bt - b), Pos2::new(r - c, bt)),
        Cur::ResizeVertical,
        Dir::South,
    );
    resize_handle(
        ctx,
        "laflix-resize-w",
        Rect::from_min_max(Pos2::new(l, t + c), Pos2::new(l + b, bt - c)),
        Cur::ResizeHorizontal,
        Dir::West,
    );
    resize_handle(
        ctx,
        "laflix-resize-e",
        Rect::from_min_max(Pos2::new(r - b, t + c), Pos2::new(r, bt - c)),
        Cur::ResizeHorizontal,
        Dir::East,
    );
    // Corners
    resize_handle(
        ctx,
        "laflix-resize-nw",
        Rect::from_min_max(Pos2::new(l, t), Pos2::new(l + c, t + c)),
        Cur::ResizeNwSe,
        Dir::NorthWest,
    );
    resize_handle(
        ctx,
        "laflix-resize-ne",
        Rect::from_min_max(Pos2::new(r - c, t), Pos2::new(r, t + c)),
        Cur::ResizeNeSw,
        Dir::NorthEast,
    );
    resize_handle(
        ctx,
        "laflix-resize-sw",
        Rect::from_min_max(Pos2::new(l, bt - c), Pos2::new(l + c, bt)),
        Cur::ResizeNeSw,
        Dir::SouthWest,
    );
    resize_handle(
        ctx,
        "laflix-resize-se",
        Rect::from_min_max(Pos2::new(r - c, bt - c), Pos2::new(r, bt)),
        Cur::ResizeNwSe,
        Dir::SouthEast,
    );
}

impl LaflixApp {
    /// Borderless window chrome: custom minimise / maximise / close controls,
    /// resize hit zones, and a drag strip when no top nav is present.
    pub(crate) fn view_window_chrome(&mut self, ctx: &egui::Context, _now: f64) {
        if self
            .player
            .as_ref()
            .is_some_and(|session| session.fullscreen)
        {
            return;
        }
        let screen = ctx.content_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let controls_w = WINDOW_CONTROL_W * 3.0;
        let controls_pos = Pos2::new(
            screen.right() - WINDOW_CONTROLS_RIGHT_MARGIN - controls_w,
            WINDOW_CONTROLS_TOP,
        );
        egui::Area::new(Id::unique("laflix-window-controls"))
            .order(Order::Tooltip)
            .fixed_pos(controls_pos)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                    if window_control_button(ui, "window-min", WindowControl::Minimize) {
                        self.minimize_window(ctx);
                    }
                    let max_kind = if maximized {
                        WindowControl::Restore
                    } else {
                        WindowControl::Maximize
                    };
                    if window_control_button(ui, "window-max", max_kind) {
                        toggle_maximized(ctx);
                    }
                    if window_control_button(ui, "window-close", WindowControl::Close) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });

        // Pages without the top nav (onboarding and the player) still need a drag handle.
        let player_active = self.player.is_some();
        let onboarding = self.page == Page::Home && self.addons.is_empty();
        if player_active || onboarding {
            let drag_h = if player_active { 20.0 } else { 40.0 };
            let strip_w = (controls_pos.x - 8.0).max(10.0);
            egui::Area::new(Id::unique("laflix-window-drag-strip"))
                .order(Order::Tooltip)
                .fixed_pos(Pos2::ZERO)
                .show(ctx, |ui| {
                    let (_, response) =
                        ui.allocate_exact_size(Vec2::new(strip_w, drag_h), Sense::click_and_drag());
                    if response.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if response.double_clicked() {
                        toggle_maximized(ctx);
                    }
                });
        }

        view_window_resize_handles(ctx);
    }

    /// Blocking overlay shown while the torrent engine fetches metadata and
    /// registers the localhost streaming bridge for the chosen source.
    pub(crate) fn view_torrent_pending(&self, ctx: &egui::Context, now: f64) {
        let Some(pending) = &self.torrent_pending else {
            return;
        };
        let screen = ctx.content_rect();
        let title = pending.title.clone();
        egui::Area::new(Id::unique("laflix-torrent-pending"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 168));
                let card_w = 440.0_f32.min((screen.width() - 48.0).max(200.0));
                let card = Rect::from_center_size(screen.center(), Vec2::new(card_w, 154.0));
                let painter = ui.painter();
                painter.rect_filled(card, CornerRadius::same(10), Color32::from_rgb(24, 24, 24));
                painter.rect_stroke(
                    card,
                    CornerRadius::same(10),
                    Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)),
                    StrokeKind::Inside,
                );
                theme::paint_spinner(
                    painter,
                    Pos2::new(card.center().x, card.top() + 44.0),
                    16.0,
                    now,
                    theme::ACCENT,
                );
                painter.text(
                    Pos2::new(card.center().x, card.top() + 84.0),
                    Align2::CENTER_CENTER,
                    "Opening torrent stream",
                    theme::body_font(16.5),
                    Color32::WHITE,
                );
                painter.text(
                    Pos2::new(card.center().x, card.top() + 109.0),
                    Align2::CENTER_CENTER,
                    theme::truncate(&title, 54),
                    theme::body_font(12.5),
                    theme::MUTED,
                );
                painter.text(
                    Pos2::new(card.center().x, card.top() + 129.0),
                    Align2::CENTER_CENTER,
                    "Fetching metadata and connecting to peers…",
                    theme::body_font(11.5),
                    theme::DIM,
                );
            });
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    /// Minimises via Win32 directly. `ViewportCommand::Minimized` goes through
    /// winit's flag diffing, which skips the minimise after a maximise/restore
    /// cycle; ShowWindow(SW_MINIMIZE) always works.
    fn minimize_window(&self, ctx: &egui::Context) {
        #[cfg(windows)]
        {
            if self.window_hwnd != 0 {
                #[link(name = "user32")]
                extern "system" {
                    fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd: i32) -> i32;
                }
                unsafe {
                    ShowWindow(self.window_hwnd as *mut core::ffi::c_void, 6);
                }
                return;
            }
        }
        let _ = self.window_hwnd;
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }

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
            Page::Search => {
                self.nav_search_open = true;
                self.nav_search_focus = true;
            }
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
        let mut nav_open = self.nav_search_open;
        let nav_focus = self.nav_search_focus;
        let mut nav_query = self.search.query.clone();
        let mut nav_query_changed = false;
        let mut nav_submitted = false;
        let mut open_search_requested = false;
        let mut nav_close_requested = false;
        let mut search_rect: Option<Rect> = None;

        egui::Area::new(Id::unique("laflix-top-nav"))
            .order(Order::Middle)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                let (rect, nav_bg) = ui
                    .allocate_exact_size(Vec2::new(screen.width(), 68.0), Sense::click_and_drag());
                if nav_bg.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if nav_bg.double_clicked() {
                    toggle_maximized(ctx);
                }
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
                    Pos2::new(rect.right() - WINDOW_CHROME_RESERVED, rect.bottom()),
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
                            open_search_requested = true;
                        }
                        if widgets::nav_link(ui, "My List", self.page == Page::Library) {
                            target = Some(Page::Library);
                        }
                        ui.add_space(4.0);
                        let remaining = ui.available_width();
                        let max_extra = (remaining - 235.0).clamp(70.0, 320.0);
                        // Slide the expanding bar toward the middle of the gap
                        // between My List and Add-ons.
                        let expand_ease = theme::ease_out(ctx.animate_bool_with_time(
                            Id::unique("nav-search-open"),
                            nav_open,
                            0.26,
                        ));
                        let free = (remaining - 235.0 - (38.0 + max_extra)).max(0.0);
                        ui.add_space((free * 0.5 * expand_ease).min(120.0));
                        let search_result = nav_search_widget(
                            ui,
                            ctx,
                            &mut nav_query,
                            nav_open,
                            nav_focus,
                            max_extra,
                        );
                        search_rect = Some(search_result.rect);
                        if search_result.open_requested {
                            nav_open = true;
                        }
                        if search_result.close_requested {
                            nav_close_requested = true;
                        }
                        if search_result.changed {
                            nav_query_changed = true;
                        }
                        if search_result.submitted {
                            nav_submitted = true;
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

        // Recent-search menu appears while the bar is open and empty.
        let recent = self.prefs.recent_searches.clone();
        let mut history_choice: Option<String> = None;
        let mut history_clear = false;
        let mut history_inside = false;
        if nav_open && nav_query.trim().is_empty() && !recent.is_empty() {
            if let Some(anchor) = search_rect {
                let result = search_history_popup(ctx, anchor, &recent);
                history_choice = result.chosen;
                history_clear = result.clear;
                history_inside = result.inside;
            }
        }
        let mut focus_next = false;
        if let Some(choice) = history_choice {
            self.search.query = choice.clone();
            self.search.dirty = false;
            self.trigger_search(ctx, choice);
            target = Some(Page::Search);
            nav_open = true;
            nav_close_requested = false;
            focus_next = true;
        }
        if history_clear {
            self.prefs.recent_searches.clear();
            self.persist_config();
            nav_close_requested = false;
            focus_next = true;
        }
        if nav_close_requested && !history_inside {
            nav_open = false;
        }
        if open_search_requested {
            nav_open = true;
            target = Some(Page::Search);
            focus_next = true;
        }
        if nav_query_changed {
            self.search.query = nav_query.clone();
            self.search.dirty = true;
            self.search.changed_at = now;
            nav_open = true;
            if self.page != Page::Search {
                target = Some(Page::Search);
            }
        }
        if nav_submitted {
            let trimmed = nav_query.trim().to_string();
            if trimmed.len() >= 2 {
                self.search.query = trimmed.clone();
                self.search.dirty = false;
                self.trigger_search(ctx, trimmed);
                target = Some(Page::Search);
            }
        }
        let leaving_search = matches!(&target, Some(page) if *page != Page::Search);
        if leaving_search {
            nav_open = false;
        }
        if (!nav_open || leaving_search)
            && (self.nav_search_open
                || !self.search.query.is_empty()
                || !self.search.results.is_empty()
                || self.search.loading)
        {
            self.reset_search();
        }
        self.nav_search_open = nav_open;
        self.nav_search_focus = focus_next;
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
                        let (art_rect, art_resp) =
                            ui.allocate_exact_size(Vec2::new(width, 192.0), Sense::click());
                        if art_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if art_resp.clicked() {
                            action = Some(HoverAction::Details(item.clone()));
                        }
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
                                    let title_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(theme::truncate(&item.name, 30))
                                                .font(theme::body_font(20.0))
                                                .color(Color32::WHITE),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if title_resp.hovered() {
                                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if title_resp.clicked() {
                                        action = Some(HoverAction::Details(item.clone()));
                                    }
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
                                                    RichText::new(match item.media_type.as_str() {
                                                        "series" => "SERIES",
                                                        "anime" => "ANIME",
                                                        _ => "FILM",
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

struct NavSearchResult {
    changed: bool,
    submitted: bool,
    open_requested: bool,
    close_requested: bool,
    rect: Rect,
}

struct SearchHistoryResult {
    chosen: Option<String>,
    clear: bool,
    inside: bool,
}

/// Floating recent-search menu shown while the top-bar search is open and empty.
fn search_history_popup(
    ctx: &egui::Context,
    anchor: Rect,
    recent: &[String],
) -> SearchHistoryResult {
    let screen = ctx.content_rect();
    let width = anchor
        .width()
        .max(320.0)
        .min((screen.width() - 16.0).max(220.0));
    let x = anchor.left().clamp(
        screen.left() + 8.0,
        (screen.right() - width - 8.0).max(screen.left() + 8.0),
    );
    let y = anchor.bottom() + 6.0;
    let inner_w = width - 12.0;
    let mut chosen: Option<String> = None;
    let mut clear = false;
    let area = egui::Area::new(Id::unique("nav-search-history"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(26, 26, 26))
                .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)))
                .corner_radius(CornerRadius::same(10))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 12],
                    blur: 34,
                    spread: 0,
                    color: Color32::from_black_alpha(175),
                })
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Recent searches")
                                .font(theme::body_font(11.0))
                                .color(theme::MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (clear_rect, clear_resp) =
                                ui.allocate_exact_size(Vec2::new(46.0, 22.0), Sense::click());
                            let clear_hover = ctx.animate_bool_with_time(
                                clear_resp.id.with("h"),
                                clear_resp.hovered(),
                                0.12,
                            );
                            ui.painter().text(
                                clear_rect.center(),
                                Align2::CENTER_CENTER,
                                "Clear",
                                theme::body_font(11.5),
                                theme::mix(theme::MUTED, Color32::WHITE, clear_hover),
                            );
                            if clear_resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if clear_resp.clicked() {
                                clear = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    for entry in recent.iter().take(5) {
                        let (row, resp) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 34.0), Sense::click());
                        let hover =
                            ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
                        if hover > 0.01 {
                            ui.painter().rect_filled(
                                row.shrink2(Vec2::new(0.0, 1.0)),
                                CornerRadius::same(6),
                                theme::alpha(Color32::WHITE, 0.07 * hover),
                            );
                        }
                        widgets::paint_icon(
                            ui.painter(),
                            Pos2::new(row.left() + 18.0, row.center().y),
                            14.0,
                            Icon::Search,
                            theme::mix(theme::MUTED, Color32::WHITE, hover),
                            false,
                        );
                        ui.painter().text(
                            Pos2::new(row.left() + 36.0, row.center().y),
                            Align2::LEFT_CENTER,
                            theme::truncate(entry, 44),
                            theme::body_font(13.5),
                            theme::mix(Color32::from_rgb(205, 205, 205), Color32::WHITE, hover),
                        );
                        if resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            chosen = Some(entry.clone());
                        }
                    }
                });
        });
    let popup_rect = area.response.rect;
    let inside = ctx
        .pointer_interact_pos()
        .is_some_and(|pos| popup_rect.contains(pos));
    SearchHistoryResult {
        chosen,
        clear,
        inside,
    }
}

/// Expanding search in the top nav: collapsed to a round magnifier button,
/// then widens into a glass pill with a focused input.
fn nav_search_widget(
    ui: &mut Ui,
    ctx: &egui::Context,
    query: &mut String,
    open: bool,
    request_focus: bool,
    max_extra: f32,
) -> NavSearchResult {
    let t = ctx.animate_bool_with_time(Id::unique("nav-search-open"), open, 0.26);
    let ease = theme::ease_out(t);
    let icon_w = 38.0;
    let height = 36.0;
    let extra = max_extra * ease;
    let total_w = icon_w + extra;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
    let input_id = Id::unique("nav-search-input");
    let focused = ctx.memory(|m| m.has_focus(input_id));
    let focus_t = ctx.animate_bool_with_time(Id::unique("nav-search-focus"), focused && open, 0.16);
    let pointer = ctx.pointer_interact_pos();
    let icon_rect = Rect::from_min_size(rect.min, Vec2::new(icon_w, height));
    let icon_hovered = pointer.is_some_and(|p| icon_rect.contains(p));
    let mut result = NavSearchResult {
        changed: false,
        submitted: false,
        open_requested: false,
        close_requested: false,
        rect,
    };

    if ease > 0.01 {
        let radius = CornerRadius::same((height * 0.5) as u8);
        let emphasis = focus_t.max(ease * 0.25);
        // Soft halo + raised glass fill.
        for (expand, alpha) in [(5.0, 14u8), (3.0, 24)] {
            ui.painter().rect_filled(
                rect.expand(expand).translate(Vec2::new(0.0, 1.0)),
                CornerRadius::same((height * 0.5 + expand) as u8),
                Color32::from_black_alpha((alpha as f32 * ease) as u8),
            );
        }
        if focus_t > 0.01 {
            ui.painter().rect_filled(
                rect.expand(2.0),
                CornerRadius::same((height * 0.5 + 2.0) as u8),
                theme::alpha(theme::ACCENT, 0.13 * focus_t),
            );
        }
        let fill = theme::mix(
            Color32::from_rgb(29, 29, 29),
            Color32::from_rgb(38, 38, 38),
            emphasis,
        );
        ui.painter()
            .rect_filled(rect, radius, theme::alpha(fill, 0.97 * ease));
        let sheen = Rect::from_min_size(
            Pos2::new(rect.left() + 14.0, rect.top() + 1.0),
            Vec2::new((rect.width() - 28.0).max(0.0), 1.0),
        );
        ui.painter().rect_filled(
            sheen,
            CornerRadius::same(1),
            theme::alpha(Color32::WHITE, 0.11 * ease),
        );
        let border = if focus_t > 0.01 {
            theme::mix(
                theme::alpha(Color32::WHITE, 0.20),
                theme::alpha(theme::ACCENT, 0.86),
                focus_t,
            )
        } else {
            theme::alpha(Color32::WHITE, 0.20)
        };
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0 + 0.15 * focus_t, border),
            StrokeKind::Inside,
        );
    } else if icon_hovered {
        ui.painter().rect_filled(
            icon_rect,
            CornerRadius::same(18),
            theme::alpha(Color32::WHITE, 0.08),
        );
    }

    let icon_hover: f32 = if icon_hovered { 1.0 } else { 0.0 };
    let icon_color = theme::mix(
        Color32::from_rgb(185, 185, 185),
        Color32::WHITE,
        icon_hover.max(focus_t).max(ease * 0.35),
    );
    widgets::paint_icon(
        ui.painter(),
        Pos2::new(rect.left() + 19.0, rect.center().y),
        17.0,
        Icon::Search,
        icon_color,
        false,
    );

    let icon_resp = ui.interact(icon_rect, Id::unique("nav-search-trigger"), Sense::click());
    if icon_resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    if icon_resp.clicked() {
        if open {
            ctx.memory_mut(|m| m.surrender_focus(input_id));
            result.close_requested = true;
        } else {
            result.open_requested = true;
        }
    }

    if open {
        if !focused && (request_focus || ease < 0.99) {
            ctx.memory_mut(|m| m.request_focus(input_id));
        }
        let show_keycap = query.is_empty() && total_w > 190.0;
        let trailing_w = if !query.is_empty() && total_w > 150.0 {
            42.0
        } else if show_keycap {
            52.0
        } else {
            12.0
        };
        let text_left = rect.left() + 39.0;
        let text_right = (rect.right() - trailing_w).max(text_left + 1.0);
        if text_right - text_left > 20.0 {
            // TextEdit's font box sits a few pixels beneath the widget centre;
            // bias its slot upward so glyphs line up optically with the icons.
            let text_rect = Rect::from_min_max(
                Pos2::new(text_left, rect.top() + 2.5),
                Pos2::new(text_right, rect.bottom() - 7.5),
            );
            ui.scope_builder(UiBuilder::new().max_rect(text_rect), |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let edit = egui::TextEdit::singleline(query)
                        .id(input_id)
                        .frame(
                            egui::Frame::new()
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .inner_margin(Margin::same(0)),
                        )
                        .hint_text(RichText::new("Search movies, series, titles…").color(
                            theme::mix(
                                Color32::from_rgb(154, 154, 154),
                                Color32::from_rgb(182, 182, 182),
                                focus_t,
                            ),
                        ))
                        .font(theme::body_font(15.0))
                        .text_color(Color32::WHITE)
                        .align(Align2::LEFT_CENTER)
                        .min_size(Vec2::new(0.0, 26.0))
                        .desired_width(f32::INFINITY);
                    let resp = ui.add(edit);
                    if resp.changed() {
                        result.changed = true;
                    }
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter && (resp.has_focus() || resp.lost_focus()) {
                        result.submitted = true;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        ctx.memory_mut(|m| m.surrender_focus(input_id));
                        result.close_requested = true;
                    }
                });
            });
        }
        if !query.is_empty() && total_w > 150.0 {
            let close_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 21.0, rect.center().y),
                Vec2::splat(26.0),
            );
            let close_resp =
                ui.interact(close_rect, Id::unique("nav-search-clear"), Sense::click());
            let close_hover =
                ctx.animate_bool_with_time(close_resp.id.with("h"), close_resp.hovered(), 0.12);
            ui.painter().circle_filled(
                close_rect.center(),
                11.0,
                theme::alpha(Color32::WHITE, 0.07 + 0.09 * close_hover),
            );
            widgets::paint_icon(
                ui.painter(),
                close_rect.center(),
                12.5,
                Icon::Close,
                theme::mix(
                    Color32::from_rgb(178, 178, 178),
                    Color32::WHITE,
                    close_hover,
                ),
                false,
            );
            if close_resp.clicked() {
                query.clear();
                result.changed = true;
                ctx.memory_mut(|m| m.request_focus(input_id));
            }
        } else if show_keycap {
            let key_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 24.0, rect.center().y),
                Vec2::new(28.0, 19.0),
            );
            let key_resp = ui.interact(
                key_rect.expand(4.0),
                Id::unique("nav-search-keycap"),
                Sense::click(),
            );
            let key_hover =
                ctx.animate_bool_with_time(key_resp.id.with("h"), key_resp.hovered(), 0.12);
            ui.painter().rect_filled(
                key_rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(255, 255, 255, (10.0 + 10.0 * key_hover) as u8),
            );
            ui.painter().rect_stroke(
                key_rect,
                CornerRadius::same(4),
                Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14 + 0.10 * key_hover)),
                StrokeKind::Inside,
            );
            ui.painter().text(
                key_rect.center(),
                Align2::CENTER_CENTER,
                "esc",
                theme::body_font(9.5),
                theme::mix(theme::MUTED, Color32::WHITE, key_hover),
            );
            if key_resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if key_resp.clicked() {
                ctx.memory_mut(|m| m.surrender_focus(input_id));
                result.close_requested = true;
            }
        }
        if let Some(pos) = pointer {
            // Only collapse on an outside click while the field is empty, so
            // clicking result filters, posters or the history menu during an
            // active search never wipes the query. Esc or the icon closes it.
            if ctx.input(|i| i.pointer.any_click())
                && !rect.contains(pos)
                && query.trim().is_empty()
            {
                ctx.memory_mut(|m| m.surrender_focus(input_id));
                result.close_requested = true;
            }
        }
    }
    result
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
                        torrent_hash: None,
                        torrent_file_index: None,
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
            self.view_torrent_pending(&ctx, now);
            self.view_window_chrome(&ctx, now);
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
        self.view_torrent_pending(&ctx, now);
        self.view_window_chrome(&ctx, now);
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
