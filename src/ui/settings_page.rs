//! Preferences: server, playback, subtitles, network warnings and about.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

use crate::app::{DONATE_URL, DhakaFlix, REPO_URL, brand_tile, clip_text};
use crate::covers::CoverService;
use crate::icons::Icon;
use crate::player::tracks::{AudioDevice, SubtitleColor, SubtitleFont, SubtitleStyle};
use crate::theme;
use crate::widgets::{self, ButtonKind};

const LANGUAGES: &[&str] = &[
    "English", "Bengali", "Hindi", "Korean", "Japanese", "Chinese", "Tamil", "Telugu", "Malayalam", "Kannada", "French",
    "Spanish", "German", "Arabic", "Urdu", "Russian", "Turkish",
];

impl DhakaFlix {
    pub fn ui_settings(&mut self, ui: &mut Ui) {
        if !self.audio_devices_refreshed {
            self.refresh_audio_devices();
        }
        let stats = self.catalog.stats();
        let build_secs = self.catalog.build_time.as_secs_f32();
        self.refresh_cover_cache_bytes(false);
        let loaded_covers = self.covers.loaded_textures();
        let cache_bytes = self.cover_cache_bytes;
        let cache_limit = CoverService::disk_cache_limit();
        let scan_summary = self.scan_summary.clone();
        let hardware_before = self.settings.hardware_decode;
        let cache_before = self.settings.video_cache_mb;
        let decoder_line = self.player.as_ref().map(|player| {
            let state = player.state();
            if state.loaded {
                let hwdec = if state.hwdec_current.is_empty() { "no" } else { state.hwdec_current.as_str() };
                let codec = if state.video_codec.is_empty() { "unknown" } else { state.video_codec.as_str() };
                format!("Active decoder: {hwdec}  ·  video codec: {codec}  ·  lost frames: {}", state.frame_drop_count)
            } else {
                "No stream is open. The active decoder appears during playback.".to_owned()
            }
        }).unwrap_or_else(|| "No stream is open. The active decoder appears during playback.".to_owned());
        let server_count = self.catalog.mirrors.len();
        let server_names: Vec<String> = self.catalog.mirrors.iter().map(|mirror| format!("Flix {}", mirror.ip)).collect();
        let discovering = self.discovery.is_some();
        let scanning = self.scan.is_some();
        let log_path = crate::logging::log_path();
        let mut find_servers = false;
        let mut refresh = false;
        let mut rebuild = false;
        let mut clear_scans = false;
        let mut clear_cache = false;
        let mut audio_changed = false;
        let mut style_changed = false;
        let mut dirty = false;

        ScrollArea::vertical().id_salt("settings_page").auto_shrink([false, false]).show(ui, |ui| {
            self.connection_banner(ui);
            ui.label(RichText::new("Settings").font(theme::display(32.0)).color(theme::TEXT));
            ui.label(
                RichText::new("Changes are saved automatically to your user data folder.")
                    .font(theme::body(13.0))
                    .color(theme::MUTED),
            );
            ui.add_space(16.0);

            // ---- library & cache --------------------------------------------------
            card(
                ui,
                "Library & cache",
                &format!("DhakaFlix uses every available server on 172.16.50.N ({server_count} known). Each category is routed to its own server automatically."),
                |ui| {
                ui.label(
                    RichText::new(format!(
                        "Library: {} titles  ·  {} films  ·  {} series  ·  {} episodes  ·  loaded in {:.2}s",
                        stats.titles, stats.movies, stats.series, stats.episodes, build_secs
                    ))
                    .font(theme::body(12.5))
                    .color(theme::MUTED),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Servers: {}", server_names.join("  ·  ")))
                            .font(theme::body(12.5))
                            .color(theme::MUTED),
                    )
                    .wrap(),
                );
                ui.label(
                    RichText::new(format!(
                        "Cover cache: {} images in memory  ·  {:.1} of {:.0} MB on disk  ·  {scan_summary}",
                        loaded_covers,
                        cache_bytes as f64 / (1024.0 * 1024.0),
                        cache_limit as f64 / (1024.0 * 1024.0)
                    ))
                    .font(theme::body(12.5))
                    .color(theme::MUTED),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!scanning, WidgetButton::new(Icon::Refresh, if scanning { "Refreshing…" } else { "Refresh from servers" })).clicked() {
                        refresh = true;
                    }
                    if ui.add_enabled(!discovering, WidgetButton::new(Icon::Search, if discovering { "Finding servers…" } else { "Find servers" })).clicked() {
                        find_servers = true;
                    }
                    if ui.add_enabled(!scanning, WidgetButton::new(Icon::Refresh, "Rebuild catalog")).clicked() {
                        rebuild = true;
                    }
                    if widgets::button_icon(ui, Some(Icon::Trash), "Clear cover cache", ButtonKind::Ghost).clicked() {
                        clear_cache = true;
                    }
                    if ui.add_enabled(!scanning, WidgetButton::new(Icon::Trash, "Delete saved scans")).clicked() {
                        clear_scans = true;
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Find servers probes 172.16.50.1–254 for DhakaFlix servers. Refresh crawls every known server and saves fresh scans. Rebuild catalog uses the bundled tree plus saved scans. Delete saved scans resets the library to the bundled tree.")
                        .font(theme::body(12.0))
                        .color(theme::FAINT),
                );
            });
            ui.add_space(14.0);

            // ---- playback ---------------------------------------------------------
            card(ui, "Playback", "Defaults applied whenever a file opens.", |ui| {
                dirty |= switch_row(ui, "Auto-play next episode", "When an episode ends, start the next one in the series.", &mut self.settings.auto_next);
                dirty |= switch_row(ui, "Remember where I stopped", "Resume films and episodes from the last position.", &mut self.settings.remember_position);
                dirty |= switch_row(ui, "Hardware decoding", "Let VLC use the GPU video decoder when the driver supports it.", &mut self.settings.hardware_decode);
                ui.label(RichText::new(decoder_line).font(theme::body(12.0)).color(theme::FAINT));
                ui.add_space(8.0);
                dirty |= slider_row(ui, "Video cache", &mut self.settings.video_cache_mb, 16..=256, "MB");
                ui.label(
                    RichText::new("Larger values buffer more of the stream in memory before playback starts. 48 MB is a safe default for BDIX links.")
                        .font(theme::body(12.0))
                        .color(theme::FAINT),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Audio output").font(theme::medium(13.0)).color(theme::MUTED));
                    audio_changed |= audio_device_combo(ui, &self.audio_devices, &mut self.settings.audio_device);
                });
                ui.label(
                    RichText::new(if self.audio_devices.is_empty() {
                        "System default is used. More outputs appear when VLC finds audio outputs."
                    } else {
                        "System default follows the current playback device. Pick a device to force one, for example earphones or HDMI."
                    })
                    .font(theme::body(12.0))
                    .color(theme::FAINT),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Preferred audio").font(theme::medium(13.0)).color(theme::MUTED));
                    dirty |= language_combo(ui, "preferred_audio", &mut self.settings.audio_language);
                    ui.add_space(14.0);
                    ui.label(RichText::new("Preferred subtitles").font(theme::medium(13.0)).color(theme::MUTED));
                    dirty |= language_combo(ui, "preferred_subs", &mut self.settings.subtitle_language);
                });
                ui.label(
                    RichText::new("Automatic uses the container's default track. Preferences apply when a track in that language exists.")
                        .font(theme::body(12.0))
                        .color(theme::FAINT),
                );
            });
            ui.add_space(14.0);

