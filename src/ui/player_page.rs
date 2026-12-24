//! Immersive player screen: VLC video surface, transport controls, track and
//! subtitle panels, keyboard shortcuts and slow-link overlays.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::app::{DhakaFlix, EPISODE_PAGE_SIZE, PlayerPanel, clip_text, episode_matches};
use crate::catalog::tree::format_size;
use crate::icons::{self, Icon};
use crate::net::LinkQuality;
use crate::player::EndReason;
use crate::player::tracks::Track;
use crate::theme;
use crate::widgets::{self, ButtonKind};

const CONTROLS_HEIGHT: f32 = 138.0;

impl DhakaFlix {
    pub fn ui_player(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0.0, theme::BLACK);
        let Some(now) = self.now_playing.clone() else { return };

        if self.player.is_none() || self.player_error.is_some() {
            let message = self.player_error.clone().unwrap_or_else(|| "The player is still starting. Try again in a moment.".to_owned());
            self.ui_player_error(&ctx, screen, &message);
            return;
        }

        let (state, audio_count, sub_count, sub_active) = {
            let Some(player) = self.player.as_mut() else { return };
            let aspect = {
                let current = player.state().aspect;
                if current.is_finite() && current > 0.2 { current } else { 16.0 / 9.0 }
            };
            let rect = fit_aspect(screen, aspect);
            player.paint_video(ui, rect);
            let audio_count = player.audio_tracks().count();
            let sub_count = player.subtitle_tracks().count();
            let sub_active = player.sub_visible();
            (player.state().clone(), audio_count, sub_count, sub_active)
        };

