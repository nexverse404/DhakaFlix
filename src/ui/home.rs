//! Home: featured spotlight, continue watching and curated shelves.

use eframe::egui::{
    self, Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2,
    vec2,
};

use crate::app::{BrowseKind, DhakaFlix, clip_text};
use crate::catalog::{Catalog, CategoryKind};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind};

impl DhakaFlix {
    pub fn ui_home(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("home_page").auto_shrink([false, false]).show(ui, |ui| {
            self.connection_banner(ui);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Home").font(theme::display(32.0)).color(theme::TEXT));
                    ui.label(
                        RichText::new("Films, series and anime from the DhakaFlix BDIX library.")
                            .font(theme::body(13.0))
                            .color(theme::MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let stats = self.catalog.stats();
                    ui.label(
                        RichText::new(format!("{} titles  ·  {} episodes", stats.titles, stats.episodes))
                            .font(theme::medium(12.5))
                            .color(theme::FAINT),
                    );
                });
            });
            ui.add_space(14.0);
            self.hero(ui);
            ui.add_space(24.0);

            let continue_ids = self.continue_ids();
            if !continue_ids.is_empty() {
                self.shelf(ui, "Continue watching", &continue_ids, "continue", None);
                ui.add_space(10.0);
            }

            let movies = collect_ids(&self.catalog, self.catalog.index.movies.iter().copied(), 14);
            let series = collect_ids(
                &self.catalog,
                self.catalog
                    .index
                    .series
                    .iter()
                    .copied()
                    .filter(|&idx| self.catalog.titles.get(idx).is_some_and(|t| t.category != CategoryKind::Anime)),
                14,
            );
            let anime = collect_ids(&self.catalog, self.catalog.index.anime.iter().copied(), 14);
            let animation = collect_ids(&self.catalog, self.catalog.index.animation.iter().copied(), 14);
            let documentaries = self.home_documentaries.clone();
            let rows: [(&str, &str, BrowseKind, Vec<u64>); 5] = [
                ("New in movies", "movies", BrowseKind::Movies, movies),
                ("Series & TV", "series", BrowseKind::Series, series),
                ("Anime spotlight", "anime", BrowseKind::Anime, anime),
                ("Animation", "animation", BrowseKind::Animation, animation),
                ("Documentaries", "docs", BrowseKind::Documentaries, documentaries),
            ];
            for (heading, salt, kind, ids) in rows {
                if !ids.is_empty() {
                    self.shelf(ui, heading, &ids, salt, Some(kind));
                    ui.add_space(12.0);
                }
            }
            ui.add_space(18.0);
        });
    }

    fn continue_ids(&self) -> Vec<u64> {
        self.settings
            .recent
            .iter()
            .copied()
            .filter(|title_id| {
                let Some(title) = self.catalog.title(*title_id) else { return false };
                let file_id = if title.is_series() {
                    self.settings.series_progress.get(title_id).copied()
                } else {
                    title.primary_file().map(|file| file.id)
                };
                file_id.and_then(|file_id| self.settings.progress.get(&file_id)).is_some_and(|position| *position > 8.0)
            })
            .take(12)
            .collect()
    }

    fn hero(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        if self.featured.is_empty() {
            let frame = Frame::new()
                .fill(theme::SURFACE)
                .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
                .corner_radius(CornerRadius::same(20))
                .inner_margin(Margin::same(28));
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Your library is ready").font(theme::display(30.0)).color(theme::TEXT));
                let stats = self.catalog.stats();
                ui.label(
                    RichText::new(format!(
                        "{} titles across {} sections on {} BDIX servers. Pick a category from the sidebar to start browsing.",
                        stats.titles, stats.sections, stats.mirrors
                    ))
                    .font(theme::body(14.0))
                    .color(theme::MUTED),
                );
            });
            return;
        }
        let height = if width < 900.0 { 330.0 } else { 384.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let count = self.featured.len();
        let idx = self.hero_index.min(count - 1);
        let title_id = self.featured[idx];
        let Some(title) = self.catalog.title(title_id) else { return };
        let target = self.play_target_for(title_id);
        let resume = target.as_ref().and_then(|(_, start)| start.map(|secs| secs));

        widgets::paint_backdrop(ui, rect, title, &mut self.covers, 20);
        let painter = ui.painter();
        let inset = rect.shrink(9.0);
        let clip = painter.with_clip_rect(inset);
        let overlay = egui::Rect::from_min_max(inset.min, pos2(inset.left() + inset.width() * 0.76, inset.bottom()));
        theme::paint_horizontal_gradient(&clip, overlay, theme::alpha(theme::INK, 0.95), theme::alpha(theme::INK, 0.0));
        painter.rect_stroke(rect, CornerRadius::same(20), Stroke::new(1.0, theme::alpha(egui::Color32::WHITE, 0.09)), StrokeKind::Inside);

        let kind_line = {
            let year = title.display_year();
            if year.is_empty() {
                widgets::kind_label(title).to_owned()
            } else {
                format!("{}  ·  {}", widgets::kind_label(title), year)
            }
        };
        let name = title.name.clone();
        let meta = title.meta_line();
        let languages = title.info.languages.join("  ·  ");
        let facts = if title.is_series() {
            format!(
                "{} seasons  ·  {} episodes{}",
                title.seasons.len(),
                title.files.len(),
                if languages.is_empty() { String::new() } else { format!("  ·  {languages}") }
            )
        } else {
            let mut parts: Vec<String> = Vec::new();
            if let Some(file) = title.primary_file() {
                parts.push(crate::catalog::tree::format_size(file.size_bytes));
            }
            if !languages.is_empty() {
                parts.push(languages);
            }
            parts.push(title.section.clone());
            parts.join("  ·  ")
        };
        let folder = crate::app::folder_display(title);
        let kind_is_series = title.is_series();
        let title_font = if width < 1100.0 { 38.0 } else { 48.0 };

        let max_text_w = (width * 0.6).clamp(320.0, 700.0).min(width - 120.0);
        let text_rect = egui::Rect::from_min_max(
            pos2(rect.left() + 34.0, rect.top() + 26.0),
            pos2(rect.left() + 34.0 + max_text_w, rect.bottom() - 26.0),
        );
        let mut play_clicked = false;
        let mut restart_clicked = false;
        let mut details_clicked = false;
        ui.scope_builder(UiBuilder::new().max_rect(text_rect).layout(Layout::bottom_up(Align::Min)), |ui| {
            ui.set_width(max_text_w);
            ui.horizontal(|ui| {
                let label = match resume {
                    Some(secs) => format!("Resume {}", widgets::format_time(secs)),
                    None if kind_is_series => "Play first episode".to_owned(),
                    None => "Play now".to_owned(),
                };
                if widgets::button_icon(ui, Some(Icon::Play), &label, ButtonKind::Primary).clicked() {
                    play_clicked = true;
                }
                if widgets::button_icon(ui, Some(Icon::Info), "Details", ButtonKind::Secondary).clicked() {
                    details_clicked = true;
                }
                if resume.is_some() && widgets::button(ui, "Start over", ButtonKind::Ghost).clicked() {
                    restart_clicked = true;
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new(facts).font(theme::body(12.5)).color(theme::TEXT_DIM));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(name).font(theme::display(title_font)).color(theme::TEXT)).wrap());
            ui.add_space(2.0);
            if !meta.is_empty() {
                ui.label(RichText::new(meta).font(theme::semi(13.5)).color(theme::GOLD));
                ui.add_space(4.0);
            }
            ui.label(RichText::new(kind_line).font(theme::semi(13.0)).color(theme::ACCENT_HOVER));
            ui.add_space(4.0);
            ui.label(RichText::new(clip_text(&folder, 70)).font(theme::body(11.5)).color(theme::FAINT));
        });

        let controls_rect = egui::Rect::from_min_max(
            pos2(rect.right() - 160.0, rect.bottom() - 52.0),
            pos2(rect.right() - 22.0, rect.bottom() - 18.0),
        );
        let mut prev = false;
        let mut next = false;
        ui.scope_builder(UiBuilder::new().max_rect(controls_rect).layout(Layout::right_to_left(Align::Center)), |ui| {
            if widgets::icon_button(ui, Icon::ChevronRight, 30.0, false, "Next featured").clicked() {
                next = true;
            }
            if widgets::icon_button(ui, Icon::ChevronLeft, 30.0, false, "Previous featured").clicked() {
                prev = true;
            }
            ui.add_space(6.0);
            let (dots_rect, _) = ui.allocate_exact_size(vec2(count as f32 * 12.0, 10.0), Sense::hover());
            for dot in 0..count {
                let center = pos2(dots_rect.left() + 6.0 + dot as f32 * 12.0, dots_rect.center().y);
                if dot == idx {
                    ui.painter().circle_filled(center, 3.5, theme::ACCENT);
                } else {
                    ui.painter().circle_filled(center, 2.5, theme::alpha(theme::TEXT, 0.38));
                }
            }
        });

        if prev {
            self.hero_index = (idx + count - 1) % count;
        }
        if next {
            self.hero_index = (idx + 1) % count;
        }
        if play_clicked {
            if let Some((file_id, start)) = target {
                self.start_playback(title_id, file_id, start);
            }
        } else if restart_clicked {
            if let Some((file_id, _)) = target {
                self.settings.progress.remove(&file_id);
                self.start_playback(title_id, file_id, None);
            }
        } else if details_clicked {
            self.open_title(title_id);
        }
    }
}

fn collect_ids(catalog: &Catalog, indices: impl Iterator<Item = usize>, limit: usize) -> Vec<u64> {
    indices.filter_map(|idx| catalog.titles.get(idx).map(|title| title.id)).take(limit).collect()
}

