use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::app::{format_speed_label, LaflixApp};
use crate::theme;
use crate::ui::widgets::{self, paint_icon, Icon};
use laflix_core::{MAX_SUBTITLE_OFFSET_MS, PLAYBACK_SPEED_PRESETS};
use laflix_player::PlaybackState;

enum PlayerAction {
    Toggle,
    Seek(f64),
    Skip(f64),
    ToggleMute,
    ToggleFullscreen,
    Close,
    Retry,
    SetSpeed(f64),
    SubtitleOffset(i32),
    SelectSubtitle(Option<usize>),
    AutoSync,
    NextEpisode,
}

struct PlayerKeys {
    space: bool,
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    mute: bool,
    fullscreen: bool,
    escape: bool,
    sub_minus: bool,
    sub_plus: bool,
    speed_down: bool,
    speed_up: bool,
    subtitles: bool,
    stats: bool,
    any: bool,
}

impl LaflixApp {
    pub(crate) fn view_player(&mut self, ui: &mut Ui, ctx: &egui::Context, now: f64, _dt: f32) {
        let screen = ctx.content_rect();
        let skip_seconds = self.settings.skip_seconds as f64;
        let skip_long = self.settings.skip_long_seconds as f64;
        let mut actions: Vec<PlayerAction> = Vec::new();
        let mut keyboard_volume: Option<f32> = None;
        let mut prefs_dirty = false;
        let mut select_subtitle_action: Option<Option<usize>> = None;
        let mut auto_sync_action = false;
        let mut next_episode_action: Option<crate::app::NextEpisode> = None;
        let mut new_speed_pref: Option<f64> = None;
        let mut new_offset_pref: Option<i32> = None;
        let mut stats_hovered = false;
        let mut stats_anchor_x = 0.0f32;

        {
            let Some(session) = self.player.as_mut() else {
                return;
            };

            // Keyboard shortcuts
            let keys = ctx.input(|i| PlayerKeys {
                space: i.key_pressed(egui::Key::Space),
                left: i.key_pressed(egui::Key::ArrowLeft),
                right: i.key_pressed(egui::Key::ArrowRight),
                up: i.key_pressed(egui::Key::ArrowUp),
                down: i.key_pressed(egui::Key::ArrowDown),
                mute: i.key_pressed(egui::Key::M),
                fullscreen: i.key_pressed(egui::Key::F),
                escape: i.key_pressed(egui::Key::Escape),
                sub_minus: i.key_pressed(egui::Key::OpenBracket),
                sub_plus: i.key_pressed(egui::Key::CloseBracket),
                speed_down: i.key_pressed(egui::Key::Comma),
                speed_up: i.key_pressed(egui::Key::Period),
                subtitles: i.key_pressed(egui::Key::C),
                stats: i.key_pressed(egui::Key::I),
                any: i
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Key { pressed: true, .. })),
            });

            // Wake controls on pointer/keyboard activity.
            let active_input = keys.any
                || ctx.input(|i| {
                    i.pointer.delta() != Vec2::ZERO || i.pointer.any_click() || i.pointer.any_down()
                });
            if active_input {
                session.last_activity = now;
            }

            let state = session.player.state().clone();
            let is_playing = state == PlaybackState::Playing;
            let is_paused = state == PlaybackState::Paused;
            let is_ended = state == PlaybackState::Ended;
            let state_error = match &state {
                PlaybackState::Error(err) => Some(err.clone()),
                _ => None,
            };
            let error_text = session.start_error.clone().or(state_error);
            let duration = session.player.duration();
            let live_position = session.player.position();
            let controls_target = error_text.is_some()
                || is_ended
                || is_paused
                || now - session.last_activity < 2.8
                || session.scrub.is_some()
                || session.speed_menu_open
                || session.subtitle_menu_open;
            let controls_alpha =
                ctx.animate_bool_with_time(Id::unique("player-controls"), controls_target, 0.25);
            if is_playing || session.auto_sync_busy {
                ctx.request_repaint_after(Duration::from_millis(33));
            }

            if keys.space {
                actions.push(PlayerAction::Toggle);
            }
            if keys.left {
                actions.push(PlayerAction::Skip(-skip_seconds));
            }
            if keys.right {
                actions.push(PlayerAction::Skip(skip_seconds));
            }
            if keys.up {
                keyboard_volume = Some((session.volume + 0.05).min(1.0));
            }
            if keys.down {
                keyboard_volume = Some((session.volume - 0.05).max(0.0));
            }
            if keys.mute {
                actions.push(PlayerAction::ToggleMute);
            }
            if keys.fullscreen {
                actions.push(PlayerAction::ToggleFullscreen);
            }
            if keys.escape {
                if session.speed_menu_open || session.subtitle_menu_open {
                    session.speed_menu_open = false;
                    session.subtitle_menu_open = false;
                } else if session.fullscreen {
                    actions.push(PlayerAction::ToggleFullscreen);
                } else {
                    actions.push(PlayerAction::Close);
                }
            }
            if keys.sub_minus {
                actions.push(PlayerAction::SubtitleOffset(-100));
            }
            if keys.sub_plus {
                actions.push(PlayerAction::SubtitleOffset(100));
            }
            if keys.speed_down {
                let current = session.speed;
                let previous = PLAYBACK_SPEED_PRESETS
                    .iter()
                    .rev()
                    .find(|preset| **preset < current - 0.001)
                    .copied()
                    .unwrap_or(laflix_core::MIN_PLAYBACK_SPEED);
                actions.push(PlayerAction::SetSpeed(previous));
            }
            if keys.speed_up {
                let current = session.speed;
                let next = PLAYBACK_SPEED_PRESETS
                    .iter()
                    .find(|preset| **preset > current + 0.001)
                    .copied()
                    .unwrap_or(laflix_core::MAX_PLAYBACK_SPEED);
                actions.push(PlayerAction::SetSpeed(next));
            }
            if keys.subtitles {
                session.subtitle_menu_open = !session.subtitle_menu_open;
                session.speed_menu_open = false;
            }
            if keys.stats {
                session.stats_until = Some(now + 5.0);
            }

