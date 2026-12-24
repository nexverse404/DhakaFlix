//! Browse category pages and the search screen.

use eframe::egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui};

use crate::app::{BrowseKind, DhakaFlix, Page, SortMode, clip_text};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind};

impl DhakaFlix {
    pub fn ui_browse(&mut self, ui: &mut Ui, kind: BrowseKind) {
        self.ensure_browse_cache(kind);
        let salt = (kind.label(), "browse_page");
        ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(ui, |ui| {
            self.connection_banner(ui);
            let total = self.browse_cache.as_ref().map_or(0, |cache| cache.ids.len());
            ui.horizontal(|ui| {
                ui.label(RichText::new(kind.label()).font(theme::display(32.0)).color(theme::TEXT));
                ui.add_space(4.0);
                ui.label(RichText::new(total.to_string()).font(theme::medium(14.0)).color(theme::FAINT));
            });
            ui.label(RichText::new(browse_blurb(kind)).font(theme::body(13.0)).color(theme::MUTED));
            ui.add_space(14.0);

            let sections: Vec<String> = self.browse_cache.as_ref().map(|cache| cache.sections.clone()).unwrap_or_default();
            let mut new_section: Option<Option<String>> = None;
            let mut sort_changed = false;
            if sections.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    if widgets::chip(ui, "All sections", self.browse_section.is_none()).clicked() {
                        new_section = Some(None);
                    }
                    for section in &sections {
                        let selected = self.browse_section.as_deref() == Some(section.as_str());
                        if widgets::chip(ui, section, selected).clicked() {
                            new_section = Some(Some(section.clone()));
                        }
                    }
                });
                if let Some(section) = new_section {
                    self.browse_section = section;
                    self.browse_limit = 60;
                }
                ui.add_space(10.0);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sort").font(theme::medium(12.5)).color(theme::FAINT));
                for mode in SortMode::ALL {
                    if widgets::chip(ui, mode.label(), self.browse_sort == mode).clicked() {
                        self.browse_sort = mode;
                        sort_changed = true;
                    }
                }
            });
            ui.add_space(16.0);

            if sort_changed {
                self.ensure_browse_cache(kind);
            }
            let (total, visible): (usize, Vec<u64>) = match self.browse_cache.as_ref() {
                Some(cache) => (cache.ids.len(), cache.ids.iter().take(self.browse_limit).copied().collect()),
                None => (0, Vec::new()),
            };
            if visible.is_empty() {
                widgets::empty_state(
                    ui,
                    kind.icon(),
                    "Nothing here yet",
                    "Try another section, or refresh the library from the server button in the sidebar.",
                );
                return;
            }
            let mut clicked = None;
            self.title_grid(ui, &visible, "browse_grid", &mut clicked);
            if let Some(id) = clicked {
                self.open_title(id);
            }
            if self.browse_limit < total {
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    let label = format!("Show more  ({} of {total})", visible.len());
                    if widgets::button(ui, &label, ButtonKind::Secondary).clicked() {
                        self.browse_limit += 60;
                    }
                });
                ui.add_space(8.0);
            }
        });
    }

    pub fn ui_search(&mut self, ui: &mut Ui) {
        self.update_search();
        self.maybe_start_remote_search();
        ScrollArea::vertical().id_salt("search_page").auto_shrink([false, false]).show(ui, |ui| {
            self.connection_banner(ui);
            let query = self.search_query.trim().to_owned();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Search").font(theme::display(32.0)).color(theme::TEXT));
                if !query.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(self.search_results.len().to_string()).font(theme::medium(14.0)).color(theme::FAINT));
                }
            });
            ui.add_space(4.0);

            if query.is_empty() {
                ui.label(
                    RichText::new("Type in the search bar above. Results update as you type and cover titles, years, sections and release tags.")
                        .font(theme::body(13.0))
                        .color(theme::MUTED),
                );
                ui.add_space(18.0);

                if !self.settings.search_history.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Recent searches").font(theme::display_soft(20.0)).color(theme::TEXT));
                        ui.with_layout(eframe::egui::Layout::right_to_left(eframe::egui::Align::Center), |ui| {
                            if widgets::button(ui, "Clear history", ButtonKind::Ghost).clicked() {
                                self.settings.search_history.clear();
                                self.settings_dirty = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    let mut pick: Option<String> = None;
                    ui.horizontal_wrapped(|ui| {
                        for term in &self.settings.search_history {
                            if widgets::chip(ui, term, false).clicked() {
                                pick = Some(term.clone());
                            }
                        }
                    });
                    if let Some(term) = pick {
                        self.search_query = term;
                        self.search_dirty = true;
                        self.search_edited_at = std::time::Instant::now();
                    }
                    ui.add_space(14.0);
                }

                ui.label(RichText::new("Jump into a category").font(theme::display_soft(20.0)).color(theme::TEXT));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let mut go: Option<Page> = None;
                    for kind in [BrowseKind::Movies, BrowseKind::Series, BrowseKind::Anime, BrowseKind::Animation, BrowseKind::Documentaries, BrowseKind::Shows] {
                        if widgets::chip(ui, kind.label(), false).clicked() {
                            go = Some(Page::Browse(kind));
                        }
                    }
                    if let Some(page) = go
                        && let Page::Browse(kind) = page {
                            self.browse_kind = kind;
                            self.browse_section = None;
                            self.browse_sort = SortMode::Newest;
                            self.browse_limit = 60;
                            self.navigate(page);
                        }
                });
                ui.add_space(18.0);

                let recent: Vec<u64> = self
                    .settings
                    .recent
                    .iter()
                    .copied()
                    .filter(|&id| self.catalog.title(id).is_some())
                    .take(12)
                    .collect();
                if !recent.is_empty() {
                    ui.add_space(6.0);
                    self.shelf(ui, "Recently opened", &recent, "search_recent", None);
                }
                return;
            }

            let total = self.search_results.len();
            if total == 0 {
                ui.label(
                    RichText::new(format!(
                        "No matches for “{}” in the saved library. Checking the server for new titles below.",
                        clip_text(&query, 36)
                    ))
                    .font(theme::body(13.0))
                    .color(theme::MUTED),
                );
            } else {
                ui.label(
                    RichText::new(format!("Results for “{}”", clip_text(&query, 48))).font(theme::body(13.0)).color(theme::MUTED),
                );
                ui.add_space(12.0);
                let visible: Vec<u64> = self
                    .search_results
                    .iter()
                    .take(self.search_limit)
                    .filter_map(|&idx| self.catalog.titles.get(idx).map(|title| title.id))
                    .collect();
                let mut clicked = None;
                self.title_grid(ui, &visible, "search_grid", &mut clicked);
                if let Some(id) = clicked {
                    self.settings.remember_search(&query);
                    self.settings_dirty = true;
                    self.open_title(id);
                }
                if self.search_limit < total {
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        let label = format!("Show more  ({} of {total})", visible.len());
                        if widgets::button(ui, &label, ButtonKind::Secondary).clicked() {
                            self.search_limit += 60;
                        }
                    });
                    ui.add_space(8.0);
                }
            }
            ui.add_space(18.0);
            widgets::rule(ui);
            ui.add_space(14.0);
            self.remote_results_section(ui, &query);
            ui.add_space(12.0);
        });
    }

    /// Lists folders returned by the server's own search endpoint.
    fn remote_results_section(&mut self, ui: &mut Ui, query: &str) {
        let results = self.remote_search.results.clone();
        let loading = self.remote_search.loading;
        let error = self.remote_search.error.clone();
        let opening = self.remote_open_name.clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new("From the server").font(theme::display_soft(20.0)).color(theme::TEXT));
            if loading {
                crate::icons::dots_spinner(ui, theme::ACCENT, 18.0);
            }
        });
        ui.label(
            RichText::new("Checks all BDIX servers for newly added folders that are not in the saved library yet.")
                .font(theme::body(12.5))
                .color(theme::MUTED),
        );
        ui.add_space(8.0);
        if loading && results.is_empty() {
            ui.label(
                RichText::new(format!("Searching the server for “{}”…", clip_text(query, 40)))
                    .font(theme::body(13.0))
                    .color(theme::FAINT),
            );
        }
        if let Some(error) = error {
            ui.label(
                RichText::new(format!("Server search is not available right now: {error}"))
                    .font(theme::body(12.5))
                    .color(theme::WARN),
            );
        }
        if results.is_empty() && !loading && self.remote_search.error.is_none() {
            ui.label(
                RichText::new("The server returned no extra folders for this search.")
                    .font(theme::body(13.0))
                    .color(theme::FAINT),
            );
        }
        let mut clicked: Option<usize> = None;
        for (index, result) in results.iter().enumerate() {
            let cached = result.title_id.is_some();
            let is_opening = opening.as_deref() == Some(result.name.as_str());
            let frame = Frame::new()
                .fill(theme::SURFACE)
                .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 10));
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    crate::icons::show(ui, Icon::Film, 17.0, theme::MUTED);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(clip_text(&result.name, 70)).font(theme::semi(14.0)).color(theme::TEXT));
                        ui.label(RichText::new(clip_text(&result.folder, 84)).font(theme::body(11.5)).color(theme::FAINT));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if cached {
                            "Open"
                        } else if is_opening {
                            "Opening…"
                        } else {
                            "Open from server"
                        };
                        let kind = if cached { ButtonKind::Secondary } else { ButtonKind::Primary };
                        if widgets::button(ui, label, kind).clicked() && !is_opening {
                            clicked = Some(index);
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        if let Some(index) = clicked {
            self.open_remote_result(index);
        }
    }
}

fn browse_blurb(kind: BrowseKind) -> &'static str {
    match kind {
        BrowseKind::Movies => "Feature films across every movie section of the server.",
        BrowseKind::Series => "Shows and web series with episodes grouped into seasons.",
        BrowseKind::Anime => "Anime films and series, including multi-season collections.",
        BrowseKind::Animation => "Animated films and cartoon series.",
        BrowseKind::Documentaries => "Documentary films and series.",
        BrowseKind::Shows => "TV shows, specials and awards.",
        BrowseKind::All => "Every title in the library, newest first by default.",
    }
}