            // ---- subtitles --------------------------------------------------------
            card(ui, "Subtitles", "Look and timing for text subtitles. Styled image subtitles (PGS, VobSub) keep their own look.", |ui| {
                dirty |= switch_row(ui, "Show subtitles by default", "Turn off to start every title without subtitles.", &mut self.settings.subtitles_enabled);
                ui.add_space(8.0);
                style_changed = subtitle_style_editor(ui, &mut self.settings.sub_style);
            });
            ui.add_space(14.0);

            // ---- network ----------------------------------------------------------
            card(ui, "Slow connection warnings", "DhakaFlix watches request latency and failures to the BDIX servers.", |ui| {
                dirty |= switch_row(ui, "Warn me on slow or poor links", "Show a banner when requests slow down or the server becomes unreachable.", &mut self.settings.warn_slow);
                let health = self.http.health();
                let health_line = if health.sample_count == 0 {
                    "No requests measured yet this session.".to_owned()
                } else {
                    format!(
                        "Recent requests: {} average, {} last, {}% successful  ·  {} in a row failed",
                        format_latency(health.avg_ms),
                        format_latency(health.last_ms),
                        health.success_pct,
                        health.consecutive_failures
                    )
                };
                ui.label(RichText::new(health_line).font(theme::body(12.5)).color(theme::TEXT_DIM));
                ui.label(
                    RichText::new("Playback also pauses for buffering automatically; warnings never block a stream.")
                        .font(theme::body(12.0))
                        .color(theme::FAINT),
                );
            });
            ui.add_space(14.0);