            let painter = ui.painter_at(screen);
            painter.rect_filled(screen, 0.0, Color32::BLACK);

            // Video texture letterboxed in the window.
            if let Some(texture) = &session.texture {
                let tex_size = texture.resolution_vec2();
                let scale = (screen.width() / tex_size.x)
                    .min(screen.height() / tex_size.y)
                    .max(0.01);
                let draw_size = tex_size * scale;
                let rect = Rect::from_center_size(screen.center(), draw_size);
                painter.image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }

            // Clicking the video toggles playback (or closes open player menus).
            let video_hit = ui.interact(screen, Id::unique("player-video-surface"), Sense::click());
            if video_hit.clicked() && error_text.is_none() && !is_ended {
                if session.speed_menu_open || session.subtitle_menu_open {
                    session.speed_menu_open = false;
                    session.subtitle_menu_open = false;
                } else {
                    actions.push(PlayerAction::Toggle);
                }
            }

            if controls_alpha > 0.01 && error_text.is_none() && !is_ended {
                // Gradient overlays
                let top_h = 150.0;
                theme::vertical_gradient(
                    &painter,
                    Rect::from_min_size(screen.min, Vec2::new(screen.width(), top_h)),
                    theme::alpha(Color32::BLACK, 0.82 * controls_alpha),
                    theme::alpha(Color32::BLACK, 0.0),
                );
                let bottom_h = 190.0;
                theme::vertical_gradient(
                    &painter,
                    Rect::from_min_max(
                        Pos2::new(screen.left(), screen.bottom() - bottom_h),
                        screen.max,
                    ),
                    theme::alpha(Color32::BLACK, 0.0),
                    theme::alpha(Color32::BLACK, 0.9 * controls_alpha),
                );

                // Top bar
                let back_rect = Rect::from_min_size(
                    Pos2::new(screen.left() + 32.0, screen.top() + 22.0),
                    Vec2::splat(44.0),
                );
                if player_icon_button(
                    ui,
                    ctx,
                    back_rect,
                    Icon::Back,
                    28.0,
                    controls_alpha,
                    "Back (Esc)",
                ) {
                    actions.push(PlayerAction::Close);
                }
                let title = theme::truncate(&session.title, 64);
                let title_pos = Pos2::new(back_rect.right() + 16.0, back_rect.center().y);
                painter.text(
                    title_pos,
                    Align2::LEFT_CENTER,
                    title,
                    theme::body_font(17.0),
                    theme::alpha(Color32::WHITE, controls_alpha),
                );

                // Top-right quick controls: subtitles and playback speed.
                let top_right_rect = Rect::from_min_size(
                    Pos2::new(
                        screen.right() - crate::ui::WINDOW_CHROME_RESERVED - 16.0 - 300.0,
                        screen.top() + 22.0,
                    ),
                    Vec2::new(300.0, 40.0),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(top_right_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        ui.set_opacity(controls_alpha);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let cc_label = match session.subtitle_active {
                            Some(index) => format!(
                                "CC · {}",
                                session
                                    .subtitle_tracks
                                    .get(index)
                                    .map(|track| track.subtitle.language_code())
                                    .unwrap_or_else(|| "ON".into())
                            ),
                            None => "CC".to_string(),
                        };
                        let cc_clicked = if session.subtitle_menu_open {
                            widgets::light_button(ui, &cc_label, false, None)
                        } else {
                            widgets::glass_button(ui, &cc_label, false, None)
                        };
                        if cc_clicked {
                            session.subtitle_menu_open = !session.subtitle_menu_open;
                            if session.subtitle_menu_open {
                                session.speed_menu_open = false;
                            }
                        }
                        let speed_label = format_speed_label(session.speed);
                        let speed_clicked = if session.speed_menu_open {
                            widgets::light_button(ui, &speed_label, false, None)
                        } else {
                            widgets::glass_button(ui, &speed_label, false, None)
                        };
                        if speed_clicked {
                            session.speed_menu_open = !session.speed_menu_open;
                            if session.speed_menu_open {
                                session.subtitle_menu_open = false;
                            }
                        }
                    },
                );

                // Bottom control layout
                let bottom_pad = 22.0;
                let controls_y = screen.bottom() - bottom_pad - 24.0;
                let mut cursor_x = screen.left() + 36.0;
                let center_y = controls_y;

                // Skip back
                let skip_back_rect =
                    Rect::from_center_size(Pos2::new(cursor_x + 22.0, center_y), Vec2::splat(44.0));
                if player_icon_button(
                    ui,
                    ctx,
                    skip_back_rect,
                    Icon::RotateBack,
                    26.0,
                    controls_alpha,
                    &format!("Back {skip_seconds:.0}s"),
                ) {
                    actions.push(PlayerAction::Skip(-skip_seconds));
                }
                paint_skip_badge(
                    &painter,
                    skip_back_rect,
                    skip_seconds as u32,
                    controls_alpha,
                );
                cursor_x += 54.0;

                // Play / pause
                let play_rect =
                    Rect::from_center_size(Pos2::new(cursor_x + 26.0, center_y), Vec2::splat(52.0));
                let playing_now = session.player.state() == &PlaybackState::Playing;
                if player_icon_button(
                    ui,
                    ctx,
                    play_rect,
                    if playing_now { Icon::Pause } else { Icon::Play },
                    30.0,
                    controls_alpha,
                    if playing_now {
                        "Pause (Space)"
                    } else {
                        "Play (Space)"
                    },
                ) {
                    actions.push(PlayerAction::Toggle);
                }
                cursor_x += 62.0;

                // Skip forward
                let skip_fwd_rect =
                    Rect::from_center_size(Pos2::new(cursor_x + 22.0, center_y), Vec2::splat(44.0));
                if player_icon_button(
                    ui,
                    ctx,
                    skip_fwd_rect,
                    Icon::RotateForward,
                    26.0,
                    controls_alpha,
                    &format!("Forward {skip_seconds:.0}s"),
                ) {
                    actions.push(PlayerAction::Skip(skip_seconds));
                }
                paint_skip_badge(&painter, skip_fwd_rect, skip_seconds as u32, controls_alpha);
                cursor_x += 58.0;

                // Volume
                let muted = session.muted || session.volume <= 0.001;
                let vol_rect =
                    Rect::from_center_size(Pos2::new(cursor_x + 20.0, center_y), Vec2::splat(44.0));
                if player_icon_button(
                    ui,
                    ctx,
                    vol_rect,
                    if muted {
                        Icon::VolumeMute
                    } else {
                        Icon::Volume
                    },
                    26.0,
                    controls_alpha,
                    if muted { "Unmute (M)" } else { "Mute (M)" },
                ) {
                    actions.push(PlayerAction::ToggleMute);
                }
                cursor_x += 48.0;
                let vol_w = 92.0;
                // Volume slider drawn manually (white track like Netflix).
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_center_size(
                            Pos2::new(cursor_x + vol_w * 0.5, center_y),
                            Vec2::new(vol_w, 24.0),
                        ))
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.set_opacity(controls_alpha);
                        let mut volume = if muted { 0.0 } else { session.volume };
                        let before = volume;
                        let changed = player_volume_slider(ui, &mut volume, vol_w);
                        if changed && (volume - before).abs() > f32::EPSILON {
                            session.volume = volume.max(0.01);
                            session.last_volume = session.volume;
                            session.muted = volume <= 0.001;
                            session.player.set_volume(volume);
                        }
                    },
                );
                cursor_x += vol_w + 24.0;
                let vol_pct = if muted {
                    0.0
                } else {
                    (session.volume * 100.0).round()
                };
                painter.text(
                    Pos2::new(cursor_x, center_y),
                    Align2::LEFT_CENTER,
                    format!("{vol_pct:.0}%"),
                    theme::body_font(12.5),
                    theme::alpha(theme::MUTED, controls_alpha),
                );

                // Seeders & speed button: hover previews the stats window, click pins it for 5 seconds.
                let stats_rect = Rect::from_center_size(
                    Pos2::new(cursor_x + 80.0, center_y),
                    Vec2::new(102.0, 38.0),
                );
                stats_anchor_x = stats_rect.center().x;
                if ctx
                    .pointer_hover_pos()
                    .is_some_and(|pointer| stats_rect.contains(pointer))
                {
                    stats_hovered = true;
                }
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(stats_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.set_opacity(controls_alpha);
                        let active =
                            stats_hovered || session.stats_until.is_some_and(|until| now < until);
                        let clicked = if active {
                            widgets::light_button(ui, "Stats", false, None)
                        } else {
                            widgets::glass_button(ui, "Stats", false, None)
                        };
                        if clicked {
                            session.stats_until = Some(now + 5.0);
                            stats_hovered = true;
                        }
                    },
                );

                // Right side: source chip + fullscreen
                let full_rect = Rect::from_center_size(
                    Pos2::new(screen.right() - 58.0, center_y),
                    Vec2::splat(44.0),
                );
                if player_icon_button(
                    ui,
                    ctx,
                    full_rect,
                    Icon::Fullscreen,
                    24.0,
                    controls_alpha,
                    if session.fullscreen {
                        "Exit full screen (F)"
                    } else {
                        "Full screen (F)"
                    },
                ) {
                    actions.push(PlayerAction::ToggleFullscreen);
                }
                let chip_text = theme::truncate(&session.addon_name, 22);
                let chip_galley = painter.layout_no_wrap(
                    chip_text,
                    theme::body_font(12.5),
                    theme::alpha(Color32::from_rgb(207, 207, 207), controls_alpha),
                );
                let chip_rect = Rect::from_min_size(
                    Pos2::new(
                        full_rect.left() - 16.0 - (chip_galley.size().x + 20.0),
                        center_y - 14.0,
                    ),
                    Vec2::new(chip_galley.size().x + 20.0, 28.0),
                );
                painter.rect_filled(
                    chip_rect,
                    CornerRadius::same(3),
                    theme::alpha(Color32::BLACK, 0.0),
                );
                painter.rect_stroke(
                    chip_rect,
                    CornerRadius::same(3),
                    Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.22 * controls_alpha)),
                    StrokeKind::Inside,
                );
                painter.galley(
                    Pos2::new(
                        chip_rect.left() + 10.0,
                        chip_rect.center().y - chip_galley.size().y * 0.5,
                    ),
                    chip_galley,
                    theme::MUTED,
                );

                // Seek bar above controls
                let seek_left = screen.left() + 36.0;
                let seek_right = screen.right() - 36.0;
                let seek_y = controls_y - 56.0;
                let total_dur = duration.unwrap_or(0.0);
                let seek_enabled = total_dur > 0.0;
                let bar_rect = Rect::from_min_size(
                    Pos2::new(seek_left, seek_y - 2.0),
                    Vec2::new(seek_right - seek_left, 22.0),
                );
                let seek_resp = ui.interact(
                    bar_rect,
                    Id::unique("player-seekbar"),
                    if seek_enabled {
                        Sense::click_and_drag()
                    } else {
                        Sense::hover()
                    },
                );
                let seek_hovered = seek_resp.hovered() || seek_resp.dragged();
                let hover_anim =
                    ctx.animate_bool_with_time(Id::unique("player-seek-hover"), seek_hovered, 0.14);
                let mut pointer_time: Option<f64> = None;
                if seek_enabled {
                    if let Some(pos) = seek_resp.interact_pointer_pos() {
                        let t = (((pos.x - seek_left) / (seek_right - seek_left).max(1.0))
                            .clamp(0.0, 1.0)) as f64;
                        pointer_time = Some(t * total_dur);
                    }
                }
                if seek_resp.dragged() {
                    if let Some(time) = pointer_time {
                        session.scrub = Some(time);
                    }
                }
                if seek_resp.drag_stopped() || (seek_resp.clicked() && !seek_resp.dragged()) {
                    if let Some(time) = session.scrub.or(pointer_time) {
                        actions.push(PlayerAction::Seek(time));
                    }
                    session.scrub = None;
                }
                session.seek_hover = if seek_hovered { pointer_time } else { None };
                let display_now = session.scrub.unwrap_or(live_position);

                let track_h = 3.0 + 3.0 * hover_anim;
                let track = Rect::from_min_size(
                    Pos2::new(seek_left, seek_y - track_h * 0.5 + 5.0),
                    Vec2::new(seek_right - seek_left, track_h),
                );
                painter.rect_filled(
                    track,
                    CornerRadius::same(4),
                    theme::alpha(Color32::WHITE, 0.30 * controls_alpha),
                );
                let frac = if total_dur > 0.0 {
                    (display_now / total_dur).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let filled_w = track.width() * frac as f32;
                if filled_w > 0.0 {
                    painter.rect_filled(
                        Rect::from_min_size(track.min, Vec2::new(filled_w, track_h)),
                        CornerRadius::same(4),
                        theme::alpha(theme::ACCENT, controls_alpha),
                    );
                }
                if seek_enabled && hover_anim > 0.02 {
                    let thumb_pos = Pos2::new(track.left() + filled_w, track.center().y);
                    painter.circle_filled(
                        thumb_pos,
                        5.0 + 2.0 * hover_anim,
                        theme::alpha(theme::ACCENT, controls_alpha),
                    );
                    painter.circle_stroke(
                        thumb_pos,
                        5.0 + 2.0 * hover_anim,
                        Stroke::new(1.5, theme::alpha(Color32::WHITE, controls_alpha)),
                    );
                }
                // Hover / drag time bubble
                if let Some(time) = session.seek_hover.or(session.scrub) {
                    let t = if total_dur > 0.0 {
                        (time / total_dur).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let bubble_x = (seek_left + (seek_right - seek_left) * t as f32)
                        .clamp(seek_left + 34.0, seek_right - 34.0);
                    let text = theme::fmt_time(time);
                    let galley = painter.layout_no_wrap(
                        text,
                        theme::body_font(12.0),
                        theme::alpha(Color32::WHITE, controls_alpha),
                    );
                    let bubble = Rect::from_center_size(
                        Pos2::new(bubble_x, seek_y - 26.0),
                        Vec2::new(galley.size().x + 18.0, 24.0),
                    );
                    painter.rect_filled(
                        bubble,
                        CornerRadius::same(4),
                        theme::alpha(Color32::from_rgb(24, 24, 24), controls_alpha),
                    );
                    painter.rect_stroke(
                        bubble,
                        CornerRadius::same(4),
                        Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.16 * controls_alpha)),
                        StrokeKind::Inside,
                    );
                    painter.galley(
                        Pos2::new(
                            bubble.center().x - galley.size().x * 0.5,
                            bubble.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        Color32::WHITE,
                    );
                }

                // Time labels above the bar
                let current_label =
                    if duration.is_some() || session.player.state() == &PlaybackState::Playing {
                        theme::fmt_time(display_now)
                    } else {
                        "--:--".into()
                    };
                let total_label = duration
                    .map(theme::fmt_time)
                    .unwrap_or_else(|| "--:--".into());
                painter.text(
                    Pos2::new(seek_left, seek_y - 8.0),
                    Align2::LEFT_BOTTOM,
                    current_label,
                    theme::body_font(12.5),
                    theme::alpha(Color32::from_rgb(218, 218, 218), controls_alpha),
                );
                painter.text(
                    Pos2::new(seek_right, seek_y - 8.0),
                    Align2::RIGHT_BOTTOM,
                    total_label,
                    theme::body_font(12.5),
                    theme::alpha(Color32::from_rgb(218, 218, 218), controls_alpha),
                );
                let _ = skip_long;
            }

            // Popup menus (speed / subtitles) anchored below the top-right controls.
            let menu_w = 424.0;
            let menu_x = (screen.right() - 32.0 - menu_w).max(screen.left() + 16.0);
            let menu_y = screen.top() + 70.0;

            if session.speed_menu_open && error_text.is_none() && !is_ended {
                let menu_rect =
                    Rect::from_min_size(Pos2::new(menu_x, menu_y), Vec2::new(menu_w, 268.0));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(menu_rect)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_opacity(controls_alpha.max(0.2));
                        Frame::new()
                            .fill(Color32::from_rgb(22, 22, 22))
                            .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)))
                            .corner_radius(CornerRadius::same(6))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 10],
                                blur: 34,
                                spread: 0,
                                color: Color32::from_black_alpha(180),
                            })
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width(menu_w - 28.0);
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Playback speed")
                                            .font(theme::body_font(14.5))
                                            .color(Color32::WHITE),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  ·  [,] / [.]",
                                                format_speed_label(session.speed)
                                            ))
                                            .font(theme::body_font(11.5))
                                            .color(theme::MUTED),
                                        );
                                    });
                                });
                                ui.label(
                                    RichText::new("0.25× to 100× — audio pitch stays matched.")
                                        .font(theme::body_font(11.5))
                                        .color(theme::DIM),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    for preset in PLAYBACK_SPEED_PRESETS {
                                        let active = (session.speed - *preset).abs() < 0.005;
                                        if chip_button(
                                            ui,
                                            &format_speed_label(*preset),
                                            active,
                                            false,
                                        ) {
                                            actions.push(PlayerAction::SetSpeed(*preset));
                                        }
                                    }
                                });
                            });
                    },
                );
            }

            if session.subtitle_menu_open && error_text.is_none() && !is_ended {
                let menu_rect =
                    Rect::from_min_size(Pos2::new(menu_x, menu_y), Vec2::new(menu_w, 520.0));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(menu_rect)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_opacity(controls_alpha.max(0.2));
                        Frame::new()
                            .fill(Color32::from_rgb(22, 22, 22))
                            .stroke(Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)))
                            .corner_radius(CornerRadius::same(6))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 10],
                                blur: 34,
                                spread: 0,
                                color: Color32::from_black_alpha(180),
                            })
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width(menu_w - 28.0);
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Subtitles")
                                            .font(theme::body_font(14.5))
                                            .color(Color32::WHITE),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if session.subtitles_loading {
                                            widgets::spinner(ui, 14.0);
                                            ui.label(
                                                RichText::new("Searching add-ons…")
                                                    .font(theme::body_font(11.5))
                                                    .color(theme::DIM),
                                            );
                                        } else if session.subtitles_loaded {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} track{}",
                                                    session.subtitle_tracks.len(),
                                                    if session.subtitle_tracks.len() == 1 {
                                                        ""
                                                    } else {
                                                        "s"
                                                    }
                                                ))
                                                .font(theme::body_font(11.5))
                                                .color(theme::DIM),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(2.0);
                                if subtitle_menu_row(
                                    ui,
                                    "Off",
                                    "Hide subtitles for this title",
                                    session.subtitle_active.is_none(),
                                    false,
                                ) {
                                    actions.push(PlayerAction::SelectSubtitle(None));
                                }
                                if !session.subtitle_tracks.is_empty() {
                                    ScrollArea::vertical()
                                        .id_salt("player-subtitle-menu")
                                        .max_height(186.0)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            for (index, track) in
                                                session.subtitle_tracks.iter().enumerate()
                                            {
                                                let label = theme::truncate(&track.subtitle.label(), 44);
                                                let source = theme::truncate(&track.addon_name, 44);
                                                let active = session.subtitle_active == Some(index);
                                                let loading_this =
                                                    active && session.subtitle_loading_url.is_some();
                                                if subtitle_menu_row(
                                                    ui,
                                                    &label,
                                                    &source,
                                                    active,
                                                    loading_this,
                                                ) {
                                                    actions.push(PlayerAction::SelectSubtitle(Some(
                                                        index,
                                                    )));
                                                }
                                                ui.add_space(3.0);
                                            }
                                        });
                                } else if !session.subtitles_loading && session.subtitles_loaded {
                                    ui.add_space(4.0);
                                    let message = if let Some(err) = &session.subtitles_error {
                                        format!("Subtitle lookup failed: {}", theme::truncate(err, 150))
                                    } else {
                                        "No subtitle tracks found. Install OpenSubtitles v3 from Add-ons for subtitle search.".into()
                                    };
                                    ui.label(
                                        RichText::new(message)
                                            .font(theme::body_font(12.0))
                                            .color(theme::MUTED),
                                    );
                                }
                                if session.subtitle_active.is_some() {
                                    ui.add_space(8.0);
                                    let (sep, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 1.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        sep,
                                        0.0,
                                        theme::alpha(Color32::WHITE, 0.09),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Subtitle sync")
                                                .font(theme::body_font(12.5))
                                                .color(Color32::from_rgb(214, 214, 214)),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let offset = session.subtitle_offset_ms;
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:+.2}s",
                                                        offset as f64 / 1000.0
                                                    ))
                                                    .font(theme::body_font(12.0))
                                                    .color(if offset == 0 {
                                                        theme::MUTED
                                                    } else {
                                                        Color32::WHITE
                                                    }),
                                                );
                                            },
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        if chip_button(ui, "-0.5s", false, false) {
                                            actions.push(PlayerAction::SubtitleOffset(-500));
                                        }
                                        if chip_button(ui, "-0.1s", false, false) {
                                            actions.push(PlayerAction::SubtitleOffset(-100));
                                        }
                                        if chip_button(ui, "+0.1s", false, false) {
                                            actions.push(PlayerAction::SubtitleOffset(100));
                                        }
                                        if chip_button(ui, "+0.5s", false, false) {
                                            actions.push(PlayerAction::SubtitleOffset(500));
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if session.auto_sync_busy {
                                            widgets::spinner(ui, 16.0);
                                            ui.label(
                                                RichText::new("Analysing audio for speech onsets…")
                                                    .font(theme::body_font(12.0))
                                                    .color(theme::MUTED),
                                            );
                                        } else if chip_button(ui, "Auto sync", false, true) {
                                            actions.push(PlayerAction::AutoSync);
                                        } else {
                                            ui.label(
                                                RichText::new("Auto sync aligns cues to speech")
                                                    .font(theme::body_font(11.5))
                                                    .color(theme::DIM),
                                            );
                                        }
                                    });
                                }
                                if let Some(status) = &session.auto_sync_status {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(theme::truncate(status, 96))
                                            .font(theme::body_font(11.5))
                                            .color(if status.contains("could not")
                                                || status.contains("failed")
                                                || status.contains("no usable")
                                            {
                                                theme::ERROR
                                            } else {
                                                theme::MUTED
                                            }),
                                    );
                                }
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("Shortcuts: [ / ] nudge sync ±0.1s  ·  C toggles this menu")
                                        .font(theme::body_font(10.5))
                                        .color(theme::DIM),
                                );
                            });
                    },
                );
            }

            // Subtitle overlay rendered from the active cue list and sync offset.
            if error_text.is_none() && !is_ended {
                if let Some(text) = laflix_player::active_subtitle_text(
                    &session.subtitle_cues,
                    live_position,
                    session.subtitle_offset_ms,
                ) {
                    let font_size = (screen.height() * 0.034).clamp(20.0, 34.0);
                    let wrap_w = (screen.width() * 0.72).max(240.0);
                    let subtitle_painter = ui.painter_at(screen);
                    let galley = subtitle_painter.layout(
                        text,
                        theme::body_font(font_size),
                        Color32::WHITE,
                        wrap_w,
                    );
                    let lift = if controls_alpha > 0.3 { 170.0 } else { 66.0 };
                    let origin = Pos2::new(
                        screen.center().x - galley.size().x * 0.5,
                        screen.bottom() - lift - galley.size().y,
                    );
                    let bg =
                        Rect::from_min_size(origin, galley.size()).expand2(Vec2::new(12.0, 7.0));
                    subtitle_painter.rect_filled(
                        bg,
                        CornerRadius::same(4),
                        Color32::from_rgba_unmultiplied(0, 0, 0, 155),
                    );
                    subtitle_painter.galley(origin, galley, Color32::WHITE);
                }
            }

            // Seeders / speed mini-window: shown while hovering the Stats button
            // or for five seconds after tapping it.
            let stats_timer_active = session.stats_until.is_some_and(|until| now < until);
            if stats_timer_active || stats_hovered {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            if (stats_hovered || stats_timer_active)
                && error_text.is_none()
                && !is_ended
                && !session.speed_menu_open
                && !session.subtitle_menu_open
            {
                let stats_w = 292.0;
                let rate = session.player.source_rate();
                let bitrate = session.player.bitrate();
                let speed_text = if state == PlaybackState::Paused {
                    "Paused".to_string()
                } else {
                    match (bitrate, rate) {
                        (Some(bits), Some(rate)) => {
                            format!("{:.1} Mb/s · {:.2}×", bits * rate / 1_000_000.0, rate)
                        }
                        (Some(bits), None) => format!("{:.1} Mb/s", bits / 1_000_000.0),
                        (None, Some(rate)) => format!("{rate:.2}× realtime"),
                        (None, None) => "measuring…".to_string(),
                    }
                };
                let seeders_text = session
                    .seeders
                    .map(|count| format!("{count}"))
                    .unwrap_or_else(|| "Direct stream".to_string());
                let size_text = session.file_size.clone().unwrap_or_else(|| "—".to_string());
                let subtitle_text = match session.subtitle_active {
                    Some(index) => {
                        let lang = session
                            .subtitle_tracks
                            .get(index)
                            .map(|track| track.subtitle.language_code())
                            .unwrap_or_else(|| "ON".into());
                        format!(
                            "{lang}  {:+.2}s",
                            session.subtitle_offset_ms as f64 / 1000.0
                        )
                    }
                    None => "Off".to_string(),
                };
                let rows: [(&str, String); 7] = [
                    ("Source", theme::truncate(&session.addon_name, 20)),
                    ("Seeders", seeders_text),
                    ("Size", size_text),
                    ("Speed", speed_text),
                    ("Video", "1280×720 · 30 fps".into()),
                    (
                        "Position",
                        format!(
                            "{} / {}",
                            theme::fmt_time(live_position),
                            duration
                                .map(theme::fmt_time)
                                .unwrap_or_else(|| "--:--".into())
                        ),
                    ),
                    ("Subtitle", subtitle_text),
                ];
                let row_h = 18.0;
                let stats_h = 36.0 + rows.len() as f32 * row_h + 10.0;
                let anchor = if stats_anchor_x > 0.0 {
                    stats_anchor_x
                } else {
                    screen.center().x
                };
                let stats_x = (anchor - stats_w * 0.5).clamp(
                    screen.left() + 16.0,
                    (screen.right() - 32.0 - stats_w).max(screen.left() + 16.0),
                );
                let stats_y = (screen.bottom() - 150.0 - stats_h).max(screen.top() + 84.0);
                let rect =
                    Rect::from_min_size(Pos2::new(stats_x, stats_y), Vec2::new(stats_w, stats_h));
                let stats_painter = ui.painter_at(screen);
                stats_painter.rect_filled(
                    rect,
                    CornerRadius::same(6),
                    Color32::from_rgba_unmultiplied(12, 12, 12, 205),
                );
                stats_painter.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.14)),
                    StrokeKind::Inside,
                );
                stats_painter.circle_filled(
                    Pos2::new(rect.left() + 16.0, rect.top() + 19.0),
                    3.0,
                    theme::ACCENT,
                );
                stats_painter.text(
                    Pos2::new(rect.left() + 26.0, rect.top() + 19.0),
                    Align2::LEFT_CENTER,
                    "STREAM STATS",
                    theme::body_font(10.5),
                    Color32::from_rgb(200, 200, 200),
                );
                for (index, (label, value)) in rows.iter().enumerate() {
                    let y = rect.top() + 38.0 + index as f32 * row_h + row_h * 0.5;
                    stats_painter.text(
                        Pos2::new(rect.left() + 14.0, y),
                        Align2::LEFT_CENTER,
                        *label,
                        theme::body_font(11.5),
                        theme::DIM,
                    );
                    stats_painter.text(
                        Pos2::new(rect.right() - 14.0, y),
                        Align2::RIGHT_CENTER,
                        value.as_str(),
                        theme::body_font(11.5),
                        Color32::from_rgb(236, 236, 236),
                    );
                }
            }

            // Buffering / preparing overlay
            if error_text.is_none() && !is_ended && !session.ever_played {
                let _ = &video_hit;
                // Draw on top of everything with a dim scrim.
                let p = ui.painter_at(screen);
                p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 70));
                theme::paint_spinner(
                    &p,
                    Pos2::new(screen.center().x, screen.center().y - 8.0),
                    26.0,
                    now,
                    Color32::WHITE,
                );
                p.text(
                    Pos2::new(screen.center().x, screen.center().y + 38.0),
                    Align2::CENTER_CENTER,
                    "Preparing stream…",
                    theme::body_font(14.0),
                    Color32::from_rgb(229, 229, 229),
                );
                ctx.request_repaint();
            }

            // Error overlay
            if let Some(err) = &error_text {
                painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 200));
                let card_w = 560.0_f32.min(screen.width() - 80.0);
                let galley = painter.layout(
                    theme::truncate(err, 360),
                    theme::body_font(15.0),
                    Color32::from_rgb(208, 208, 208),
                    card_w - 64.0,
                );
                let card_h = 48.0 + 42.0 + galley.size().y + 28.0 + 46.0;
                let card = Rect::from_center_size(screen.center(), Vec2::new(card_w, card_h));
                painter.text(
                    Pos2::new(card.center().x, card.top() + 44.0),
                    Align2::CENTER_CENTER,
                    "Playback error",
                    theme::heading_font(30.0),
                    Color32::WHITE,
                );
                painter.galley(
                    Pos2::new(card.left() + 32.0, card.top() + 84.0),
                    galley.clone(),
                    theme::MUTED,
                );
                let btn_rect = Rect::from_min_size(
                    Pos2::new(
                        card.center().x - 150.0,
                        card.top() + 84.0 + galley.size().y + 24.0,
                    ),
                    Vec2::new(300.0, 46.0),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(btn_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if widgets::light_button(ui, "Retry", false, Some(Icon::RotateForward)) {
                            actions.push(PlayerAction::Retry);
                        }
                        if widgets::glass_button(ui, "Back", false, None) {
                            actions.push(PlayerAction::Close);
                        }
                    },
                );
            }

            // Ended overlay
            if is_ended && error_text.is_none() {
                painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 195));
                let has_next = session.next_episode.is_some();
                let card_w = if has_next { 620.0 } else { 540.0 };
                let card_h = if has_next { 282.0 } else { 210.0 };
                let card = Rect::from_center_size(screen.center(), Vec2::new(card_w, card_h));
                painter.text(
                    Pos2::new(card.center().x, card.top() + 44.0),
                    Align2::CENTER_CENTER,
                    "You've finished this one",
                    theme::heading_font(28.0),
                    Color32::WHITE,
                );
                if let Some(next) = &session.next_episode {
                    painter.text(
                        Pos2::new(card.center().x, card.top() + 92.0),
                        Align2::CENTER_CENTER,
                        format!(
                            "Up next · {} · {}",
                            next.label,
                            theme::truncate(&next.title, 46)
                        ),
                        theme::body_font(14.5),
                        Color32::from_rgb(210, 210, 210),
                    );
                    if session.auto_next_loading {
                        theme::paint_spinner(
                            &painter,
                            Pos2::new(card.center().x - 86.0, card.top() + 128.0),
                            10.0,
                            now,
                            Color32::WHITE,
                        );
                        painter.text(
                            Pos2::new(card.center().x - 66.0, card.top() + 128.0),
                            Align2::LEFT_CENTER,
                            "Loading the next episode…",
                            theme::body_font(13.5),
                            theme::MUTED,
                        );
                    } else if let Some(due) = session.auto_next_at {
                        let remaining = ((due - now).max(0.0)).ceil() as i64;
                        painter.text(
                            Pos2::new(card.center().x, card.top() + 128.0),
                            Align2::CENTER_CENTER,
                            format!("Next episode starts in {remaining}s"),
                            theme::body_font(13.5),
                            theme::MUTED,
                        );
                    }
                }
                let buttons_y = card.top() + card_h - 78.0;
                let btn_rect = Rect::from_min_size(
                    Pos2::new(card.left() + 34.0, buttons_y),
                    Vec2::new(card.width() - 68.0, 54.0),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(btn_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if has_next
                            && !session.auto_next_loading
                            && widgets::light_button(ui, "Next episode", true, Some(Icon::Play))
                        {
                            actions.push(PlayerAction::NextEpisode);
                        }
                        if widgets::light_button(ui, "Replay", true, Some(Icon::RotateBack)) {
                            actions.push(PlayerAction::Seek(0.0));
                        }
                        if widgets::glass_button(ui, "Back to browse", true, None) {
                            actions.push(PlayerAction::Close);
                        }
                    },
                );
            }

            if let Some(volume) = keyboard_volume {
                session.volume = volume.clamp(0.01, 1.0);
                if volume > 0.001 {
                    session.muted = false;
                    session.last_volume = session.volume;
                }
                session
                    .player
                    .set_volume(if session.muted { 0.0 } else { session.volume });
            }

            // Apply queued actions after the immutable drawing borrows end.
            for action in actions {
                match action {
                    PlayerAction::Toggle => {
                        let pos = session.player.position();
                        if session.player.state() == &PlaybackState::Ended {
                            session.auto_next_at = None;
                            session.auto_next_loading = false;
                            let _ = session.player.seek(0.0);
                        } else {
                            let _ = session.player.toggle_pause();
                            session.last_activity = now;
                            let _ = pos;
                        }
                    }
                    PlayerAction::Seek(target) => {
                        session.auto_next_at = None;
                        session.auto_next_loading = false;
                        let _ = session.player.seek(target);
                        session.scrub = None;
                        session.last_activity = now;
                    }
                    PlayerAction::Skip(delta) => {
                        session.auto_next_at = None;
                        session.auto_next_loading = false;
                        let pos = (session.player.position() + delta).max(0.0);
                        let target = match duration {
                            Some(d) if d > 0.0 => pos.min(d - 0.25).max(0.0),
                            _ => pos,
                        };
                        let _ = session.player.seek(target);
                        session.last_activity = now;
                    }
                    PlayerAction::ToggleMute => {
                        if session.muted {
                            session.muted = false;
                            session.volume = session.last_volume.max(0.05);
                        } else {
                            session.last_volume = session.volume.max(0.05);
                            session.muted = true;
                        }
                        session
                            .player
                            .set_volume(if session.muted { 0.0 } else { session.volume });
                    }
                    PlayerAction::ToggleFullscreen => {
                        session.fullscreen = !session.fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                            session.fullscreen,
                        ));
                    }
                    PlayerAction::Close => {
                        self.close_player(ctx);
                        break;
                    }
                    PlayerAction::Retry => {
                        let pos = session.player.position();
                        let volume = if session.muted { 0.0 } else { session.volume };
                        match session.player.start(pos, volume) {
                            Ok(()) => session.start_error = None,
                            Err(err) => session.start_error = Some(err.to_string()),
                        }
                        session.last_activity = now;
                    }
                    PlayerAction::SetSpeed(target) => {
                        match session.player.set_speed(target) {
                            Ok(()) => {
                                session.speed = session.player.speed();
                                new_speed_pref = Some(session.speed);
                                prefs_dirty = true;
                                session.speed_menu_open = false;
                            }
                            Err(err) => {
                                session.start_error = Some(err.to_string());
                            }
                        }
                        session.last_activity = now;
                    }
                    PlayerAction::SubtitleOffset(delta) => {
                        let next = (session.subtitle_offset_ms + delta)
                            .clamp(-MAX_SUBTITLE_OFFSET_MS, MAX_SUBTITLE_OFFSET_MS);
                        session.subtitle_offset_ms = next;
                        session.auto_sync_status = None;
                        new_offset_pref = Some(next);
                        prefs_dirty = true;
                        session.last_activity = now;
                    }
                    PlayerAction::SelectSubtitle(index) => {
                        select_subtitle_action = Some(index);
                        session.last_activity = now;
                    }
                    PlayerAction::AutoSync => {
                        auto_sync_action = true;
                        session.last_activity = now;
                    }
                    PlayerAction::NextEpisode => {
                        next_episode_action = session.next_episode.clone();
                        session.auto_next_at = None;
                        session.last_activity = now;
                    }
                }
            }
        }

        if prefs_dirty {
            if let Some(speed) = new_speed_pref {
                self.prefs.playback_speed = laflix_core::clamp_playback_speed(speed);
            }
            if let Some(offset) = new_offset_pref {
                self.prefs.subtitle_offset_ms = offset;
            }
            self.persist_config();
        }
        if self.player.is_none() {
            return;
        }
        if let Some(index) = select_subtitle_action {
            self.select_subtitle(ctx, index);
        }
        if auto_sync_action {
            self.run_auto_sync_for_player(ctx);
        }
        if let Some(next) = next_episode_action {
            self.request_next_episode(ctx, next);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn player_icon_button(
    ui: &mut Ui,
    ctx: &egui::Context,
    rect: Rect,
    icon: Icon,
    icon_size: f32,
    alpha: f32,
    tooltip: &str,
) -> bool {
    let response = ui
        .interact(
            rect,
            Id::unique(("player-btn", rect.left() as i32, rect.top() as i32)),
            Sense::click(),
        )
        .on_hover_text(tooltip);
    let hover = ctx.animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() && alpha > 0.5,
        0.14,
    );
    let painter = ui.painter();
    if hover > 0.01 {
        painter.circle_filled(
            rect.center(),
            rect.width() * 0.5,
            theme::alpha(Color32::WHITE, 0.14 * hover * alpha),
        );
    }
    paint_icon(
        painter,
        rect.center(),
        icon_size,
        icon,
        theme::alpha(Color32::WHITE, (0.85 + 0.15 * hover) * alpha),
        true,
    );
    if response.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn paint_skip_badge(painter: &egui::Painter, rect: Rect, seconds: u32, alpha: f32) {
    let text = seconds.to_string();
    let pos = Pos2::new(rect.center().x + 7.0, rect.center().y + 10.0);
    let galley = painter.layout_no_wrap(
        text,
        theme::body_font(9.0),
        theme::alpha(Color32::WHITE, alpha),
    );
    let badge = Rect::from_center_size(
        Pos2::new(pos.x, pos.y),
        Vec2::new(galley.size().x + 6.0, 12.0),
    );
    painter.rect_filled(
        badge,
        CornerRadius::same(3),
        theme::alpha(Color32::from_rgb(0, 0, 0), 0.72 * alpha),
    );
    painter.galley(
        Pos2::new(
            badge.center().x - galley.size().x * 0.5,
            badge.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::WHITE,
    );
}

fn chip_button(ui: &mut Ui, label: &str, active: bool, accent: bool) -> bool {
    let font = theme::body_font(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new((galley.size().x + 22.0).max(44.0), 30.0),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("chip"), response.hovered(), 0.12);
    let (bg, fg) = if accent {
        (
            theme::mix(theme::ACCENT, theme::ACCENT_HOVER, hover),
            Color32::WHITE,
        )
    } else if active {
        (
            theme::mix(Color32::WHITE, Color32::from_rgb(222, 222, 222), hover),
            Color32::BLACK,
        )
    } else {
        (
            theme::mix(
                Color32::from_rgba_unmultiplied(40, 40, 40, 235),
                Color32::from_rgba_unmultiplied(58, 58, 58, 245),
                hover,
            ),
            Color32::WHITE,
        )
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    if !active && !accent {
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

fn subtitle_menu_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    active: bool,
    loading: bool,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("subrow"), response.hovered(), 0.12);
    let painter = ui.painter();
    let bg = if active {
        Color32::from_rgba_unmultiplied(255, 255, 255, 26)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, (hover * 14.0) as u8)
    };
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    if active {
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            0.0,
            theme::ACCENT,
        );
    }
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 15.0),
        Align2::LEFT_CENTER,
        theme::truncate(title, 54),
        theme::body_font(13.0),
        Color32::WHITE,
    );
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 32.0),
        Align2::LEFT_CENTER,
        theme::truncate(subtitle, 64),
        theme::body_font(10.5),
        theme::MUTED,
    );
    let right_center = Pos2::new(rect.right() - 20.0, rect.center().y);
    if loading {
        theme::paint_spinner(
            painter,
            right_center,
            8.0,
            ui.input(|i| i.time),
            Color32::WHITE,
        );
    } else if active {
        paint_icon(
            painter,
            right_center,
            16.0,
            Icon::Check,
            Color32::WHITE,
            true,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn player_volume_slider(ui: &mut Ui, value: &mut f32, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click_and_drag());
    let mut changed = false;
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            let new_value = t;
            if (new_value - *value).abs() > f32::EPSILON {
                *value = new_value;
                changed = true;
            }
        }
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || response.dragged(),
        0.14,
    );
    let t = value.clamp(0.0, 1.0);
    let track_h = 3.0 + 2.0 * hover;
    let track = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - track_h * 0.5),
        Vec2::new(rect.width(), track_h),
    );
    let painter = ui.painter();
    painter.rect_filled(
        track,
        CornerRadius::same(3),
        theme::alpha(Color32::WHITE, 0.3),
    );
    if t > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(track.min, Vec2::new(track.width() * t, track_h)),
            CornerRadius::same(3),
            Color32::WHITE,
        );
        painter.circle_filled(
            Pos2::new(track.left() + track.width() * t, rect.center().y),
            4.0 + 2.0 * hover,
            Color32::WHITE,
        );
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    changed
}