        let now_instant = Instant::now();
        if ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
            self.player_ui.controls_until = Some(now_instant + Duration::from_secs(3));
        }
        let panel_open = self.player_ui.panel.is_some();
        let mut any_key = false;

        // ---- keyboard shortcuts ---------------------------------------------------
        let mut seek_delta = 0.0_f64;
        let mut key_toggle_play = false;
        let mut volume_delta = 0.0_f64;
        let mut key_mute = false;
        let mut key_cycle_subs = false;
        let mut key_cycle_audio = false;
        let mut key_next = false;
        let mut key_fullscreen = false;
        let mut key_escape = false;
        // While the episode search field has focus, keys belong to the text box.
        if !ctx.egui_wants_keyboard_input() {
            ctx.input(|input| {
                let shift = input.modifiers.shift;
                any_key = input.events.iter().any(|event| matches!(event, egui::Event::Key { pressed: true, .. }));
                if input.key_pressed(egui::Key::Space) || input.key_pressed(egui::Key::K) {
                    key_toggle_play = true;
                }
                if input.key_pressed(egui::Key::ArrowLeft) || input.key_pressed(egui::Key::J) {
                    seek_delta -= if shift { 30.0 } else { 10.0 };
                }
                if input.key_pressed(egui::Key::ArrowRight) || input.key_pressed(egui::Key::L) {
                    seek_delta += if shift { 30.0 } else { 10.0 };
                }
                if input.key_pressed(egui::Key::ArrowUp) {
                    volume_delta += 5.0;
                }
                if input.key_pressed(egui::Key::ArrowDown) {
                    volume_delta -= 5.0;
                }
                if input.key_pressed(egui::Key::M) {
                    key_mute = true;
                }
                if input.key_pressed(egui::Key::S) {
                    key_cycle_subs = true;
                }
                if input.key_pressed(egui::Key::A) {
                    key_cycle_audio = true;
                }
                if input.key_pressed(egui::Key::N) {
                    key_next = true;
                }
                if input.key_pressed(egui::Key::F) || input.key_pressed(egui::Key::F11) {
                    key_fullscreen = true;
                }
                if input.key_pressed(egui::Key::Escape) {
                    key_escape = true;
                }
            });
        }
        // Keyboard use reveals the transport controls, just like mouse movement.
        if any_key {
            self.player_ui.controls_until = Some(now_instant + Duration::from_secs(3));
        }
        let controls_visible = self.player_ui.controls_until.is_some_and(|until| now_instant < until)
            || state.pause
            || panel_open
            || state.ended.is_some()
            || state.error.is_some()
            || !state.loaded;
        let show_controls = controls_visible || panel_open;
        if key_escape {
            if self.player_ui.panel.is_some() {
                self.player_ui.panel = None;
            } else if self.player_ui.fullscreen {
                self.toggle_fullscreen();
            } else {
                self.close_player();
                return;
            }
        }
        if key_fullscreen {
            self.toggle_fullscreen();
        }
        if key_toggle_play {
            if let Some(player) = self.player.as_mut() {
                player.toggle_pause();
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if seek_delta != 0.0 {
            if let Some(player) = self.player.as_mut() {
                player.seek_relative(seek_delta);
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if volume_delta != 0.0 {
            let target = (self.settings.volume + volume_delta).clamp(0.0, 130.0);
            self.settings.volume = target;
            self.settings_dirty = true;
            if let Some(player) = self.player.as_mut() {
                player.set_volume(target);
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if key_mute
            && let Some(player) = self.player.as_mut() {
                player.toggle_muted();
            }
        if key_cycle_audio
            && let Some(player) = self.player.as_mut() {
                player.cycle_audio();
            }
        if key_cycle_subs {
            let mut advanced = false;
            if let Some(player) = self.player.as_mut()
                && player.subtitle_tracks().next().is_some() {
                    let next = player.cycle_subtitles();
                    self.settings.subtitles_enabled = next.is_some();
                    self.settings_dirty = true;
                    advanced = true;
                }
            if advanced {
                self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
            }
        }
        if key_next
            && let Some((title_id, file_id)) = self.next_episode() {
                self.start_playback(title_id, file_id, None);
                return;
            }

        let mut close_clicked = false;
        let mut center_play = false;
        let mut retry_clicked = false;
        let mut replay_clicked = false;
        let mut next_clicked = false;

        // ---- top bar --------------------------------------------------------------
        if show_controls {
            let top_rect = egui::Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + 80.0));
            ui.painter().rect_filled(top_rect, 0.0, theme::alpha(theme::INK, 0.66));
            let inner = top_rect.shrink2(vec2(18.0, 12.0));
            let title_text = clip_text(&now.title_name, if screen.width() < 1050.0 { 42 } else { 62 });
            let sub_text = if now.episode.trim().is_empty() { now.title_name.clone() } else { format!("{}  ·  {}", now.title_name, now.episode) };
            let health = self.http.health();
            let warn = self.settings.warn_slow && health.quality.is_problem();
            ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)), |ui| {
                if widgets::icon_button(ui, Icon::ArrowLeft, 38.0, false, "Back to library (Esc)").clicked() {
                    close_clicked = true;
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.set_max_width((inner.width() - 420.0).max(180.0));
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add(egui::Label::new(RichText::new(title_text).font(theme::display_soft(20.0)).color(theme::TEXT)).truncate());
                    ui.add(egui::Label::new(RichText::new(clip_text(&sub_text, 90)).font(theme::body(12.0)).color(theme::MUTED)).truncate());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if warn {
                        let color = quality_color(health.quality);
                        widgets::status_pill(ui, Icon::Wifi, health.quality.label(), color);
                    }
                });
            });
        }

        // ---- centre states --------------------------------------------------------
        let end = state.ended.as_ref();
        let ended_eof = end.is_some_and(|info| info.reason == EndReason::Eof);
        let failed = state.error.is_some() || end.is_some_and(|info| info.reason == EndReason::Error) || self.player_error.is_some();
        let buffering = state.is_buffering() && !failed && !ended_eof;
        if buffering {
            let detail = if state.cache_buffering_state > 0 {
                format!("{}% loaded  ·  {:.1}s cached ahead", state.cache_buffering_state, state.cache_secs.max(0.0))
            } else if state.cache_secs > 0.0 {
                format!("{:.1}s cached ahead", state.cache_secs)
            } else {
                "Reading from the server…".to_owned()
            };
            let health = self.http.health();
            let slow_note = if self.settings.warn_slow && health.quality.is_problem() {
                Some(format!("{} — {}", health.quality.headline(), health.quality.advice()))
            } else {
                None
            };
            egui::Area::new(Id::unique("player_buffering"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(&ctx, |ui| {
                    let frame = Frame::new()
                        .fill(theme::alpha(theme::SURFACE, 0.92))
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(22, 16));
                    frame.show(ui, |ui| {
                        ui.set_max_width(440.0);
                        ui.horizontal(|ui| {
                            icons::dots_spinner(ui, theme::ACCENT, 28.0);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Buffering…").font(theme::display_soft(19.0)).color(theme::TEXT));
                                ui.label(RichText::new(detail).font(theme::body(12.5)).color(theme::MUTED));
                            });
                        });
                        if let Some(note) = slow_note {
                            ui.add_space(8.0);
                            ui.add(egui::Label::new(RichText::new(note).font(theme::body(12.0)).color(theme::WARN)).wrap());
                        }
                    });
                });
        } else if failed {
            let message = state
                .error
                .clone()
                .or_else(|| end.and_then(|info| info.error.clone()))
                .or_else(|| self.player_error.clone())
                .unwrap_or_else(|| "The stream could not be opened.".to_owned());
            egui::Area::new(Id::unique("player_failed"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(&ctx, |ui| {
                    let frame = Frame::new()
                        .fill(theme::alpha(theme::SURFACE, 0.95))
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::same(24));
                    frame.show(ui, |ui| {
                        ui.set_width(460.0);
                        ui.label(RichText::new("Playback failed").font(theme::display_soft(24.0)).color(theme::TEXT));
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(clip_text(&message, 180)).font(theme::body(13.0)).color(theme::MUTED)).wrap());
                        ui.add_space(8.0);
                        let advice = self.http.health().quality.advice();
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{advice} Check your BDIX connection, then try again."))
                                    .font(theme::body(12.0))
                                    .color(theme::FAINT),
                            )
                            .wrap(),
                        );
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if widgets::button_icon(ui, Some(Icon::Refresh), "Try again", ButtonKind::Primary).clicked() {
                                retry_clicked = true;
                            }
                            if widgets::button_icon(ui, Some(Icon::ArrowLeft), "Back to library", ButtonKind::Secondary).clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                });
        } else if ended_eof {
            let has_next = self.next_episode().is_some();
            let title_text = if has_next { "Episode finished" } else { "Finished" };
            let body = if has_next { format!("{} is next.", self.next_episode().and_then(|(_, id)| self.catalog.title(now.title_id).and_then(|t| t.files.iter().find(|f| f.id == id)).map(|f| { let h = self.catalog.title(now.title_id).map(|t| t.episode_heading(f)).unwrap_or_default(); if h.is_empty() { f.name.clone() } else { h } })).unwrap_or_default()) } else { format!("You reached the end of {}.", now.title_name) };
            egui::Area::new(Id::unique("player_finished"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(&ctx, |ui| {
                    let frame = Frame::new()
                        .fill(theme::alpha(theme::SURFACE, 0.95))
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::same(24));
                    frame.show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.label(RichText::new(title_text).font(theme::display_soft(24.0)).color(theme::TEXT));
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(clip_text(&body, 120)).font(theme::body(13.0)).color(theme::MUTED)).wrap());
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if has_next {
                                if widgets::button_icon(ui, Some(Icon::SkipForward), "Play next episode", ButtonKind::Primary).clicked() {
                                    next_clicked = true;
                                }
                            } else if widgets::button_icon(ui, Some(Icon::Refresh), "Replay", ButtonKind::Primary).clicked() {
                                replay_clicked = true;
                            }
                            if has_next && widgets::button_icon(ui, Some(Icon::Refresh), "Replay", ButtonKind::Secondary).clicked() {
                                replay_clicked = true;
                            }
                            if widgets::button_icon(ui, Some(Icon::ArrowLeft), "Back to library", ButtonKind::Secondary).clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                });
        } else if state.pause && state.loaded {
            egui::Area::new(Id::unique("player_paused"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(&ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        if widgets::icon_button(ui, Icon::Play, 68.0, true, "Play (Space)").clicked() {
                            center_play = true;
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new("Paused").font(theme::semi(13.0)).color(theme::alpha(theme::TEXT, 0.85)));
                    });
                });
        }

        // ---- bottom controls ------------------------------------------------------
        let mut toggle_play = false;
        let mut seek_back = false;
        let mut seek_forward = false;
        let mut next_clicked_control = false;
        let mut mute_clicked = false;
        let mut slider_volume: Option<f64> = None;
        let mut panel_clicked: Option<PlayerPanel> = None;
        let mut fullscreen_clicked = false;
        let mut seek_commit: Option<f64> = None;
        let mut dragging = false;

        if show_controls {
            let bottom_top = screen.bottom() - CONTROLS_HEIGHT;
            let bottom_rect = egui::Rect::from_min_max(pos2(screen.left(), bottom_top - 18.0), screen.max);
            ui.painter().rect_filled(bottom_rect, 0.0, theme::alpha(theme::INK, 0.82));

            let seek_rect = egui::Rect::from_min_max(
                pos2(screen.left() + 26.0, bottom_top + 4.0),
                pos2(screen.right() - 26.0, bottom_top + 28.0),
            );
            let seek_enabled = state.loaded && state.duration > 0.0 && state.ended.is_none() && state.error.is_none();
            ui.scope_builder(UiBuilder::new().max_rect(seek_rect).layout(Layout::left_to_right(Align::Center)), |ui| {
                let outcome = widgets::seek_bar(ui, ui.max_rect(), state.position, state.duration, seek_enabled);
                seek_commit = outcome.commit;
                dragging = outcome.dragging;
            });
            let time_text = if state.duration > 0.0 {
                format!("{}  /  {}", widgets::format_time(state.position), widgets::format_time(state.duration))
            } else {
                widgets::format_time(state.position)
            };
            let time_color = if dragging { theme::TEXT } else { theme::TEXT_DIM };
            let time_rect = egui::Rect::from_min_max(
                pos2(screen.left() + 28.0, bottom_top + 32.0),
                pos2(screen.left() + 320.0, bottom_top + 52.0),
            );
            ui.painter().text(
                pos2(time_rect.left(), time_rect.center().y),
                Align2::LEFT_CENTER,
                time_text,
                theme::medium(12.0),
                time_color,
            );
            if state.paused_for_cache || (self.http.health().quality == LinkQuality::Poor && state.loaded) {
                ui.painter().text(
                    pos2(screen.right() - 28.0, time_rect.center().y),
                    Align2::RIGHT_CENTER,
                    if state.paused_for_cache { "Buffering" } else { "Unstable connection" },
                    theme::semi(12.0),
                    theme::WARN,
                );
            }

            let row = egui::Rect::from_min_max(
                pos2(screen.left() + 20.0, screen.bottom() - 84.0),
                pos2(screen.right() - 20.0, screen.bottom() - 18.0),
            );
            // Split the row proportionally so the two control groups never
            // overlap on small screens or windowed playback.
            let left_width = (row.width() * 0.54).clamp(320.0, 520.0);
            let right_width = (row.width() - left_width - 8.0).clamp(260.0, 440.0);
            let left_rect = egui::Rect::from_min_max(row.min, pos2(row.left() + left_width, row.bottom()));
            let right_rect = egui::Rect::from_min_max(pos2(row.right() - right_width, row.top()), row.max);
            let has_next = self.next_episode().is_some();
            let volume_icon = if state.muted { Icon::VolumeOff } else { Icon::Volume };

            ui.scope_builder(UiBuilder::new().max_rect(left_rect).layout(Layout::left_to_right(Align::Center)), |ui| {
                if widgets::icon_button(ui, if state.pause { Icon::Play } else { Icon::Pause }, 46.0, true, if state.pause { "Play (Space)" } else { "Pause (Space)" }).clicked() {
                    toggle_play = true;
                }
                ui.add_space(4.0);
                if widgets::icon_button(ui, Icon::ChevronLeft, 36.0, false, "Back 10 seconds (← / J)").clicked() {
                    seek_back = true;
                }
                if widgets::icon_button(ui, Icon::ChevronRight, 36.0, false, "Forward 10 seconds (→ / L)").clicked() {
                    seek_forward = true;
                }
                if widgets::icon_button(ui, Icon::SkipForward, 36.0, false, if has_next { "Next episode (N)" } else { "No next episode" }).clicked() && has_next {
                    next_clicked_control = true;
                }
                ui.add_space(6.0);
                if widgets::icon_button(ui, volume_icon, 36.0, false, "Mute (M)").clicked() {
                    mute_clicked = true;
                }
                let mut volume = state.volume;
                ui.spacing_mut().slider_width = 84.0;
                let volume_current = volume;
                let slider = ui.add(egui::Slider::new(&mut volume, 0.0..=130.0).show_value(false));
                slider.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), volume_current, "Volume"));
                if slider.changed() {
                    slider_volume = Some(volume);
                }
                ui.add_space(6.0);
                let speed_label = format_speed(state.speed);
                if widgets::button(ui, &speed_label, ButtonKind::Ghost).on_hover_text("Playback speed").clicked() {
                    panel_clicked = Some(PlayerPanel::Speed);
                }
            });

            ui.scope_builder(UiBuilder::new().max_rect(right_rect).layout(Layout::right_to_left(Align::Center)), |ui| {
                if widgets::icon_button(ui, if self.player_ui.fullscreen { Icon::Minimize } else { Icon::Maximize }, 36.0, false, "Fullscreen (F)").clicked() {
                    fullscreen_clicked = true;
                }
                if now.series
                    && widgets::button_icon(ui, Some(Icon::Tv), "Episodes", ButtonKind::Soft).clicked() {
                        panel_clicked = Some(PlayerPanel::Episodes);
                    }
                let sub_label = if sub_active { format!("Subtitles · {}", sub_count.min(99)) } else if sub_count > 0 { "Subtitles off".to_owned() } else { "Subtitles".to_owned() };
                if widgets::button_icon(ui, Some(Icon::Captions), &sub_label, if sub_active { ButtonKind::Secondary } else { ButtonKind::Soft }).clicked() {
                    panel_clicked = Some(PlayerPanel::Subtitles);
                }
                let audio_label = if audio_count > 0 { format!("Audio · {audio_count}") } else { "Audio".to_owned() };
                if widgets::button_icon(ui, Some(Icon::Audio), &audio_label, ButtonKind::Soft).clicked() {
                    panel_clicked = Some(PlayerPanel::Audio);
                }
            });
        }

        // ---- apply control actions -------------------------------------------------
        if toggle_play || center_play {
            if let Some(player) = self.player.as_mut() {
                player.toggle_pause();
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if seek_back || seek_forward {
            let delta = if seek_forward { 10.0 } else { -10.0 };
            if let Some(player) = self.player.as_mut() {
                player.seek_relative(delta);
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if let Some(seconds) = seek_commit {
            if let Some(player) = self.player.as_mut() {
                player.seek_absolute(seconds);
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if let Some(volume) = slider_volume {
            self.settings.volume = volume;
            self.settings_dirty = true;
            if let Some(player) = self.player.as_mut() {
                player.set_volume(volume);
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if mute_clicked {
            if let Some(player) = self.player.as_mut() {
                player.toggle_muted();
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(3));
        }
        if fullscreen_clicked {
            self.toggle_fullscreen();
        }
        if (next_clicked_control || next_clicked)
            && let Some((title_id, file_id)) = self.next_episode() {
                self.start_playback(title_id, file_id, None);
                return;
            }
        if replay_clicked {
            self.settings.progress.remove(&now.file_id);
            self.start_playback(now.title_id, now.file_id, None);
            return;
        }
        if retry_clicked {
            self.player_error = None;
            self.start_playback(now.title_id, now.file_id, self.resume_secs(now.file_id));
            return;
        }
        if close_clicked {
            self.close_player();
            return;
        }
        if let Some(panel) = panel_clicked {
            self.player_ui.panel = if self.player_ui.panel == Some(panel) { None } else { Some(panel) };
            if self.player_ui.panel == Some(PlayerPanel::Episodes) {
                self.prepare_episodes_panel();
            }
            self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(4));
        }

        // ---- floating panel -------------------------------------------------------
        if let Some(panel) = self.player_ui.panel {
            let offset = vec2(-22.0, -(CONTROLS_HEIGHT + 28.0));
            egui::Area::new(Id::unique("player_panel"))
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, offset)
                .show(&ctx, |ui| {
                    let width = match panel {
                        PlayerPanel::Subtitles => 408.0,
                        PlayerPanel::Episodes => 470.0,
                        PlayerPanel::Audio => 372.0,
                        PlayerPanel::Speed => 300.0,
                    };
                    let frame = Frame::new()
                        .fill(theme::SURFACE)
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::same(16))
                        .shadow(egui::Shadow { offset: [0, 14], blur: 36, spread: 0, color: theme::alpha(theme::BLACK, 0.6) });
                    frame.show(ui, |ui| {
                        ui.set_width(width);
                        self.ui_player_panel(ui, panel);
                    });
                });
        }

    }

    fn ui_player_error(&mut self, ctx: &egui::Context, _screen: egui::Rect, message: &str) {
        let mut back = false;
        let mut retry = false;
        egui::Area::new(Id::unique("player_fatal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let frame = Frame::new()
                    .fill(theme::SURFACE)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(26));
                frame.show(ui, |ui| {
                    ui.set_width(540.0);
                    ui.label(RichText::new("Player could not start").font(theme::display_soft(25.0)).color(theme::TEXT));
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(clip_text(message, 600)).font(theme::body(13.0)).color(theme::MUTED)).wrap());
                    if message.to_ascii_lowercase().contains("libvlc") {
                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "DhakaFlix uses LibVLC (the VLC media engine) for playback.\n\
                                     Linux: install VLC or libvlc (for example `sudo apt install vlc`).\n\
                                     Windows: run the DhakaFlix setup installer again. It puts libvlc.dll, libvlccore.dll and the plugins folder next to dhakaflix.exe.\n\
                                     macOS: install VLC in Applications or with Homebrew (`brew install --cask vlc`).\n\
                                     Run `dhakaflix.exe --diagnostics` for the exact file and error.\n\
                                     You can also point DHAKAFLIX_VLC_LIB at a libvlc library file.",
                                )
                                .font(theme::body(12.5))
                                .color(theme::TEXT_DIM),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if widgets::button_icon(ui, Some(Icon::Refresh), "Try again", ButtonKind::Primary).clicked() {
                            retry = true;
                        }
                        if widgets::button_icon(ui, Some(Icon::ArrowLeft), "Back to library", ButtonKind::Secondary).clicked() {
                            back = true;
                        }
                    });
                });
            });
        if retry {
            self.player_error = None;
            if let Some(now) = self.now_playing.clone() {
                self.start_playback(now.title_id, now.file_id, self.resume_secs(now.file_id));
            }
        }
        if back {
            self.close_player();
        }
    }

    fn toggle_fullscreen(&mut self) {
        self.player_ui.fullscreen = !self.player_ui.fullscreen;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.player_ui.fullscreen));
    }

    fn ui_player_panel(&mut self, ui: &mut Ui, panel: PlayerPanel) {
        let header = match panel {
            PlayerPanel::Audio => "Audio",
            PlayerPanel::Subtitles => "Subtitles",
            PlayerPanel::Episodes => "Episodes",
            PlayerPanel::Speed => "Playback speed",
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(header).font(theme::display_soft(20.0)).color(theme::TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(ui, Icon::Close, 30.0, false, "Close panel").clicked() {
                    self.player_ui.panel = None;
                }
            });
        });
        ui.add_space(4.0);

        match panel {
            PlayerPanel::Audio => self.audio_panel(ui),
            PlayerPanel::Subtitles => self.subtitles_panel(ui),
            PlayerPanel::Episodes => self.episodes_panel(ui),
            PlayerPanel::Speed => self.speed_panel(ui),
        }
    }

    fn audio_panel(&mut self, ui: &mut Ui) {
        let Some(player) = self.player.as_ref() else { return };
        let tracks: Vec<Track> = player.audio_tracks().cloned().collect();
        let current = player.current_aid();
        if tracks.is_empty() {
            ui.label(RichText::new("No audio tracks are ready yet. The file may still be loading.").font(theme::body(13.0)).color(theme::MUTED));
            return;
        }
        ScrollArea::vertical().id_salt("audio_tracks_panel").max_height(360.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for track in &tracks {
                let selected = current == Some(track.id);
                let title = track.display_name();
                let secondary = track.secondary();
                if panel_row(ui, &title, &secondary, selected, false) {
                    if let Some(player) = self.player.as_mut() {
                        player.select_audio(Some(track.id));
                    }
                    self.player_ui.panel = None;
                }
            }
        });
    }

    fn subtitles_panel(&mut self, ui: &mut Ui) {
        let Some(player) = self.player.as_ref() else { return };
        let tracks: Vec<Track> = player.subtitle_tracks().cloned().collect();
        let current = player.current_sid();
        let visible = player.sub_visible();
        ScrollArea::vertical().id_salt("subs_panel_scroll").max_height(470.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let off_selected = !visible || current.is_none();
            if panel_row(ui, "Off", "Hide subtitle text for this title", off_selected, false) {
                if let Some(player) = self.player.as_mut() {
                    player.select_subtitle(None);
                }
                self.settings.subtitles_enabled = false;
                self.settings_dirty = true;
            }
            for track in &tracks {
                let selected = visible && current == Some(track.id);
                let title = track.display_name();
                let secondary = track.secondary();
                if panel_row(ui, &title, &secondary, selected, false) {
                    if let Some(player) = self.player.as_mut() {
                        player.select_subtitle(Some(track.id));
                    }
                    self.settings.subtitles_enabled = true;
                    self.settings_dirty = true;
                }
            }
            if tracks.is_empty() {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new("This file has no embedded or sidecar subtitle tracks. Subtitles cannot be downloaded inside DhakaFlix.")
                            .font(theme::body(12.5))
                            .color(theme::MUTED),
                    )
                    .wrap(),
                );
            }
            ui.add_space(10.0);
            widgets::rule(ui);
            ui.add_space(8.0);
            ui.label(RichText::new("Style").font(theme::display_soft(17.0)).color(theme::TEXT));
            ui.add_space(2.0);
            let changed = super::settings_page::subtitle_style_editor(ui, &mut self.settings.sub_style);
            if changed {
                self.settings.sub_style.clamp();
                self.settings_dirty = true;
                if let Some(player) = self.player.as_mut() {
                    player.set_sub_style(self.settings.sub_style.clone());
                }
            }
        });
    }

    fn speed_panel(&mut self, ui: &mut Ui) {
        let current = self.player.as_ref().map(|player| player.state().speed).unwrap_or(1.0);
        ui.label(RichText::new("Choose how fast the video plays.").font(theme::body(12.5)).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for speed in [0.5_f64, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
                let selected = (current - speed).abs() < 0.01;
                if widgets::chip(ui, &format_speed(speed), selected).clicked() {
                    self.settings.speed = speed;
                    self.settings_dirty = true;
                    if let Some(player) = self.player.as_mut() {
                        player.set_speed(speed);
                    }
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(format!("Current speed: {}", format_speed(current))).font(theme::body(12.0)).color(theme::FAINT));
    }

    fn prepare_episodes_panel(&mut self) {
        let Some(now) = self.now_playing.clone() else { return };
        let Some(title) = self.catalog.title(now.title_id) else { return };
        let Some(current) = title.files.iter().find(|file| file.id == now.file_id) else { return };
        let season = current.info.season;
        let index = match season.and_then(|number| title.season_of(number)) {
            Some(season) => title.season_files(season).iter().position(|file| file.id == current.id).unwrap_or(0),
            None => title.files.iter().position(|file| file.id == current.id).unwrap_or(0),
        };
        let state = &mut self.player_ui;
        state.episode_season = season;
        state.episode_query.clear();
        state.episode_page = index / EPISODE_PAGE_SIZE;
        state.episode_scroll_current = true;
    }

    fn episodes_panel(&mut self, ui: &mut Ui) {
        let Some(now) = self.now_playing.clone() else { return };
        let Some(title) = self.catalog.title(now.title_id) else { return };
        struct Row {
            id: u64,
            heading: String,
            facts: String,
            secondary: String,
            resume: Option<f64>,
            season: u16,
            episode: Option<u16>,
            file_name: String,
        }
        let mut rows: Vec<Row> = Vec::with_capacity(title.files.len());
        for file in &title.files {
            let mut heading = title.episode_heading(file);
            if heading.is_empty() {
                heading = file.name.rsplit_once('.').map_or(file.name.clone(), |(stem, _)| stem.to_owned());
            }
            rows.push(Row {
                id: file.id,
                heading,
                facts: file.info.summary(),
                secondary: format!("{}  ·  {}", format_size(file.size_bytes), clip_text(&file.name, 46)),
                resume: self.settings.progress.get(&file.id).copied().filter(|secs| *secs > 5.0),
                season: file.info.season.unwrap_or(0),
                episode: file.info.episode,
                file_name: file.name.clone(),
            });
        }
        let current_file = now.file_id;
        let current_season = title.files.iter().find(|file| file.id == current_file).and_then(|file| file.info.season);
        let multi_season = title.seasons.len() > 1;
        if multi_season {
            let valid = self.player_ui.episode_season.is_some_and(|number| title.seasons.iter().any(|season| season.number == number));
            if !valid {
                self.player_ui.episode_season = current_season.or_else(|| title.seasons.first().map(|season| season.number));
            }
        }

        // Season picker and quick search keep long seasons short to scan.
        ui.horizontal(|ui| {
            let response = widgets::search_field(ui, &mut self.player_ui.episode_query, 244.0, "Find episode number or name…");
            if response.changed() {
                self.player_ui.episode_page = 0;
                self.player_ui.episode_scroll_current = false;
            }
            if multi_season {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let selected_text = match self.player_ui.episode_season {
                        Some(number) => format!("Season {number}"),
                        None => "All seasons".to_owned(),
                    };
                    egui::ComboBox::from_id_salt("player_episodes_season")
                        .selected_text(RichText::new(selected_text).font(theme::medium(12.5)).color(theme::TEXT))
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            let mut choice = self.player_ui.episode_season;
                            ui.selectable_value(&mut choice, None, "All seasons");
                            for season in &title.seasons {
                                let label = format!("Season {}  ·  {} eps", season.number, title.season_files(season).len());
                                ui.selectable_value(&mut choice, Some(season.number), label);
                            }
                            if choice != self.player_ui.episode_season {
                                let current_index = match choice {
                                    Some(number) => title
                                        .season_of(number)
                                        .and_then(|season| title.season_files(season).iter().position(|file| file.id == current_file)),
                                    None => title.files.iter().position(|file| file.id == current_file),
                                };
                                self.player_ui.episode_season = choice;
                                self.player_ui.episode_page = current_index.map_or(0, |index| index / EPISODE_PAGE_SIZE);
                                self.player_ui.episode_scroll_current = current_index.is_some();
                            }
                        });
                });
            }
        });
        ui.add_space(4.0);

        let query = self.player_ui.episode_query.clone();
        let season_filter = if multi_season { self.player_ui.episode_season } else { None };
        let filtered: Vec<&Row> = rows
            .iter()
            .filter(|row| {
                (season_filter.is_none() || Some(row.season) == season_filter)
                    && episode_matches(&query, &row.heading, &row.file_name, row.episode)
            })
            .collect();
        if filtered.is_empty() {
            ui.add_space(10.0);
            ui.label(
                RichText::new(if query.trim().is_empty() { "There are no episodes for this selection." } else { "No episode matches this search." })
                    .font(theme::body(13.0))
                    .color(theme::MUTED),
            );
            if !query.trim().is_empty() {
                ui.add_space(6.0);
                if widgets::button(ui, "Clear search", ButtonKind::Ghost).clicked() {
                    self.player_ui.episode_query.clear();
                    self.player_ui.episode_page = 0;
                }
            }
            return;
        }

        let total = filtered.len();
        let pages = total.div_ceil(EPISODE_PAGE_SIZE).max(1);
        let page = self.player_ui.episode_page.min(pages - 1);
        self.player_ui.episode_page = page;
        let start = page * EPISODE_PAGE_SIZE;
        let end = (start + EPISODE_PAGE_SIZE).min(total);
        let slice = &filtered[start..end];
        let current_on_page = slice.iter().any(|row| row.id == current_file);
        let mut jump_to_current = false;

        if pages > 1 || !query.trim().is_empty() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Episodes {}–{} of {}", start + 1, end, total))
                        .font(theme::body(11.5))
                        .color(theme::MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !current_on_page
                        && widgets::button(ui, "Jump to playing", ButtonKind::Ghost).clicked() {
                        jump_to_current = true;
                    }
                    if pages > 1 {
                        if ui.add_enabled(page + 1 < pages, egui::Button::new("Next ›").small()).clicked() {
                            self.player_ui.episode_page = page + 1;
                            self.player_ui.episode_scroll_current = false;
                        }
                        ui.label(RichText::new(format!("{} / {}", page + 1, pages)).font(theme::body(11.5)).color(theme::FAINT));
                        if ui.add_enabled(page > 0, egui::Button::new("‹ Prev").small()).clicked() {
                            self.player_ui.episode_page = page.saturating_sub(1);
                            self.player_ui.episode_scroll_current = false;
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }

        let scroll_to_current = self.player_ui.episode_scroll_current;
        let mut chosen: Option<(u64, Option<f64>)> = None;
        ScrollArea::vertical()
            .id_salt(("episodes_panel_scroll", now.title_id))
            .max_height(400.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let mut last_season: Option<u16> = None;
                for row in slice {
                    if multi_season && season_filter.is_none() && last_season != Some(row.season) {
                        last_season = Some(row.season);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if row.season == 0 { "Earlier episodes".to_owned() } else { format!("Season {}", row.season) })
                                .font(theme::semi(12.0))
                                .color(theme::FAINT),
                        );
                    }
                    let selected = row.id == current_file;
                    if panel_row(
                        ui,
                        &row.heading,
                        &format!("{}  ·  {}", row.facts, row.secondary),
                        selected,
                        scroll_to_current && selected,
                    ) {
                        chosen = Some((row.id, row.resume));
                    }
                }
            });
        if scroll_to_current {
            self.player_ui.episode_scroll_current = false;
        }
        if jump_to_current {
            self.prepare_episodes_panel();
            return;
        }
        if let Some((file_id, start)) = chosen {
            if file_id != current_file || start.is_some() {
                self.start_playback(now.title_id, file_id, start);
            } else {
                self.player_ui.panel = None;
            }
        }
    }
}