            // ---- credits ----------------------------------------------------------
            card(ui, "Credits", "DhakaFlix is free and open source, made by nexverse404.", |ui| {
                ui.horizontal(|ui| {
                    brand_tile(ui, 40.0);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("DhakaFlix").font(theme::semi(15.0)).color(theme::TEXT));
                        ui.label(
                            RichText::new(format!("Version {} · Made by nexverse404", env!("CARGO_PKG_VERSION")))
                                .font(theme::body(12.5))
                                .color(theme::MUTED),
                        );
                    });
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Playback by VLC (LibVLC). Interface by egui and eframe. Fonts: Bricolage Grotesque and Manrope under the SIL Open Font License. DhakaFlix is licensed under GPL-3.0-or-later.")
                        .font(theme::body(12.5))
                        .color(theme::MUTED),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if widgets::button_icon(ui, Some(Icon::Info), "GitHub repository", ButtonKind::Secondary).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
                    }
                    if widgets::button(ui, "Support DhakaFlix", ButtonKind::Secondary).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(DONATE_URL));
                    }
                    if widgets::button(ui, "Copy GitHub link", ButtonKind::Ghost).clicked() {
                        ui.ctx().copy_text(REPO_URL.to_owned());
                    }
                });
                ui.label(RichText::new(REPO_URL).font(theme::body(12.0)).color(theme::FAINT));
            });
            ui.add_space(14.0);

            // ---- about ------------------------------------------------------------
            card(ui, "About DhakaFlix", "", |ui| {
                ui.label(
                    RichText::new("A native desktop client for the DhakaFlix BDIX library, written in Rust with egui.")
                        .font(theme::body(13.0))
                        .color(theme::TEXT_DIM),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Playback uses LibVLC (the VLC engine with its FFmpeg decoders and freetype). The player supports H.264, H.265/HEVC, MPEG-4, AV1, VP9, MKV, MP4, AVI and other common containers, with multiple audio and subtitle tracks.")
                        .font(theme::body(12.5))
                        .color(theme::MUTED),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("License: GNU General Public License v3.0 or later (GPL-3.0-or-later). This program comes with no warranty.")
                        .font(theme::body(12.5))
                        .color(theme::MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Data folder").font(theme::medium(12.5)).color(theme::FAINT));
                    ui.label(
                        RichText::new(clip_text(&self.data_dir.display().to_string(), 56))
                            .font(theme::body(12.0))
                            .color(theme::TEXT_DIM),
                    );
                    if widgets::button(ui, "Copy path", ButtonKind::Ghost).clicked() {
                        ui.ctx().copy_text(self.data_dir.display().to_string());
                    }
                });
                if let Some(log_path) = log_path {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Diagnostics log").font(theme::medium(12.5)).color(theme::FAINT));
                        ui.label(
                            RichText::new(clip_text(&log_path.display().to_string(), 56))
                                .font(theme::body(12.0))
                                .color(theme::TEXT_DIM),
                        );
                    });
                }
            });
            ui.add_space(24.0);
        });

        if dirty || style_changed || audio_changed {
            self.settings_dirty = true;
        }
        if self.settings.hardware_decode != hardware_before {
            self.apply_hardware_decode_change();
        }
        if self.settings.video_cache_mb != cache_before {
            self.apply_video_cache_change();
        }
        if style_changed {
            self.settings.sub_style.clamp();
            if let Some(player) = self.player.as_mut() {
                player.set_sub_style(self.settings.sub_style.clone());
            }
        }
        if audio_changed {
            self.settings.sanitize();
            if let Some(player) = self.player.as_mut() {
                player.set_audio_device(&self.settings.audio_device);
            }
        }
        if clear_cache {
            let cache_dir = self.data_dir.join("covers");
            self.covers.clear_cache(&cache_dir);
            self.refresh_cover_cache_bytes(true);
            self.set_toast("Cover cache cleared", false);
        }
        if find_servers {
            self.start_server_discovery();
        }
        if refresh {
            self.start_scan();
        }
        if clear_scans {
            self.rebuild_library(true);
        } else if rebuild {
            self.rebuild_library(false);
        }
    }
}

