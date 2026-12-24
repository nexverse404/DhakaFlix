//! Title detail: artwork header, technical facts, season picker and episode list.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use crate::app::{DhakaFlix, EPISODE_PAGE_SIZE, clip_text, episode_matches, folder_display};
use crate::catalog::tree::format_size;
use crate::catalog::{MediaFile, Title};
use crate::filename::FileInfo;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind};

impl DhakaFlix {
    pub fn ui_detail(&mut self, ui: &mut Ui, id: u64) {
        if self.catalog.title(id).is_none() {
            widgets::empty_state(ui, Icon::Info, "Title not found", "The library changed while this page was open. Go back and pick it again.");
            if widgets::button(ui, "Back", ButtonKind::Secondary).clicked() {
                self.go_back();
            }
            return;
        }
        let target = self.play_target_for(id);
        let is_favorite = self.settings.is_favorite(id);
        let mut selected_season = self.detail_season;
        let mut episode_query = self.detail_query.clone();
        let mut episode_page = self.detail_page;
        let mut back = false;
        let mut toggle_favorite = false;
        let mut play: Option<(u64, Option<f64>)> = None;
        let mut season_clicked: Option<u16> = None;

        self.connection_banner(ui);

        {
            let DhakaFlix { catalog, covers, settings, .. } = self;
            let Some(title) = catalog.title(id) else { return };

            ScrollArea::vertical().id_salt(("detail_page", id)).auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if widgets::button_icon(ui, Some(Icon::ArrowLeft), "Back", ButtonKind::Ghost).clicked() {
                        back = true;
                    }
                });
                ui.add_space(6.0);
                let width = ui.available_width();
                let height = if width < 900.0 { 300.0 } else { 340.0 };
                let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                widgets::paint_backdrop(ui, rect, title, covers, 20);
                {
                    let painter = ui.painter();
                    let inset = rect.shrink(9.0);
                    let clip = painter.with_clip_rect(inset);
                    let side = egui::Rect::from_min_max(inset.min, pos2(inset.left() + inset.width() * 0.74, inset.bottom()));
                    theme::paint_horizontal_gradient(&clip, side, theme::alpha(theme::INK, 0.93), theme::alpha(theme::INK, 0.0));
                    let bottom = egui::Rect::from_min_max(pos2(inset.left(), inset.bottom() - 140.0), inset.max);
                    theme::paint_vertical_gradient(&clip, bottom, theme::alpha(theme::INK, 0.0), theme::alpha(theme::INK, 0.86));
                    painter.rect_stroke(rect, CornerRadius::same(20), Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.09)), StrokeKind::Inside);
                }

                let name = title.name.clone();
                let meta = title.meta_line();
                let kicker = {
                    let year = title.display_year();
                    let kind = widgets::kind_label(title);
                    if year.is_empty() { kind.to_owned() } else { format!("{kind}  ·  {year}") }
                };
                let languages = title.info.languages.join("  ·  ");
                let folder = folder_display(title);
                let series = title.is_series();
                let season_count = title.seasons.len();
                let episode_count = title.files.len();
                let rating_line = if series {
                    format!("{season_count} seasons  ·  {episode_count} episodes")
                } else if let Some(file) = title.primary_file() {
                    format!("{}  ·  {}", file.info.summary(), format_size(file.size_bytes))
                } else {
                    String::new()
                };
                let facts = if languages.is_empty() { rating_line } else if rating_line.is_empty() { languages } else { format!("{rating_line}  ·  {languages}") };

                let resume_secs = target.as_ref().and_then(|(_, start)| *start);
                let title_font = if width < 1000.0 { 34.0 } else { 46.0 };
                let max_text_w = (width * 0.66).clamp(320.0, 760.0).min(width - 64.0);
                let text_rect = egui::Rect::from_min_max(
                    pos2(rect.left() + 30.0, rect.top() + 24.0),
                    pos2(rect.left() + 30.0 + max_text_w, rect.bottom() - 24.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(text_rect).layout(Layout::bottom_up(Align::Min)), |ui| {
                    ui.set_width(max_text_w);
                    ui.horizontal(|ui| {
                        let label = match resume_secs {
                            Some(secs) => format!("Resume {}", widgets::format_time(secs)),
                            None if series => "Play next episode".to_owned(),
                            None => "Play now".to_owned(),
                        };
                        if widgets::button_icon(ui, Some(Icon::Play), &label, ButtonKind::Primary).clicked()
                            && let Some((file_id, start)) = target {
                                play = Some((file_id, start));
                            }
                        let save_label = if is_favorite { "Saved" } else { "Save to favorites" };
                        if widgets::button_icon(ui, Some(if is_favorite { Icon::Check } else { Icon::Plus }), save_label, ButtonKind::Secondary).clicked() {
                            toggle_favorite = true;
                        }
                        if resume_secs.is_some() && widgets::button(ui, "Start over", ButtonKind::Ghost).clicked()
                            && let Some((file_id, _)) = target {
                                play = Some((file_id, None));
                            }
                    });
                    ui.add_space(10.0);
                    if !facts.is_empty() {
                        ui.label(RichText::new(facts).font(theme::body(12.5)).color(theme::TEXT_DIM));
                        ui.add_space(6.0);
                    }
                    ui.add(egui::Label::new(RichText::new(name).font(theme::display(title_font)).color(theme::TEXT)).wrap());
                    ui.add_space(3.0);
                    if !meta.is_empty() {
                        ui.label(RichText::new(meta).font(theme::semi(13.5)).color(theme::GOLD));
                        ui.add_space(4.0);
                    }
                    ui.label(RichText::new(kicker).font(theme::semi(13.0)).color(theme::ACCENT_HOVER));
                });

                ui.add_space(14.0);
                let badges = title.info.badges();
                ui.horizontal_wrapped(|ui| {
                    for badge in &badges {
                        let highlight = matches!(badge.as_str(), "Dual audio" | "Multi audio" | "Subtitles" | "HDR" | "3D" | "10-bit");
                        let (fg, bg) = if highlight {
                            (theme::ACCENT_HOVER, theme::ACCENT_SOFT)
                        } else {
                            (theme::TEXT_DIM, theme::SURFACE_2)
                        };
                        widgets::badge(ui, badge, fg, bg);
                    }
                    if series {
                        widgets::badge(ui, &format!("{season_count} seasons"), theme::TEXT_DIM, theme::SURFACE_2);
                        widgets::badge(ui, &format!("{episode_count} episodes"), theme::TEXT_DIM, theme::SURFACE_2);
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("Folder  /{}", clip_text(&folder, 86))).font(theme::body(11.5)).color(theme::FAINT),
                );
                ui.add_space(18.0);

                if series {
                    Self::series_body(
                        ui, title, id, &mut selected_season, &mut season_clicked, &mut play, settings, &mut episode_query,
                        &mut episode_page,
                    );
                } else {
                    Self::movie_body(ui, title, &mut play, settings);
                }
                ui.add_space(24.0);
            });
        }

        self.detail_query = episode_query;
        self.detail_page = episode_page;
        if let Some(season) = season_clicked {
            self.detail_season = Some(season);
            self.detail_query.clear();
            self.detail_page = 0;
        }
        if toggle_favorite {
            self.toggle_favorite(id);
        } else if back {
            self.go_back();
        } else if let Some((file_id, start)) = play {
            if self.settings.progress.contains_key(&file_id) && start.is_none() {
                self.settings.progress.remove(&file_id);
            }
            self.start_playback(id, file_id, start);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn series_body(
        ui: &mut Ui,
        title: &Title,
        title_id: u64,
        selected_season: &mut Option<u16>,
        season_clicked: &mut Option<u16>,
        play: &mut Option<(u64, Option<f64>)>,
        settings: &crate::settings::Settings,
        episode_query: &mut String,
        episode_page: &mut usize,
    ) {
        let current_season = selected_season
            .filter(|number| title.seasons.iter().any(|season| season.number == *number))
            .or_else(|| title.seasons.first().map(|season| season.number));
        if !title.seasons.is_empty() {
            ui.label(RichText::new("Seasons").font(theme::display_soft(20.0)).color(theme::TEXT));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for season in &title.seasons {
                    let label = format!("{}  ·  {} eps", season_display(season.number, &season.label), title.season_files(season).len());
                    let selected = current_season == Some(season.number);
                    if widgets::chip(ui, &label, selected).clicked() {
                        *season_clicked = Some(season.number);
                    }
                }
            });
            ui.add_space(14.0);
        }
        let files: Vec<&MediaFile> = match current_season.and_then(|number| title.season_of(number)) {
            Some(season) => title.season_files(season).iter().collect(),
            None => title.files.iter().collect(),
        };
        let heading = match current_season {
            Some(number) if title.seasons.iter().any(|season| season.number == number) => {
                let season = title.seasons.iter().find(|season| season.number == number);
                format!("Episodes  ·  {}", season.map_or_else(|| format!("Season {number}"), |season| season_display(season.number, &season.label)))
            }
            _ => "Episodes".to_owned(),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(heading).font(theme::display_soft(20.0)).color(theme::TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let response = widgets::search_field(ui, episode_query, 268.0, "Find episode number or name…");
                if response.changed() {
                    *episode_page = 0;
                }
            });
        });
        ui.add_space(8.0);
        if files.is_empty() {
            widgets::empty_state(ui, Icon::Tv, "No episodes in this season", "Pick another season above.");
            return;
        }
        let query = episode_query.trim().to_owned();
        let filtered: Vec<&MediaFile> = files
            .into_iter()
            .filter(|file| {
                let mut heading_text = title.episode_heading(file);
                if heading_text.is_empty() {
                    heading_text = file.name.rsplit_once('.').map_or(file.name.clone(), |(stem, _)| stem.to_owned());
                }
                episode_matches(&query, &heading_text, &file.name, file.info.episode)
            })
            .collect();
        if filtered.is_empty() {
            ui.label(
                RichText::new(format!("No episode matches “{}”.", clip_text(&query, 48)))
                    .font(theme::body(13.0))
                    .color(theme::MUTED),
            );
            ui.add_space(6.0);
            if widgets::button(ui, "Clear search", ButtonKind::Ghost).clicked() {
                episode_query.clear();
                *episode_page = 0;
            }
            return;
        }
        let total = filtered.len();
        let pages = total.div_ceil(EPISODE_PAGE_SIZE).max(1);
        let page = (*episode_page).min(pages - 1);
        *episode_page = page;
        let start = page * EPISODE_PAGE_SIZE;
        let end = (start + EPISODE_PAGE_SIZE).min(total);
        let page_files = &filtered[start..end];
        if pages > 1 || !query.is_empty() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Showing {}–{} of {} episodes", start + 1, end, total))
                        .font(theme::body(12.0))
                        .color(theme::MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(page + 1 < pages, egui::Button::new("Next ›").small()).clicked() {
                        *episode_page = page + 1;
                    }
                    if pages > 1 {
                        ui.label(RichText::new(format!("Page {} of {}", page + 1, pages)).font(theme::body(11.5)).color(theme::FAINT));
                    }
                    if ui.add_enabled(page > 0, egui::Button::new("‹ Prev").small()).clicked() {
                        *episode_page = page.saturating_sub(1);
                    }
                });
            });
            ui.add_space(6.0);
        }
        let last_played = settings.series_progress.get(&title_id).copied();
        let list_frame = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(6));
        list_frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            for file in page_files {
                let resume = settings.progress.get(&file.id).copied().filter(|secs| *secs > 5.0 && *secs < file_progress_cap(file));
                let mut heading_text = title.episode_heading(file);
                if heading_text.is_empty() {
                    heading_text = file.name.rsplit_once('.').map_or(file.name.clone(), |(stem, _)| stem.to_owned());
                }
                let facts = file_facts(&file.info);
                let secondary = format!("{}  ·  {}", format_size(file.size_bytes), clip_text(&file.name, 64));
                let is_last = last_played == Some(file.id);
                if detail_row(ui, &heading_text, &secondary, &facts, resume, is_last) {
                    *play = Some((file.id, resume));
                }
            }
        });
    }

    fn movie_body(
        ui: &mut Ui,
        title: &Title,
        play: &mut Option<(u64, Option<f64>)>,
        settings: &crate::settings::Settings,
    ) {
        let heading = if title.files.len() > 1 { format!("Available files  ·  {}", title.files.len()) } else { "File".to_owned() };
        ui.label(RichText::new(heading).font(theme::display_soft(20.0)).color(theme::TEXT));
        ui.add_space(8.0);
        let list_frame = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(6));
        list_frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            for (index, file) in title.files.iter().enumerate() {
                let facts = file_facts(&file.info);
                let resume = settings.progress.get(&file.id).copied().filter(|secs| *secs > 5.0 && *secs < file_progress_cap(file));
                let heading_text = if facts.is_empty() { format!("Video {}", index + 1) } else { facts };
                let secondary = format!("{}  ·  {}", format_size(file.size_bytes), clip_text(&file.name, 72));
                let info_line = file_languages(&file.info);
                if detail_row(ui, &heading_text, &secondary, &info_line, resume, false) {
                    *play = Some((file.id, resume));
                }
            }
        });
    }
}