fn panel_row(ui: &mut Ui, title: &str, secondary: &str, selected: bool, scroll_into_view: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 50.0), Sense::click());
    if scroll_into_view {
        ui.scroll_to_rect(rect, Some(Align::Center));
    }
    let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
    let rounding = CornerRadius::same(10);
    let bg = if selected {
        theme::SURFACE_3
    } else if hover > 0.01 {
        widgets::mix(theme::SURFACE_2, theme::SURFACE_3, hover)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, rounding, bg);
    }
    if selected {
        let bar = egui::Rect::from_min_size(pos2(rect.left() + 2.0, rect.center().y - 11.0), vec2(3.0, 22.0));
        ui.painter().rect_filled(bar, CornerRadius::same(2), theme::ACCENT);
    }
    let right_space = 38.0;
    let max_chars = (((rect.width() - 54.0 - right_space) / 7.2).round() as usize).max(12);
    ui.painter().text(
        pos2(rect.left() + 14.0, rect.top() + 8.0),
        Align2::LEFT_TOP,
        clip_text(title, max_chars),
        theme::semi(13.5),
        if selected { theme::TEXT } else { theme::alpha(theme::TEXT, 0.92) },
    );
    let sub_chars = (((rect.width() - 54.0 - right_space) / 6.0).round() as usize).max(14);
    ui.painter().text(
        pos2(rect.left() + 14.0, rect.top() + 28.0),
        Align2::LEFT_TOP,
        clip_text(secondary, sub_chars),
        theme::body(11.5),
        theme::MUTED,
    );
    if selected {
        let center = pos2(rect.right() - 22.0, rect.center().y);
        ui.painter().circle_filled(center, 9.0, theme::ACCENT);
        icons::paint(ui.painter(), egui::Rect::from_center_size(center, Vec2::splat(11.0)), Icon::Check, theme::ACCENT_INK);
    }
    let clicked = response.clicked();
    let _ = response.on_hover_cursor(CursorIcon::PointingHand);
    clicked
}

fn fit_aspect(container: egui::Rect, aspect: f64) -> egui::Rect {
    let aspect = aspect as f32;
    if aspect <= 0.0 || !aspect.is_finite() {
        return container;
    }
    let container_aspect = container.width() / container.height().max(1.0);
    if aspect > container_aspect {
        let height = container.width() / aspect;
        egui::Rect::from_center_size(container.center(), vec2(container.width(), height))
    } else {
        let width = container.height() * aspect;
        egui::Rect::from_center_size(container.center(), vec2(width, container.height()))
    }
}

fn format_speed(speed: f64) -> String {
    if (speed - 1.0).abs() < 0.005 {
        return "1×".to_owned();
    }
    let raw = format!("{speed:.2}");
    let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}×")
}

fn quality_color(quality: LinkQuality) -> Color32 {
    match quality {
        LinkQuality::Good => theme::GOOD,
        LinkQuality::Slow => theme::WARN,
        LinkQuality::Poor => theme::ACCENT,
        LinkQuality::Offline => theme::DANGER,
        LinkQuality::Idle => theme::MUTED,
    }
}