fn audio_device_combo(ui: &mut Ui, devices: &[AudioDevice], value: &mut String) -> bool {
    let mut changed = false;
    let selected = if value.trim().is_empty() {
        "System default".to_owned()
    } else {
        devices
            .iter()
            .find(|device| device.name == value.as_str())
            .map(|device| clip_text(&device.description, 44))
            .unwrap_or_else(|| clip_text(value, 44))
    };
    egui::ComboBox::from_id_salt("audio_output_device")
        .width(300.0)
        .selected_text(RichText::new(selected).font(theme::medium(13.0)).color(theme::TEXT))
        .show_ui(ui, |ui| {
            if ui.selectable_value(value, String::new(), "System default").changed() {
                changed = true;
            }
            for device in devices {
                if ui.selectable_value(value, device.name.clone(), &device.description).changed() {
                    changed = true;
                }
            }
        });
    changed
}

struct WidgetButton<'a> {
    icon: Icon,
    label: &'a str,
}

impl<'a> WidgetButton<'a> {
    fn new(icon: Icon, label: &'a str) -> Self {
        Self { icon, label }
    }
}

impl egui::Widget for WidgetButton<'_> {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        widgets::button_icon(ui, Some(self.icon), self.label, ButtonKind::Secondary)
    }
}

fn card(ui: &mut Ui, title: &str, subtitle: &str, add: impl FnOnce(&mut Ui)) {
    let frame = Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(20));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(theme::display_soft(21.0)).color(theme::TEXT));
        if !subtitle.is_empty() {
            ui.label(RichText::new(subtitle).font(theme::body(12.5)).color(theme::MUTED));
        }
        ui.add_space(12.0);
        add(ui);
    });
}