fn season_display(number: u16, label: &str) -> String {
    if number == 0 {
        "Specials".to_owned()
    } else if label.trim().is_empty() {
        format!("Season {number}")
    } else {
        clip_text(label, 34)
    }
}

fn file_progress_cap(file: &MediaFile) -> f64 {
    // Unknown duration at this layer; a lower bound keeps stale positions out of
    // tiny extras while real resume positions remain visible.
    let _ = file;
    f64::INFINITY
}

fn file_facts(info: &FileInfo) -> String {
    info.summary()
}

fn file_languages(info: &FileInfo) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !info.languages.is_empty() {
        parts.push(info.languages.join(", "));
    }
    if info.hdr {
        parts.push("HDR".to_owned());
    }
    if info.subbed {
        parts.push("Subtitles".to_owned());
    }
    if info.dual_audio {
        parts.push("Dual audio".to_owned());
    }
    parts.join("  ·  ")
}

fn detail_row(
    ui: &mut Ui,
    heading: &str,
    secondary: &str,
    facts: &str,
    resume: Option<f64>,
    last_played: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 62.0), Sense::click());
    let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
    let rounding = CornerRadius::same(10);
    if last_played || hover > 0.01 {
        let bg = if hover > 0.01 { widgets::mix(theme::SURFACE_2, theme::SURFACE_3, hover) } else { theme::SURFACE_2 };
        ui.painter().rect_filled(rect, rounding, bg);
    }
    let painter = ui.painter();
    if last_played {
        let bar = egui::Rect::from_min_size(pos2(rect.left() + 2.0, rect.center().y - 14.0), vec2(3.0, 28.0));
        painter.rect_filled(bar, CornerRadius::same(2), theme::ACCENT);
    }
    let right_limit = if resume.is_some() { rect.right() - 142.0 } else { rect.right() - 56.0 };
    let width_avail = (right_limit - rect.left() - 18.0).max(60.0);
    let heading_chars = ((width_avail / 7.3).round() as usize).clamp(14, 86);
    painter.text(
        pos2(rect.left() + 16.0, rect.top() + 11.0),
        Align2::LEFT_TOP,
        clip_text(heading, heading_chars),
        theme::semi(14.5),
        theme::TEXT,
    );
    let sub_chars = ((width_avail / 6.0).round() as usize).clamp(18, 120);
    let sub_line = if facts.is_empty() { secondary.to_owned() } else { format!("{facts}  ·  {secondary}") };
    painter.text(
        pos2(rect.left() + 16.0, rect.top() + 34.0),
        Align2::LEFT_TOP,
        clip_text(&sub_line, sub_chars),
        theme::body(12.0),
        theme::MUTED,
    );
    if let Some(secs) = resume {
        painter.text(
            pos2(rect.right() - 56.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("Resume {}", widgets::format_time(secs)),
            theme::semi(11.5),
            theme::GOLD,
        );
    }
    let center = pos2(rect.right() - 26.0, rect.center().y);
    painter.circle_filled(center, 15.0, if hover > 0.01 { widgets::mix(theme::SURFACE_3, theme::ACCENT, hover) } else { theme::SURFACE_3 });
    icons::paint(
        painter,
        egui::Rect::from_center_size(center + vec2(1.5, 0.0), Vec2::splat(13.0)),
        Icon::Play,
        if hover > 0.5 { theme::ACCENT_INK } else { theme::TEXT },
    );
    let clicked = response.clicked();
    let _ = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}