fn switch_row(ui: &mut Ui, title: &str, description: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let text_width = (ui.available_width() - 64.0).max(140.0);
        ui.allocate_ui_with_layout(vec2(text_width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_width);
            ui.label(RichText::new(title).font(theme::semi(14.0)).color(theme::TEXT));
            ui.add(egui::Label::new(RichText::new(description).font(theme::body(12.0)).color(theme::MUTED)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::switch(ui, title, value).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(4.0);
    changed
}

fn language_combo(ui: &mut Ui, salt: &str, value: &mut String) -> bool {
    let mut changed = false;
    let selected = if value.is_empty() { "Automatic".to_owned() } else { value.clone() };
    egui::ComboBox::from_id_salt(salt)
        .width(160.0)
        .selected_text(RichText::new(selected).font(theme::medium(13.0)).color(theme::TEXT))
        .show_ui(ui, |ui| {
            if ui.selectable_value(value, String::new(), "Automatic").changed() {
                changed = true;
            }
            for language in LANGUAGES {
                if ui.selectable_value(value, (*language).to_owned(), *language).changed() {
                    changed = true;
                }
            }
        });
    changed
}

/// Shared subtitle style editor used by both Settings and the player's
/// subtitle panel. Returns true when anything changed.
pub fn subtitle_style_editor(ui: &mut Ui, style: &mut SubtitleStyle) -> bool {
    let mut changed = false;
    let before = style.clone();

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Font").font(theme::medium(12.5)).color(theme::FAINT));
        for font in SubtitleFont::ALL {
            if widgets::chip(ui, font.label(), style.font == font).clicked() {
                style.font = font;
            }
        }
    });
    ui.add_space(8.0);

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Colour").font(theme::medium(12.5)).color(theme::FAINT));
        for color in SubtitleColor::ALL {
            let selected = style.color == color;
            let [r, g, b] = color.rgb();
            let (rect, response) = ui.allocate_exact_size(vec2(94.0, 30.0), Sense::click());
            let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
            let bg = if selected { theme::SURFACE_3 } else { widgets::mix(theme::SURFACE_2, theme::SURFACE_3, hover) };
            let border = if selected { theme::ACCENT } else { theme::BORDER_SOFT };
            ui.painter().rect_filled(rect, CornerRadius::same(15), bg);
            ui.painter().rect_stroke(rect, CornerRadius::same(15), Stroke::new(1.0, border), StrokeKind::Inside);
            ui.painter().circle_filled(pos2(rect.left() + 16.0, rect.center().y), 5.5, Color32::from_rgb(r, g, b));
            ui.painter().text(
                pos2(rect.left() + 28.0, rect.center().y),
                Align2::LEFT_CENTER,
                color.label(),
                if selected { theme::semi(12.5) } else { theme::body(12.5) },
                theme::TEXT,
            );
            if response.clicked() {
                style.color = color;
            }
            let _ = response.on_hover_cursor(CursorIcon::PointingHand);
        }
    });
    ui.add_space(8.0);

    changed |= slider_row(ui, "Size", &mut style.size, 24..=84, "");
    changed |= slider_row_f32(ui, "Outline", &mut style.outline, 0.0..=6.0, 0.5);
    changed |= slider_row_f32(ui, "Shadow", &mut style.shadow, 0.0..=6.0, 0.5);
    changed |= slider_row(ui, "Height", &mut style.position, 5..=95, "%");

    ui.horizontal(|ui| {
        label_cell(ui, "Timing");
        if widgets::button(ui, "Earlier 0.5s", ButtonKind::Secondary).clicked() {
            style.delay_ms = (style.delay_ms - 500).max(-30_000);
        }
        let delay = style.delay_ms as f32 / 1000.0;
        ui.allocate_ui_with_layout(vec2(74.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(format!("{delay:+.1}s")).font(theme::semi(13.0)).color(if style.delay_ms == 0 { theme::MUTED } else { theme::GOLD }));
        });
        if widgets::button(ui, "Later 0.5s", ButtonKind::Secondary).clicked() {
            style.delay_ms = (style.delay_ms + 500).min(30_000);
        }
    });
    ui.add_space(6.0);
    changed |= switch_row(ui, "Opaque box", "Draw a solid background behind subtitle lines instead of only an outline.", &mut style.boxed);
    changed |= switch_row(ui, "Restyle ASS subtitles", "Apply this font, colour and size to fully styled ASS/SSA subtitles too.", &mut style.override_ass);

    ui.add_space(4.0);
    if widgets::button_icon(ui, Some(Icon::Refresh), "Reset subtitle style", ButtonKind::Ghost).clicked() {
        *style = SubtitleStyle::default();
    }
    style.clamp();
    changed || *style != before
}

fn label_cell(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 24.0), Sense::hover());
    ui.painter().text(pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, text, theme::medium(12.5), theme::MUTED);
}

fn slider_row(ui: &mut Ui, label: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>, suffix: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        label_cell(ui, label);
        ui.spacing_mut().slider_width = 200.0;
        let current = f64::from(*value);
        let response = ui.add(egui::Slider::new(value, range).show_value(true));
        response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), current, label));
        if response.changed() {
            changed = true;
        }
        if !suffix.is_empty() {
            ui.label(RichText::new(suffix).font(theme::body(12.0)).color(theme::FAINT));
        }
    });
    changed
}

fn slider_row_f32(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        label_cell(ui, label);
        ui.spacing_mut().slider_width = 200.0;
        let current = f64::from(*value);
        let response = ui.add(egui::Slider::new(value, range).step_by(step).show_value(true));
        response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), current, label));
        if response.changed() {
            changed = true;
        }
    });
    changed
}

fn format_latency(ms: u32) -> String {
    if ms >= 1000 { format!("{:.1} s", f64::from(ms) / 1000.0) } else { format!("{ms} ms") }
}
