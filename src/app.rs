//! Application state, navigation, persistence and the sidebar shell.

use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

use crate::catalog::{
    self, Catalog, CategoryKind, Title, organize::catalog_from_snapshot, stable_hash,
};
use crate::covers::CoverService;
use crate::icons::{self, Icon};
use crate::logging;
use crate::net::{HttpClient, LinkQuality, NetConfig};
use crate::player::tracks::AudioDevice;
use crate::player::{EndInfo, EndReason, Player};
use crate::remote_search::{self, RemoteSearch};
use crate::scanner::{self, ScanHandle, ScanProgress, ScanUpdate};
use crate::settings::{Settings, data_dir};
use crate::theme;
use crate::widgets::{self, ButtonKind};

pub(crate) const SIDEBAR_WIDTH: f32 = 236.0;

/// Project repository shown in the first-run dialog and Settings → Credits.
pub const REPO_URL: &str = "https://github.com/nexverse404/DhakaFlix";
/// Donation page. It appears only when the site's wallet addresses are set.
pub const DONATE_URL: &str = "https://nexverse404.github.io/DhakaFlix#donate";

/// Episodes shown on one page of an episode picker.
pub const EPISODE_PAGE_SIZE: usize = 80;

/// Maximum number of DhakaFlix servers crawled at the same time.
const MAX_PARALLEL_SCANS: usize = 4;

pub struct BrowseCache {
    kind: BrowseKind,
    section: Option<String>,
    sort: SortMode,
    pub ids: Vec<u64>,
    pub sections: Vec<String>,
}

/// True when every word in `query` matches the episode heading, filename or
/// episode number. An empty query matches every episode.
#[must_use]
pub fn episode_matches(query: &str, heading: &str, file_name: &str, episode: Option<u16>) -> bool {
    let heading = heading.to_lowercase();
    let file_name = file_name.to_lowercase();
    query.split_whitespace().all(|term| {
        let term = term.to_lowercase();
        if heading.contains(&term) || file_name.contains(&term) {
            return true;
        }
        let number = term.strip_prefix('e').unwrap_or(&term);
        number.parse::<u16>().ok().is_some_and(|number| episode == Some(number))
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Search,
    Favorites,
    Browse(BrowseKind),
    Settings,
    Title(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrowseKind {
    Movies,
    Series,
    Anime,
    Animation,
    Documentaries,
    Shows,
    All,
}

impl BrowseKind {
    pub const ALL: [Self; 7] = [
        Self::Movies,
        Self::Series,
        Self::Anime,
        Self::Animation,
        Self::Documentaries,
        Self::Shows,
        Self::All,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Movies => "Movies",
            Self::Series => "Series & TV",
            Self::Anime => "Anime",
            Self::Animation => "Animation",
            Self::Documentaries => "Documentaries",
            Self::Shows => "TV Shows",
            Self::All => "All titles",
        }
    }

    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Movies | Self::All => Icon::Film,
            Self::Series | Self::Shows => Icon::Tv,
            Self::Anime => Icon::Sparkles,
            Self::Animation => Icon::Palette,
            Self::Documentaries => Icon::Layers,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    Newest,
    AtoZ,
    Year,
}

impl SortMode {
    pub const ALL: [Self; 3] = [Self::Newest, Self::AtoZ, Self::Year];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Newest => "Recently added",
            Self::AtoZ => "A to Z",
            Self::Year => "Newest year",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerPanel {
    Audio,
    Subtitles,
    Episodes,
    Speed,
}

#[derive(Clone, Debug)]
pub struct NowPlaying {
    pub title_id: u64,
    pub file_id: u64,
    pub title_name: String,
    pub episode: String,
    pub series: bool,
}

#[derive(Default)]
pub struct PlayerUiState {
    pub panel: Option<PlayerPanel>,
    pub controls_until: Option<Instant>,
    pub prefs_applied: bool,
    pub handled_end: bool,
    pub fullscreen: bool,
    pub episode_query: String,
    pub episode_season: Option<u16>,
    pub episode_page: usize,
    pub episode_scroll_current: bool,
}


pub struct Toast {
    pub text: String,
    pub error: bool,
    pub created: Instant,
}

/// One server crawl inside a library-wide refresh.
pub struct MirrorScan {
    pub mirror_idx: u8,
    pub mirror_label: String,
    pub handle: ScanHandle,
    pub progress: ScanProgress,
}

enum ScanFinish {
    Titles {
        titles: Vec<Title>,
        elapsed: Duration,
        errors: usize,
        dirs_scanned: usize,
    },
    Failed(String),
}

/// A refresh of every BDIX server. Each server updates the catalog as soon as
/// its own crawl finishes.
pub struct ScanJob {
    pub mirrors: Vec<MirrorScan>,
    pub pending: VecDeque<(u8, u8, String, catalog::Mirror)>,
    pub workers: usize,
    pub total_servers: usize,
    pub started: Instant,
    pub updated_titles: usize,
    pub finished_servers: usize,
    pub skipped_servers: usize,
    pub cancelled: bool,
    pub last_error: Option<String>,
}

pub struct DhakaFlix {
    pub ctx: egui::Context,
    pub catalog: Catalog,
    pub covers: CoverService,
    pub http: HttpClient,
    pub net_config: NetConfig,
    pub settings: Settings,
    pub audio_devices: Vec<AudioDevice>,
    pub audio_devices_refreshed: bool,
    pub data_dir: PathBuf,
    pub fonts_dir: PathBuf,
    pub player: Option<Player>,
    pub now_playing: Option<NowPlaying>,
    pub player_ui: PlayerUiState,
    pub player_error: Option<String>,
    pub page: Page,
    pub history: Vec<Page>,
    pub featured: Vec<u64>,
    pub home_documentaries: Vec<u64>,
    pub browse_cache: Option<BrowseCache>,
    pub cover_cache_bytes: u64,
    pub scan_summary: String,
    pub cover_cache_bytes_at: Instant,
    pub hero_index: usize,
    pub detail_season: Option<u16>,
    pub detail_query: String,
    pub detail_page: usize,
    pub browse_kind: BrowseKind,
    pub browse_section: Option<String>,
    pub browse_sort: SortMode,
    pub browse_limit: usize,
    pub search_query: String,
    pub search_results: Vec<usize>,
    pub search_dirty: bool,
    pub search_limit: usize,
    pub search_edited_at: Instant,
    pub remote_search: RemoteSearch,
    pub remote_open: Option<Receiver<Result<Title, String>>>,
    pub remote_open_loading: bool,
    pub remote_open_name: Option<String>,
    pub scan: Option<ScanJob>,
    pub discovery: Option<Receiver<Vec<u8>>>,
    pub toast: Option<Toast>,
    pub settings_dirty: bool,
    pub last_settings_save: Instant,
    pub last_progress_tick: Instant,
}

impl DhakaFlix {
    pub fn new(cc: &eframe::CreationContext<'_>, catalog: Catalog) -> Self {
        theme::install(&cc.egui_ctx);
        let data_dir = data_dir();
        logging::init(&data_dir);
        let mut settings = Settings::load(&data_dir);
        settings.sanitize();
        let net_config = NetConfig { video_cache_mb: settings.video_cache_mb, ..NetConfig::default() };
        let http = HttpClient::new(&net_config).with_repaint(cc.egui_ctx.clone());
        let covers = CoverService::new(data_dir.join("covers"), http.clone(), cc.egui_ctx.clone());
        let fonts_dir = prepare_fonts_dir(&data_dir);
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            catalog,
            covers,
            http,
            net_config,
            settings,
            audio_devices: Vec::new(),
            audio_devices_refreshed: false,
            data_dir,
            fonts_dir,
            player: None,
            now_playing: None,
            player_ui: PlayerUiState::default(),
            player_error: None,
            page: Page::Home,
            history: Vec::new(),
            featured: Vec::new(),
            home_documentaries: Vec::new(),
            browse_cache: None,
            cover_cache_bytes: 0,
            scan_summary: String::new(),
            cover_cache_bytes_at: Instant::now() - Duration::from_secs(60),
            hero_index: 0,
            detail_season: None,
            detail_query: String::new(),
            detail_page: 0,
            browse_kind: BrowseKind::Movies,
            browse_section: None,
            browse_sort: SortMode::Newest,
            browse_limit: 60,
            search_query: String::new(),
            search_results: Vec::new(),
            search_dirty: false,
            search_limit: 60,
            search_edited_at: Instant::now(),
            remote_search: RemoteSearch::default(),
            remote_open: None,
            remote_open_loading: false,
            remote_open_name: None,
            scan: None,
            discovery: None,
            toast: None,
            settings_dirty: false,
            last_settings_save: Instant::now(),
            last_progress_tick: Instant::now(),
        };
        app.load_saved_servers();
        app.load_live_mirrors();
        app.refresh_featured();
        app.start_server_discovery();
        app
    }

    /// Adds servers found in earlier sessions (saved in `servers.json`) to the
    /// catalog. The four known servers are always present first, so appended
    /// servers never change existing title indices.
    fn load_saved_servers(&mut self) {
        let path = self.data_dir.join("servers.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Ok(ips) = serde_json::from_str::<Vec<u8>>(&text) else { return };
        let mut extra: Vec<u8> = ips
            .into_iter()
            .filter(|ip| (1..=254).contains(ip) && !self.catalog.mirrors.iter().any(|mirror| mirror.ip == *ip))
            .collect();
        extra.sort_unstable();
        extra.dedup();
        for ip in extra {
            self.catalog.mirrors.push(catalog::Mirror::from_ip(ip));
        }
    }

    /// Starts the background probe of `172.16.50.1`–`254`.
    pub fn start_server_discovery(&mut self) {
        if self.discovery.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.discovery = Some(rx);
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("server-discovery".to_owned()).spawn(move || {
            let found = crate::servers::discover();
            let _ = tx.send(found);
            ctx.request_repaint();
        });
    }

    /// Adds newly discovered servers and saves the list for faster next starts.
    pub fn poll_server_discovery(&mut self) {
        let outcome = self.discovery.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(ips) => Some(Ok(ips)),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err(())),
        });
        let Some(outcome) = outcome else { return };
        self.discovery = None;
        let Ok(ips) = outcome else { return };
        let mut added: Vec<u8> = Vec::new();
        for ip in &ips {
            if self.catalog.mirrors.iter().any(|mirror| mirror.ip == *ip) {
                continue;
            }
            self.catalog.mirrors.push(catalog::Mirror::from_ip(*ip));
            added.push(*ip);
        }
        let mut saved: Vec<u8> = self.catalog.mirrors.iter().map(|mirror| mirror.ip).collect();
        saved.sort_unstable();
        saved.dedup();
        if let Ok(text) = serde_json::to_string(&saved)
            && let Err(error) = crate::settings::write_atomic(&self.data_dir.join("servers.json"), text.as_bytes()) {
                logging::error(format!("could not write servers.json: {error}"));
            }
        if !added.is_empty() {
            logging::info(format!("new DhakaFlix servers: {added:?}"));
            let names: Vec<String> = added.iter().map(|ip| format!("172.16.50.{ip}")).collect();
            self.set_toast(
                format!("New DhakaFlix server found: {}. Refresh library to add its titles.", names.join(", ")),
                false,
            );
        }
    }

    /// Applies previously scanned servers on top of the bundled snapshot.
    fn load_live_mirrors(&mut self) {
        for idx in 0..self.catalog.mirrors.len() {
            let Ok(mirror_idx) = u8::try_from(idx) else { break };
            let ip = self.catalog.mirrors.get(idx).map(|mirror| mirror.ip).unwrap_or(0);
            // New scans are saved per server IP. Older builds saved mirror_N.json
            // by index; it is still read once so existing caches keep working.
            let path = self.data_dir.join(format!("server_{ip}.json"));
            let legacy = self.data_dir.join(format!("mirror_{idx}.json"));
            let can_use_legacy = catalog::Mirror::KNOWN_IPS.get(idx).copied() == Some(ip);
            let text = std::fs::read_to_string(&path).or_else(|_| {
                if can_use_legacy { std::fs::read_to_string(&legacy) } else { Err(std::io::Error::other("no legacy file")) }
            });
            let Ok(text) = text else { continue };
            let Ok(mut titles) = serde_json::from_str::<Vec<Title>>(&text) else {
                logging::warn(format!("saved scan {} is unreadable; skipping", path.display()));
                continue;
            };
            if titles.is_empty() {
                continue;
            }
            for title in &mut titles {
                title.mirror = mirror_idx;
            }
            self.catalog.replace_mirror_titles(mirror_idx, titles);
        }
    }

    pub fn refresh_featured(&mut self) {
        self.featured = pick_featured(&self.catalog);
        self.home_documentaries = self
            .catalog
            .index
            .newest
            .iter()
            .filter_map(|&idx| self.catalog.titles.get(idx))
            .filter(|title| title.category == CategoryKind::Documentary)
            .map(|title| title.id)
            .take(14)
            .collect();
        self.browse_cache = None;
        if self.hero_index >= self.featured.len() {
            self.hero_index = 0;
        }
    }

    /// Recomputes the cached browse list only when kind, section or sort changes.
    pub fn ensure_browse_cache(&mut self, kind: BrowseKind) {
        let current = self.browse_cache.as_ref().is_some_and(|cache| {
            cache.kind == kind && cache.section == self.browse_section && cache.sort == self.browse_sort
        });
        if current {
            return;
        }
        let indices = self.title_ids_for_browse(kind);
        let ids = indices
            .iter()
            .filter_map(|&idx| self.catalog.titles.get(idx).map(|title| title.id))
            .collect();
        let sections = self.sections_for_browse(kind);
        self.browse_cache = Some(BrowseCache {
            kind,
            section: self.browse_section.clone(),
            sort: self.browse_sort,
            ids,
            sections,
        });
    }

    /// Refreshes the cached cover folder size at most every five seconds.
    pub fn refresh_cover_cache_bytes(&mut self, force: bool) {
        if !force && self.cover_cache_bytes_at.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.cover_cache_bytes = CoverService::disk_cache_bytes(&self.data_dir.join("covers"));
        let mut files = 0_usize;
        let mut bytes = 0_u64;
        for (idx, mirror) in self.catalog.mirrors.iter().enumerate() {
            let path = self.data_dir.join(format!("server_{}.json", mirror.ip));
            let legacy = self.data_dir.join(format!("mirror_{idx}.json"));
            let can_use_legacy = catalog::Mirror::KNOWN_IPS.get(idx).copied() == Some(mirror.ip);
            let path = if path.is_file() {
                path
            } else if can_use_legacy {
                legacy
            } else {
                continue;
            };
            if let Ok(meta) = std::fs::metadata(&path)
                && meta.is_file() {
                    files += 1;
                    bytes += meta.len();
                }
        }
        self.scan_summary = format!("{} saved server scans ({:.1} MB)", files, bytes as f64 / (1024.0 * 1024.0));
        self.cover_cache_bytes_at = Instant::now();
    }

    pub fn save_settings(&mut self) {
        self.settings.sanitize();
        if let Err(error) = self.settings.save(&self.data_dir) {
            logging::error(format!("could not save settings: {error}"));
            self.set_toast(format!("Could not save settings: {error}"), true);
        }
        self.settings_dirty = false;
        self.last_settings_save = Instant::now();
    }

    pub fn set_toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast { text: text.into(), error, created: Instant::now() });
    }

    /// Rebuilds the catalog in memory from the bundled folder tree and the
    /// saved server scans. With `clear_scans`, the saved scans are deleted first
    /// so the library returns to the bundled snapshot only.
    pub fn rebuild_library(&mut self, clear_scans: bool) {
        if self.scan.is_some() {
            self.cancel_scan();
            self.scan = None;
        }
        if clear_scans
            && let Ok(entries) = std::fs::read_dir(&self.data_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let is_scan = path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
                        (name.starts_with("server_") || name.starts_with("mirror_")) && name.ends_with(".json")
                    });
                    if path.is_file() && is_scan {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
        match load_catalog() {
            Ok(catalog) => {
                self.catalog = catalog;
                self.load_saved_servers();
                self.load_live_mirrors();
                self.refresh_featured();
                self.browse_cache = None;
                self.search_dirty = true;
                self.remote_search.clear();
                self.refresh_cover_cache_bytes(true);
                self.set_toast(
                    if clear_scans {
                        "Library cache cleared. Rebuilt from the bundled catalog.".to_owned()
                    } else {
                        "Catalog rebuilt from the bundled tree and saved scans.".to_owned()
                    },
                    false,
                );
            }
            Err(error) => self.set_toast(format!("Could not rebuild the catalog: {error}"), true),
        }
    }

    pub fn navigate(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        if self.page != Page::Home || page != Page::Home {
            self.history.push(self.page.clone());
            if self.history.len() > 24 {
                self.history.remove(0);
            }
        }
        self.browse_limit = 60;
        self.search_limit = 60;
        if page == Page::Settings {
            self.audio_devices_refreshed = false;
            self.cover_cache_bytes_at = Instant::now() - Duration::from_secs(10);
        }
        self.page = page;
    }

    pub fn go_back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.page = previous;
            self.browse_limit = 60;
            self.search_limit = 60;
        } else {
            self.page = Page::Home;
        }
    }

    pub fn open_title(&mut self, title_id: u64) {
        if self.catalog.title(title_id).is_none() {
            return;
        }
        self.detail_season = None;
        self.detail_query.clear();
        self.detail_page = 0;
        // Default to the season and page of the last played episode for series.
        if let Some(title) = self.catalog.title(title_id)
            && title.is_series() {
                if let Some(last_file) = self.settings.series_progress.get(&title_id).copied()
                    && let Some(file) = title.files.iter().find(|file| file.id == last_file) {
                        self.detail_season = file.info.season;
                    }
                if self.detail_season.is_none() {
                    self.detail_season = title.seasons.first().map(|season| season.number);
                }
                if let Some(last_file) = self.settings.series_progress.get(&title_id).copied()
                    && let Some(season) = self.detail_season.and_then(|number| title.season_of(number))
                    && let Some(index) = title.season_files(season).iter().position(|file| file.id == last_file)
                {
                    self.detail_page = index / EPISODE_PAGE_SIZE;
                }
            }
        self.navigate(Page::Title(title_id));
    }

    pub fn toggle_favorite(&mut self, title_id: u64) {
        self.settings.toggle_favorite(title_id);
        self.settings_dirty = true;
        let now_favorite = self.settings.is_favorite(title_id);
        self.set_toast(if now_favorite { "Saved to favorites" } else { "Removed from favorites" }, false);
    }

    pub fn title_ids_for_browse(&self, kind: BrowseKind) -> Vec<usize> {
        let mut ids: Vec<usize> = match kind {
            BrowseKind::Movies => self.catalog.index.movies.clone(),
            BrowseKind::Series => self
                .catalog
                .index
                .series
                .iter()
                .copied()
                .filter(|&idx| self.catalog.titles.get(idx).is_some_and(|t| t.category != CategoryKind::Anime))
                .collect(),
            BrowseKind::Anime => self.catalog.index.anime.clone(),
            BrowseKind::Animation => self.catalog.index.animation.clone(),
            BrowseKind::Documentaries => self.category_indices(CategoryKind::Documentary),
            BrowseKind::Shows => self.category_indices(CategoryKind::Shows),
            BrowseKind::All => self.catalog.index.newest.clone(),
        };
        if let Some(section) = &self.browse_section {
            ids.retain(|&idx| self.catalog.titles.get(idx).is_some_and(|t| &t.section == section));
        }
        match self.browse_sort {
            // Every index list is kept newest-first by Catalog::reindex.
            SortMode::Newest => {}
            SortMode::AtoZ => ids.sort_unstable_by(|&a, &b| {
                let (a, b) = (&self.catalog.titles[a], &self.catalog.titles[b]);
                a.sort_name.cmp(&b.sort_name)
            }),
            SortMode::Year => ids.sort_unstable_by(|&a, &b| {
                let (a, b) = (&self.catalog.titles[a], &self.catalog.titles[b]);
                b.year.cmp(&a.year).then_with(|| a.sort_name.cmp(&b.sort_name))
            }),
        }
        ids
    }

    fn category_indices(&self, category: CategoryKind) -> Vec<usize> {
        self.catalog
            .index
            .newest
            .iter()
            .copied()
            .filter(|&idx| self.catalog.titles.get(idx).is_some_and(|t| t.category == category))
            .collect()
    }

    pub fn sections_for_browse(&self, kind: BrowseKind) -> Vec<String> {
        let mut out: Vec<(String, usize)> = Vec::new();
        let base: Vec<usize> = match kind {
            BrowseKind::Movies => self.catalog.index.movies.clone(),
            BrowseKind::Series => self
                .catalog
                .index
                .series
                .iter()
                .copied()
                .filter(|&idx| self.catalog.titles.get(idx).is_some_and(|t| t.category != CategoryKind::Anime))
                .collect(),
            BrowseKind::Anime => self.catalog.index.anime.clone(),
            BrowseKind::Animation => self.catalog.index.animation.clone(),
            BrowseKind::Documentaries => self.category_indices(CategoryKind::Documentary),
            BrowseKind::Shows => self.category_indices(CategoryKind::Shows),
            BrowseKind::All => (0..self.catalog.titles.len()).collect(),
        };
        for idx in base {
            if let Some(title) = self.catalog.titles.get(idx) {
                if let Some((_, count)) = out.iter_mut().find(|(name, _)| name == &title.section) {
                    *count += 1;
                } else {
                    out.push((title.section.clone(), 1));
                }
            }
        }
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.into_iter().map(|(name, _)| name).collect()
    }

    /// Recomputes search results when the query changed.
    pub fn update_search(&mut self) {
        if !self.search_dirty {
            return;
        }
        self.search_dirty = false;
        self.search_limit = 60;
        let query = self.search_query.trim().to_owned();
        if query.is_empty() {
            self.search_results.clear();
            self.remote_search.clear();
        } else {
            self.search_results = self.catalog.search(&query, 400);
        }
    }

    /// Starts a debounced server search on the search page when needed.
    pub fn maybe_start_remote_search(&mut self) {
        let query = self.search_query.trim().to_owned();
        if query.chars().count() < 2 {
            self.remote_search.clear();
            return;
        }
        if !self.remote_search.should_start(&query) {
            return;
        }
        let wait = remote_search::debounce();
        let elapsed = self.search_edited_at.elapsed();
        if elapsed < wait {
            self.ctx.request_repaint_after(wait - elapsed);
            return;
        }
        let mirrors = self.catalog.mirrors.clone();
        self.remote_search.start(self.http.clone(), self.ctx.clone(), mirrors, &query);
    }

    /// Drains finished server searches and single-folder fetches.
    pub fn poll_remote_search(&mut self) {
        let remote_outcome = self.remote_search.poll();
        if let Some(Err(error)) = &remote_outcome {
            logging::warn(format!("server search failed: {error}"));
        }
        if let Some(Ok(mut results)) = remote_outcome {
            for result in &mut results {
                result.title_id = self
                    .catalog
                    .titles
                    .iter()
                    .find(|title| title.mirror == result.mirror && title.folder.eq_ignore_ascii_case(&result.folder))
                    .map(|title| title.id);
            }
            self.remote_search.results = results;
        }
        let outcome = self.remote_open.as_ref().map(|rx| rx.try_recv());
        match outcome {
            Some(Ok(Ok(title))) => {
                self.remote_open = None;
                self.remote_open_loading = false;
                self.remote_open_name = None;
                let id = title.id;
                let name = title.name.clone();
                self.catalog.upsert_title(title);
                self.refresh_featured();
                self.set_toast(format!("Opened {name} from the server"), false);
                self.open_title(id);
            }
            Some(Ok(Err(error))) => {
                self.remote_open = None;
                self.remote_open_loading = false;
                self.remote_open_name = None;
                self.set_toast(format!("Could not open online result: {error}"), true);
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.remote_open = None;
                self.remote_open_loading = false;
                self.remote_open_name = None;
            }
            _ => {}
        }
    }

    /// Opens an online search result, fetching the folder on first use.
    pub fn open_remote_result(&mut self, index: usize) {
        let Some(result) = self.remote_search.results.get(index).cloned() else { return };
        if let Some(id) = result.title_id {
            self.open_title(id);
            return;
        }
        if self.remote_open_loading {
            return;
        }
        let mirror_idx = result.mirror;
        let Some(mirror) = self.catalog.mirrors.get(usize::from(mirror_idx)).cloned() else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        self.remote_open = Some(rx);
        self.remote_open_loading = true;
        self.remote_open_name = Some(result.name.clone());
        let http = self.http.clone();
        let ctx = self.ctx.clone();
        let folder = result.folder;
        let _ = std::thread::Builder::new().name("remote-title".to_owned()).spawn(move || {
            let outcome = scanner::fetch_remote_title(&mirror, mirror_idx, &folder, &http);
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
    }

    // ---- playback orchestration ---------------------------------------------------------

    pub fn ensure_player(&mut self) -> Result<(), String> {
        if self.player.is_some() {
            return Ok(());
        }
        let fonts_dir = self.fonts_dir.clone();
        match Player::new(
            &self.ctx,
            &self.net_config,
            self.settings.hardware_decode,
            &self.settings.sub_style,
            Some(&fonts_dir),
        ) {
            Ok(player) => {
                self.audio_devices = player.audio_devices();
                self.player = Some(player);
                self.audio_devices_refreshed = true;
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn start_playback(&mut self, title_id: u64, file_id: u64, start_secs: Option<f64>) {
        self.persist_current_progress();
        self.apply_player_settings();
        let Some((url, title_name, episode, series)) = self.playback_info(title_id, file_id) else { return };

        if let Err(error) = self.ensure_player() {
            logging::error(format!("player startup failed: {error}"));
            self.player_error = Some(error.clone());
            self.now_playing = Some(NowPlaying { title_id, file_id, title_name, episode, series });
            self.player_ui = PlayerUiState::default();
            return;
        }
        self.player_error = None;
        self.apply_player_settings();
        let profile = self.http.profile();
        if let Some(player) = self.player.as_mut() {
            player.apply_network_profile(&profile);
        }
        let start = start_secs.or_else(|| {
            self.settings.remember_position.then(|| self.settings.progress.get(&file_id).copied()).flatten()
        });
        let start = start.filter(|secs| *secs > 5.0);
        if let Some(player) = self.player.as_mut()
            && let Err(error) = player.load(&url, start) {
                logging::error(format!("could not open {url}: {error}"));
            }
        self.now_playing = Some(NowPlaying { title_id, file_id, title_name, episode, series });
        self.covers.set_paused(true);
        self.settings.touch_recent(title_id);
        self.settings.series_progress.insert(title_id, file_id);
        self.settings_dirty = true;
        self.player_ui = PlayerUiState::default();
        self.player_ui.controls_until = Some(Instant::now() + Duration::from_secs(4));
        self.last_progress_tick = Instant::now();
    }

    /// Resolves the stream URL from the server that owns the title. Each
    /// DhakaFlix server hosts its own category family, so the URL is taken from
    /// the title itself instead of a global server choice.
    fn playback_info(&self, title_id: u64, file_id: u64) -> Option<(String, String, String, bool)> {
        let title = self.catalog.title(title_id)?;
        let file = title.files.iter().find(|file| file.id == file_id)?;
        let episode = if title.is_series() { title.episode_heading(file) } else { String::new() };
        Some((file.url.clone(), title.name.clone(), episode, title.is_series()))
    }

    /// Reads the VLC audio output list. Creates the player when it is not open
    /// yet so Settings can list devices before the first video.
    pub fn refresh_audio_devices(&mut self) {
        if self.player.is_none() {
            let _ = self.ensure_player();
        }
        if let Some(player) = self.player.as_ref() {
            self.audio_devices = player.audio_devices();
        } else {
            self.audio_devices.clear();
        }
        self.audio_devices_refreshed = true;
    }

    fn apply_player_settings(&mut self) {
        // A saved output device can disappear (unplugged earphones). Fall back to
        // the system default so playback never goes silent.
        if !self.settings.audio_device.is_empty()
            && !self.audio_devices.is_empty()
            && !self.audio_devices.iter().any(|device| device.name == self.settings.audio_device) {
                self.settings.audio_device.clear();
                self.settings_dirty = true;
            }
        if let Some(player) = self.player.as_mut() {
            player.set_volume(self.settings.volume);
            player.set_muted(false);
            player.set_speed(self.settings.speed);
            player.set_hardware_decode(self.settings.hardware_decode);
            player.set_audio_device(&self.settings.audio_device);
            player.set_sub_style(self.settings.sub_style.clone());
            player.set_sub_visible(self.settings.subtitles_enabled);
        }
    }

    /// Applies a Hardware decoding switch change to the running stream.
    pub fn apply_hardware_decode_change(&mut self) {
        let enabled = self.settings.hardware_decode;
        if let Some(player) = self.player.as_mut() {
            player.set_hardware_decode(enabled);
        }
        logging::info(format!("hardware decoding set to {enabled}"));
        let Some(now) = self.now_playing.clone() else { return };
        let Some(position) = self.player.as_ref().and_then(|player| {
            let state = player.state();
            state.loaded.then_some(state.position)
        }) else {
            return;
        };
        self.start_playback(now.title_id, now.file_id, Some(position));
    }

    /// Applies a video cache size change to the HTTP profile and running player.
    pub fn apply_video_cache_change(&mut self) {
        self.net_config.video_cache_mb = self.settings.video_cache_mb;
        self.http.set_config(self.net_config.clone());
        if let Some(player) = self.player.as_mut() {
            player.apply_network_profile(&self.http.profile());
        }
    }

    /// Returns `(title_id, file_id)` of the next episode, if any.
    pub fn next_episode(&self) -> Option<(u64, u64)> {
        let now = self.now_playing.as_ref()?;
        let title = self.catalog.title(now.title_id)?;
        let index = title.files.iter().position(|file| file.id == now.file_id)?;
        let next = title.files.get(index + 1)?;
        Some((now.title_id, next.id))
    }

    /// Saves the current position for the playing file to settings.
    pub fn persist_current_progress(&mut self) {
        let Some(now) = self.now_playing.as_ref() else { return };
        let Some(player) = self.player.as_ref() else { return };
        let state = player.state();
        if !state.loaded || state.duration <= 0.0 || state.position <= 0.0 {
            return;
        }
        let file_id = now.file_id;
        if state.position >= 5.0 && state.position < state.duration - 15.0 {
            self.settings.progress.insert(file_id, state.position);
        } else if state.position >= state.duration - 15.0 {
            self.settings.progress.remove(&file_id);
        }
        self.settings_dirty = true;
    }

    /// File to play and resume position for a title's primary Play button.
    #[must_use]
    pub fn play_target_for(&self, title_id: u64) -> Option<(u64, Option<f64>)> {
        let title = self.catalog.title(title_id)?;
        let first = title.files.first()?;
        if title.is_series() {
            if let Some(last_id) = self.settings.series_progress.get(&title_id)
                && let Some(index) = title.files.iter().position(|file| file.id == *last_id) {
                    let next = title.files.get(index + 1).unwrap_or(&title.files[index]);
                    let start = if next.id == *last_id { self.resume_secs(next.id) } else { None };
                    return Some((next.id, start));
                }
            Some((first.id, None))
        } else {
            Some((first.id, self.resume_secs(first.id)))
        }
    }

    #[must_use]
    pub fn resume_secs(&self, file_id: u64) -> Option<f64> {
        if !self.settings.remember_position {
            return None;
        }
        self.settings.progress.get(&file_id).copied().filter(|secs| *secs > 5.0)
    }

    pub fn close_player(&mut self) {
        self.persist_current_progress();
        if let Some(player) = self.player.as_mut() {
            player.stop();
        }
        self.covers.set_paused(false);
        if self.player_ui.fullscreen {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.now_playing = None;
        self.player_ui = PlayerUiState::default();
        self.save_settings();
    }

    /// Polls VLC, applies language preferences and handles end-of-file.
    pub fn player_tick(&mut self) {
        let Some(player) = self.player.as_mut() else { return };
        player.pump_events();
        let state = player.state().clone();
        // Video frames wake the UI from the VLC display callback. This timer is
        // only needed while playback is active or loading, never when idle.
        if state.loading || state.paused_for_cache || state.seeking || (state.loaded && !state.pause) {
            self.ctx.request_repaint_after(Duration::from_millis(250));
        }
        if state.loaded && !self.player_ui.prefs_applied {
            if !self.settings.audio_language.is_empty() {
                let wanted = self.settings.audio_language.clone();
                let found = player
                    .audio_tracks()
                    .find(|track| track.language_name().as_deref() == Some(wanted.as_str()))
                    .map(|track| track.id);
                if let Some(id) = found {
                    player.select_audio(Some(id));
                }
            }
            if self.settings.subtitles_enabled {
                if !self.settings.subtitle_language.is_empty() {
                    let wanted = self.settings.subtitle_language.clone();
                    let found = player
                        .subtitle_tracks()
                        .find(|track| track.language_name().as_deref() == Some(wanted.as_str()))
                        .map(|track| track.id);
                    if let Some(id) = found {
                        player.select_subtitle(Some(id));
                    }
                }
                player.set_sub_visible(true);
            } else {
                player.set_sub_visible(false);
            }
            self.player_ui.prefs_applied = true;
        }
        if self.last_progress_tick.elapsed() >= Duration::from_secs(2) {
            self.last_progress_tick = Instant::now();
            self.persist_current_progress();
        }
        let end = state.ended.clone().or_else(|| {
            (state.eof_reached && !state.loading).then_some(EndInfo { reason: EndReason::Eof, error: None })
        });
        if let Some(end) = end
            && !self.player_ui.handled_end {
                self.player_ui.handled_end = true;
                match end.reason {
                    EndReason::Eof => {
                        if let Some(now) = self.now_playing.as_ref() {
                            logging::info(format!(
                                "playback ended: {} [{} hwdec={} dropped={}]",
                                now.title_name, state.video_codec, state.hwdec_current, state.frame_drop_count
                            ));
                            let file_id = now.file_id;
                            self.settings.progress.remove(&file_id);
                            self.settings_dirty = true;
                        }
                        if self.settings.auto_next
                            && let Some((title_id, file_id)) = self.next_episode() {
                                self.start_playback(title_id, file_id, None);
                            }
                    }
                    EndReason::Error => {
                        let message = end.error.clone().unwrap_or_else(|| "unknown playback error".to_owned());
                        logging::error(format!("playback failed: {message}"));
                        if let Some(now) = self.now_playing.as_ref() {
                            let file_id = now.file_id;
                            self.settings.progress.remove(&file_id);
                            self.settings_dirty = true;
                        }
                    }
                    EndReason::Stopped | EndReason::Quit | EndReason::Redirect | EndReason::Unknown => {}
                }
            }
    }

    // ---- live mirror refresh -------------------------------------------------------------

    fn begin_scan(&self, mirror_idx: u8, mirror: catalog::Mirror, workers: usize) -> MirrorScan {
        let mirror_ip = mirror.ip;
        let cache_path = Some(self.data_dir.join(format!("server_{mirror_ip}.json")));
        MirrorScan {
            mirror_idx,
            mirror_label: mirror.label.clone(),
            handle: scanner::scan_mirror(mirror, mirror_idx, self.http.clone(), workers, cache_path),
            progress: ScanProgress::default(),
        }
    }

    pub fn start_scan(&mut self) {
        if self.scan.is_some() {
            return;
        }
        // Split the link's worker budget across a small number of servers.
        let workers = (self.http.profile().scan_workers / 2).clamp(1, 3);
        let mut pending = VecDeque::new();
        for (idx, mirror) in self.catalog.mirrors.iter().enumerate() {
            let Ok(mirror_idx) = u8::try_from(idx) else { break };
            pending.push_back((mirror_idx, mirror.ip, mirror.label.clone(), mirror.clone()));
        }
        let total_servers = pending.len();
        if total_servers == 0 {
            return;
        }
        let mut scans = Vec::with_capacity(MAX_PARALLEL_SCANS);
        while scans.len() < MAX_PARALLEL_SCANS {
            let Some((mirror_idx, _ip, _label, mirror)) = pending.pop_front() else { break };
            scans.push(self.begin_scan(mirror_idx, mirror, workers));
        }
        logging::info(format!("library refresh started for {total_servers} servers"));
        self.scan = Some(ScanJob {
            total_servers,
            mirrors: scans,
            pending,
            workers,
            started: Instant::now(),
            updated_titles: 0,
            finished_servers: 0,
            skipped_servers: 0,
            cancelled: false,
            last_error: None,
        });
    }

    pub fn cancel_scan(&mut self) {
        if let Some(job) = self.scan.as_mut() {
            job.cancelled = true;
            job.pending.clear();
            for scan in &job.mirrors {
                scan.handle.cancel();
            }
        }
    }

    fn note_scan_skip(&mut self, message: String) {
        if let Some(job) = self.scan.as_mut() {
            job.skipped_servers += 1;
            if job.last_error.is_none() {
                job.last_error = Some(message);
            }
        }
    }

    pub fn drain_scan_updates(&mut self) {
        let removed = {
            let Some(job) = self.scan.as_mut() else { return };
            let mut finished: Vec<(usize, ScanFinish)> = Vec::new();
            for (index, scan) in job.mirrors.iter_mut().enumerate() {
                loop {
                    match scan.handle.updates.try_recv() {
                        Ok(ScanUpdate::Progress(progress)) => scan.progress = progress,
                        Ok(ScanUpdate::Finished { titles, elapsed, errors, dirs_scanned }) => {
                            finished.push((index, ScanFinish::Titles { titles, elapsed, errors, dirs_scanned }));
                            break;
                        }
                        Ok(ScanUpdate::Failed(message)) => {
                            finished.push((index, ScanFinish::Failed(message)));
                            break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            finished.push((index, ScanFinish::Failed("Scan stopped unexpectedly".to_owned())));
                            break;
                        }
                    }
                }
            }
            if finished.is_empty() {
                return;
            }
            finished.sort_by_key(|a| std::cmp::Reverse(a.0));
            let mut removed = Vec::with_capacity(finished.len());
            for (index, outcome) in finished {
                if index < job.mirrors.len() {
                    let scan = job.mirrors.remove(index);
                    removed.push((scan.mirror_idx, scan.mirror_label, outcome));
                }
            }
            if !job.cancelled {
                let data_dir = self.data_dir.clone();
                let http = self.http.clone();
                while job.mirrors.len() < MAX_PARALLEL_SCANS {
                    let Some((mirror_idx, ip, label, mirror)) = job.pending.pop_front() else { break };
                    let cache_path = Some(data_dir.join(format!("server_{ip}.json")));
                    job.mirrors.push(MirrorScan {
                        mirror_idx,
                        mirror_label: label,
                        handle: scanner::scan_mirror(mirror, mirror_idx, http.clone(), job.workers, cache_path),
                        progress: ScanProgress::default(),
                    });
                }
            }
            removed
        };
        let mut applied: Vec<(u8, Vec<Title>)> = Vec::new();
        for (mirror_idx, label, outcome) in removed {
            match outcome {
                ScanFinish::Titles { titles, elapsed, errors, dirs_scanned } => {
                    let count = titles.len();
                    if count == 0 {
                        self.note_scan_skip(format!("{label}: no video files were found"));
                        continue;
                    }
                    applied.push((mirror_idx, titles));
                    if let Some(job) = self.scan.as_mut() {
                        job.updated_titles += count;
                        job.finished_servers += 1;
                        if errors > 0 {
                            job.last_error = Some(format!(
                                "{label}: {errors} folders could not be read ({:.1}s, {dirs_scanned} folders scanned)",
                                elapsed.as_secs_f32()
                            ));
                            logging::warn(format!(
                                "scan {label}: {errors} folder errors in {:.1}s",
                                elapsed.as_secs_f32()
                            ));
                        }
                    }
                }
                ScanFinish::Failed(message) => {
                    if message.starts_with("Scan cancelled") {
                        if let Some(job) = self.scan.as_mut() {
                            job.cancelled = true;
                        }
                    } else {
                        logging::warn(format!("scan {label} failed: {message}"));
                        self.note_scan_skip(format!("{label}: {message}"));
                    }
                }
            }
        }
        if !applied.is_empty() {
            self.catalog.replace_mirrors_titles(applied);
            self.refresh_featured();
            self.search_dirty = true;
        }
        let done = self.scan.as_ref().is_some_and(|job| job.mirrors.is_empty() && job.pending.is_empty());
        if !done {
            return;
        }
        let Some(job) = self.scan.take() else { return };
        self.refresh_cover_cache_bytes(true);
        let seconds = job.started.elapsed().as_secs_f32();
        logging::info(format!(
            "library refresh finished: {} titles from {} servers, {} skipped in {:.1}s",
            job.updated_titles, job.total_servers, job.skipped_servers, seconds
        ));
        if job.cancelled && job.updated_titles == 0 {
            self.set_toast("Library refresh cancelled", false);
        } else if job.updated_titles == 0 {
            let detail = job.last_error.unwrap_or_else(|| "no server returned titles".to_owned());
            self.set_toast(format!("Refresh failed: {detail}"), true);
        } else {
            let skipped = if job.skipped_servers > 0 {
                format!(" · {} servers skipped", job.skipped_servers)
            } else {
                String::new()
            };
            let note = if job.skipped_servers > 0 {
                job.last_error.map(|error| format!(" · {error}")).unwrap_or_default()
            } else {
                String::new()
            };
            let completed = job.total_servers.saturating_sub(job.skipped_servers);
            self.set_toast(
                format!(
                    "Library refreshed: {} titles from {completed}/{} servers in {seconds:.1}s{skipped}{note}",
                    job.updated_titles, job.total_servers
                ),
                false,
            );
        }
    }

    // ---- shared card ---------------------------------------------------------------

    /// Draws a poster card; returns true when it was clicked.
    pub fn title_card(&mut self, ui: &mut Ui, title_id: u64, width: f32) -> bool {
        let Some(title) = self.catalog.title(title_id) else { return false };
        let poster_h = (width * 1.46).round();
        let total = vec2(width, poster_h + 48.0);
        let (rect, response) = ui.allocate_exact_size(total, Sense::click());
        let poster = egui::Rect::from_min_size(rect.min, vec2(width, poster_h));
        widgets::paint_poster(ui, poster, title, &mut self.covers, 14);
        let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
        let resume = if title.is_series() {
            self.settings
                .series_progress
                .get(&title.id)
                .and_then(|file_id| self.settings.progress.get(file_id))
                .copied()
        } else {
            title.primary_file().and_then(|file| self.settings.progress.get(&file.id)).copied()
        };
        let painter = ui.painter();
        painter.rect_stroke(
            poster,
            CornerRadius::same(14),
            Stroke::new(1.0, theme::alpha(Color32::WHITE, 0.07)),
            StrokeKind::Inside,
        );
        if hover > 0.01 {
            painter.rect_filled(poster, CornerRadius::same(14), theme::alpha(theme::INK, 0.34 * hover));
            let center = poster.center();
            painter.circle_filled(center, 22.0, theme::alpha(theme::ACCENT, hover));
            icons::paint(
                painter,
                egui::Rect::from_center_size(center + vec2(1.5, 0.0), Vec2::splat(18.0)),
                Icon::Play,
                theme::alpha(theme::ACCENT_INK, hover),
            );
        }
        if let Some(position) = resume.filter(|position| *position > 8.0) {
            let label = format!("Resume {}", widgets::format_time(position));
            let galley = painter.layout_no_wrap(label, theme::semi(11.0), theme::TEXT);
            let badge = egui::Rect::from_min_size(
                pos2(poster.left() + 8.0, poster.bottom() - galley.size().y - 18.0),
                galley.size() + vec2(14.0, 8.0),
            );
            painter.rect_filled(badge, CornerRadius::same(8), theme::alpha(theme::INK, 0.82));
            painter.galley(pos2(badge.left() + 7.0, badge.top() + 4.0), galley, theme::TEXT);
        }

        let max_chars = ((width - 4.0) / 7.2).round().clamp(10.0, 32.0) as usize;
        let name = clip_text(&title.name, max_chars);
        let meta = card_meta(title);
        let painter = ui.painter();
        painter.text(
            pos2(rect.left(), poster.bottom() + 8.0),
            Align2::LEFT_TOP,
            name,
            theme::display_soft(15.0),
            theme::alpha(theme::TEXT, 0.96),
        );
        painter.text(pos2(rect.left(), poster.bottom() + 28.0), Align2::LEFT_TOP, meta, theme::body(12.0), theme::MUTED);
        let clicked = response.clicked();
        let _ = response.on_hover_cursor(CursorIcon::PointingHand);
        clicked
    }

    // ---- shell ------------------------------------------------------------------------

    fn ui_sidebar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            let (logo_rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            ui.painter().rect_filled(logo_rect, CornerRadius::same(10), theme::ACCENT);
            icons::paint(ui.painter(), egui::Rect::from_center_size(logo_rect.center() + vec2(1.5, 0.0), Vec2::splat(19.0)), Icon::Play, theme::ACCENT_INK);
            ui.add_space(2.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(RichText::new("Dhaka").font(theme::display(23.0)).color(theme::TEXT));
            ui.label(RichText::new("Flix").font(theme::display(23.0)).color(theme::ACCENT));
        });
        ui.add_space(4.0);
        ui.label(RichText::new("BDIX cinema, played natively").font(theme::body(11.5)).color(theme::FAINT));
        ui.add_space(16.0);

        let nav = [
            (Page::Home, Icon::Home, "Home", None),
            (Page::Search, Icon::Search, "Search", None),
            (Page::Favorites, Icon::Check, "Favorites", Some(self.settings.favorites.len())),
        ];
        for (page, icon, label, count) in nav {
            if self.nav_item(ui, icon, label, self.page == page, count).clicked() {
                self.navigate(page);
            }
        }
        let bottom_height = 190.0;
        let body_height = (ui.available_height() - bottom_height).max(110.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), body_height), Layout::top_down(Align::Min), |ui| {
            ScrollArea::vertical().id_salt("sidebar_nav").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(4.0);
                ui.label(RichText::new("Browse").font(theme::medium(11.5)).color(theme::FAINT));
                ui.add_space(2.0);
                for kind in BrowseKind::ALL {
                    let active = self.page == Page::Browse(kind);
                    if self.nav_item(ui, kind.icon(), kind.label(), active, None).clicked() {
                        self.browse_kind = kind;
                        self.browse_section = None;
                        self.browse_limit = 60;
                        self.navigate(Page::Browse(kind));
                    }
                }
                ui.add_space(4.0);
            });
        });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let active = self.page == Page::Settings;
            if self.nav_item(ui, Icon::Sliders, "Settings", active, None).clicked() {
                self.navigate(Page::Settings);
            }
            ui.add_space(4.0);
            self.library_card(ui);
        });
    }

    fn nav_item(&mut self, ui: &mut Ui, icon: Icon, label: &str, active: bool, count: Option<usize>) -> egui::Response {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
        let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
        let rounding = CornerRadius::same(10);
        let bg = if active {
            theme::SURFACE_2
        } else if hover > 0.01 {
            theme::alpha(theme::SURFACE, hover)
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, rounding, bg);
        }
        if active {
            let bar = egui::Rect::from_min_size(pos2(rect.left() + 1.0, rect.center().y - 8.0), vec2(3.0, 16.0));
            ui.painter().rect_filled(bar, CornerRadius::same(2), theme::ACCENT);
        }
        let fg = if active { theme::TEXT } else { widgets::mix(theme::MUTED, theme::TEXT, hover) };
        let icon_color = if active { theme::ACCENT } else { fg };
        icons::paint(ui.painter(), egui::Rect::from_min_size(pos2(rect.left() + 13.0, rect.center().y - 8.5), Vec2::splat(17.0)), icon, icon_color);
        ui.painter().text(
            pos2(rect.left() + 40.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            if active { theme::semi(14.0) } else { theme::medium(14.0) },
            fg,
        );
        if let Some(count) = count
            && count > 0 {
                ui.painter().text(
                    pos2(rect.right() - 10.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    theme::body(11.5),
                    theme::FAINT,
                );
            }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
        response.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn library_card(&mut self, ui: &mut Ui) {
        let health = self.http.health();
        let color = quality_color(health.quality);
        let title_count = self.catalog.titles.len();
        let server_count = self.catalog.mirrors.len();
        let scanning = self.scan.as_ref().map(|job| {
            let done = job.total_servers.saturating_sub(job.mirrors.len() + job.pending.len());
            format!("{} of {} servers", done.min(job.total_servers), job.total_servers)
        });
        let frame = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Library").font(theme::medium(11.5)).color(theme::FAINT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, color);
                    ui.label(RichText::new(health.quality.label()).font(theme::semi(11.0)).color(color));
                });
            });
            ui.label(RichText::new(format!("{title_count} titles")).font(theme::display_soft(16.0)).color(theme::TEXT));
            ui.label(
                RichText::new(match &scanning {
                    Some(progress) => format!("Refreshing {progress}…"),
                    None => format!("{server_count} BDIX servers, routed automatically"),
                })
                .font(theme::body(11.0))
                .color(theme::FAINT),
            );
            ui.add_space(6.0);
            let response = ui.add_enabled_ui(scanning.is_none(), |ui| {
                widgets::button_icon(ui, Some(Icon::Refresh), if scanning.is_some() { "Refreshing…" } else { "Refresh library" }, ButtonKind::Secondary)
            });
            if response.inner.clicked() {
                self.start_scan();
            }
        });
    }

    fn build_sidebar(&mut self, ui: &mut Ui) {
        self.ui_sidebar(ui);
    }

    fn ui_page(&mut self, ui: &mut Ui) {
        self.ui_topbar(ui);
        ui.add_space(12.0);
        match self.page.clone() {
            Page::Home => self.ui_home(ui),
            Page::Search => self.ui_search(ui),
            Page::Favorites => self.ui_favorites(ui),
            Page::Browse(kind) => self.ui_browse(ui, kind),
            Page::Settings => self.ui_settings(ui),
            Page::Title(id) => self.ui_detail(ui, id),
        }
    }

    /// Persistent search row at the top of every library page. Keeping it
    /// outside the page switch means focus survives when typing starts a search.
    fn ui_topbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let health = self.http.health();
            let color = quality_color(health.quality);
            let (dot, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, color);
            ui.label(RichText::new(format!("BDIX · {}", health.quality.label())).font(theme::medium(12.5)).color(theme::MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let width = (ui.available_width() - 8.0).clamp(220.0, 460.0);
                let response = widgets::search_field(ui, &mut self.search_query, width, "Search films, series, anime…");
                if response.changed() {
                    self.search_dirty = true;
                    self.search_edited_at = Instant::now();
                    self.search_limit = 60;
                    if self.page != Page::Search {
                        if self.page != Page::Home {
                            self.history.push(self.page.clone());
                            if self.history.len() > 24 {
                                self.history.remove(0);
                            }
                        }
                        self.page = Page::Search;
                    }
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let query = self.search_query.trim().to_owned();
                    self.settings.remember_search(&query);
                    self.settings_dirty = true;
                    self.search_edited_at = Instant::now() - Duration::from_secs(1);
                }
            });
        });
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.as_ref() else { return };
        if toast.created.elapsed() > Duration::from_secs(5) {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        let color = if toast.error { theme::DANGER } else { theme::GOOD };
        let frame = Frame::new()
            .fill(theme::SURFACE_3)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 10))
            .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: theme::alpha(theme::BLACK, 0.5) });
        egui::Area::new(egui::Id::unique("dhakaflix_toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-22.0, -22.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        icons::paint(ui.painter(), rect, if toast.error { Icon::Info } else { Icon::Check }, color);
                        ui.label(RichText::new(clip_text(&toast.text, 110)).font(theme::medium(13.0)).color(theme::TEXT));
                    });
                });
            });
    }

    /// Credits dialog shown once on first open. It names the author, links the
    /// GitHub repository and the donation page, and saves the seen flag on close.
    fn ui_first_run(&mut self, ctx: &egui::Context) {
        if self.settings.credits_seen {
            return;
        }
        let frame = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::same(26))
            .shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: theme::alpha(theme::BLACK, 0.6) });
        let mut open_repo = false;
        let mut open_donate = false;
        let mut dismiss = false;
        let modal = egui::Modal::new(egui::Id::unique("dhakaflix_first_run")).frame(frame).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.horizontal(|ui| {
                brand_tile(ui, 54.0);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("DhakaFlix").font(theme::display(28.0)).color(theme::TEXT));
                    ui.label(
                        RichText::new(format!("Version {} · Made by nexverse404", env!("CARGO_PKG_VERSION")))
                            .font(theme::medium(12.5))
                            .color(theme::MUTED),
                    );
                });
            });
            ui.add_space(14.0);
            ui.label(
                RichText::new("A native desktop client for the DhakaFlix BDIX library. Playback is powered by VLC (LibVLC); the interface is built in Rust with egui.")
                    .font(theme::body(13.5))
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("DhakaFlix is free and open source under GPL-3.0-or-later. Source code, release notes and the issue tracker live on GitHub. You can support development through the donation page.")
                    .font(theme::body(12.5))
                    .color(theme::MUTED),
            );
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::button_icon(ui, Some(Icon::Info), "GitHub repository", ButtonKind::Secondary).clicked() {
                    open_repo = true;
                }
                if widgets::button(ui, "Support DhakaFlix", ButtonKind::Secondary).clicked() {
                    open_donate = true;
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(REPO_URL).font(theme::body(12.0)).color(theme::FAINT));
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, "Continue", ButtonKind::Primary).clicked() {
                    dismiss = true;
                }
            });
        });
        if modal.should_close() {
            dismiss = true;
        }
        if open_repo {
            ctx.open_url(egui::OpenUrl::new_tab(REPO_URL));
        }
        if open_donate {
            ctx.open_url(egui::OpenUrl::new_tab(DONATE_URL));
        }
        if dismiss {
            self.settings.credits_seen = true;
            self.save_settings();
        }
    }

    fn ui_scan_modal(&mut self, ctx: &egui::Context) {
        let Some(job) = self.scan.as_ref() else { return };
        let elapsed = job.started.elapsed().as_secs_f32();
        let total_servers = job.total_servers;
        let done_servers = total_servers.saturating_sub(job.mirrors.len() + job.pending.len());
        let mut dirs_scanned = 0_usize;
        let mut dirs_queued = 0_usize;
        let mut files_found = 0_usize;
        let mut errors = 0_usize;
        let mut current = String::new();
        for scan in &job.mirrors {
            dirs_scanned += scan.progress.dirs_scanned;
            dirs_queued += scan.progress.dirs_queued;
            files_found += scan.progress.files_found;
            errors += scan.progress.errors;
            if !scan.progress.current.is_empty() {
                current = format!("{} · {}", scan.mirror_label, scan.progress.current);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("dhakaflix_scan_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let frame = Frame::new()
                    .fill(theme::SURFACE)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(24))
                    .shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: theme::alpha(theme::BLACK, 0.6) });
                frame.show(ui, |ui| {
                    ui.set_width(470.0);
                    ui.label(RichText::new("Refreshing library").font(theme::display_soft(22.0)).color(theme::TEXT));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Reading folder listings from {total_servers} BDIX servers over HTTP. {done_servers} of {total_servers} finished. This can take a few minutes on a slow link."
                        ))
                        .font(theme::body(13.0))
                        .color(theme::MUTED),
                    );
                    ui.add_space(16.0);
                    let bar = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 6.0));
                    ui.painter().rect_filled(bar, CornerRadius::same(3), theme::SURFACE_3);
                    let activity = (elapsed * 0.45).sin() * 0.5 + 0.5;
                    let fill_w = 70.0 + activity * (bar.width() - 90.0);
                    let fill = egui::Rect::from_min_size(bar.min, vec2(fill_w, bar.height()));
                    ui.painter().rect_filled(fill, CornerRadius::same(3), theme::ACCENT);
                    ui.allocate_space(vec2(ui.available_width(), 8.0));
                    ui.label(
                        RichText::new(format!(
                            "{dirs_scanned} folders read · {dirs_queued} waiting · {files_found} video files found",
                        ))
                        .font(theme::semi(13.0))
                        .color(theme::TEXT),
                    );
                    ui.label(RichText::new(clip_text(&current, 60)).font(theme::body(12.0)).color(theme::FAINT));
                    if errors > 0 {
                        ui.label(RichText::new(format!("{errors} folders could not be read")).font(theme::body(12.0)).color(theme::WARN));
                    }
                    ui.add_space(16.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, "Cancel scan", ButtonKind::Secondary).clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if cancel {
            self.cancel_scan();
        }
    }

    /// Top warning banner shown on library pages when the link degrades.
    pub(crate) fn connection_banner(&mut self, ui: &mut Ui) {
        let health = self.http.health();
        if !self.settings.warn_slow || !health.quality.is_problem() || health.sample_count == 0 {
            return;
        }
        let color = quality_color(health.quality);
        let frame = Frame::new()
            .fill(theme::alpha(color, 0.10))
            .stroke(Stroke::new(1.0, theme::alpha(color, 0.35)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 10));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                icons::paint(ui.painter(), rect, if health.quality == LinkQuality::Offline { Icon::WifiOff } else { Icon::Wifi }, color);
                ui.vertical(|ui| {
                    ui.label(RichText::new(health.quality.headline()).font(theme::semi(13.0)).color(color));
                    let detail = match &health.last_error {
                        Some(error) if health.quality == LinkQuality::Offline => format!("{} · {}", health.quality.advice(), error),
                        _ => health.quality.advice().to_owned(),
                    };
                    ui.label(RichText::new(detail).font(theme::body(12.0)).color(theme::MUTED));
                });
            });
        });
        ui.add_space(12.0);
    }

    fn ui_favorites(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("favorites_page").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Favorites").font(theme::display(32.0)).color(theme::TEXT));
                ui.add_space(4.0);
                ui.label(RichText::new(self.settings.favorites.len().to_string()).font(theme::medium(14.0)).color(theme::FAINT));
            });
            ui.label(RichText::new("Titles you saved for later.").font(theme::body(13.5)).color(theme::MUTED));
            ui.add_space(16.0);
            self.connection_banner(ui);
            let ids: Vec<u64> = self.settings.favorites.iter().copied().filter(|&id| self.catalog.title(id).is_some()).collect();
            if ids.is_empty() {
                widgets::empty_state(ui, Icon::Check, "Nothing saved yet", "Open a title and choose Save to add it here.");
                return;
            }
            let mut clicked = None;
            self.title_grid(ui, &ids, "favorites_grid", &mut clicked);
            if let Some(id) = clicked {
                self.open_title(id);
            }
        });
    }

    /// Shared responsive poster grid with a “Show more” pager.
    pub fn title_grid(&mut self, ui: &mut Ui, ids: &[u64], _salt: &str, clicked: &mut Option<u64>) {
        let width = ui.available_width();
        let gap = 16.0;
        let target = if width < 520.0 { 140.0 } else { 168.0 };
        let columns = (((width + gap) / (target + gap)).floor() as usize).clamp(2, 10);
        let card_w = ((width - gap * (columns as f32 - 1.0)) / columns as f32).floor().max(120.0);
        let mut index = 0_usize;
        while index < ids.len() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for offset in 0..columns {
                    let Some(id) = ids.get(index + offset) else { break };
                    if self.title_card(ui, *id, card_w) {
                        *clicked = Some(*id);
                    }
                }
            });
            index += columns;
            ui.add_space(6.0);
        }
    }

    /// A horizontal shelf of poster cards with an optional “See all” link.
    pub fn shelf(&mut self, ui: &mut Ui, title: &str, ids: &[u64], salt: &str, see_all: Option<BrowseKind>) {
        let action = see_all.map(|_| "See all");
        if widgets::section_heading(ui, title, Some(ids.len()), action)
            && let Some(kind) = see_all {
                self.browse_kind = kind;
                self.browse_section = None;
                self.browse_sort = SortMode::Newest;
                self.browse_limit = 60;
                self.navigate(Page::Browse(kind));
                return;
            }
        let mut clicked = None;
        if ids.is_empty() {
            ui.label(RichText::new("Nothing here yet.").font(theme::body(13.0)).color(theme::FAINT));
        } else {
            ScrollArea::horizontal()
                .id_salt(format!("shelf_{salt}"))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for &id in ids {
                            if self.title_card(ui, id, 162.0) {
                                clicked = Some(id);
                            }
                        }
                    });
                });
        }
        if let Some(id) = clicked {
            self.open_title(id);
        }
    }
}

impl eframe::App for DhakaFlix {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.covers.poll(&ctx);
        self.poll_server_discovery();
        self.drain_scan_updates();
        self.poll_remote_search();
        if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.player_error.is_some() && self.now_playing.is_none() {
            // Surface a player startup error once, then let the user retry.
            if let Some(error) = self.player_error.clone() {
                self.player_error = None;
                self.set_toast(error, true);
            }
        }

        if self.now_playing.is_some() {
            self.player_tick();
            self.ui_player(ui);
            self.draw_toast(&ctx);
            self.ui_scan_modal(&ctx);
            return;
        }

        egui::Panel::left("dhakaflix_sidebar")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(Frame::new().fill(theme::SIDEBAR).inner_margin(Margin::symmetric(14, 18)))
            .show(ui, |ui| {
                self.build_sidebar(ui);
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::INK).inner_margin(Margin::symmetric(30, 22)))
            .show(ui, |ui| {
                self.ui_page(ui);
            });

        self.draw_toast(&ctx);
        self.ui_scan_modal(&ctx);
        self.ui_first_run(&ctx);

        if self.settings_dirty && self.last_settings_save.elapsed() >= Duration::from_secs(3) {
            self.save_settings();
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.persist_current_progress();
        if let Some(player) = self.player.as_mut() {
            player.shutdown(gl);
        }
        if let Err(error) = self.settings.save(&self.data_dir) {
            logging::error(format!("could not save settings on exit: {error}"));
        }
        logging::info("DhakaFlix closed");
    }
}

/// Paints the DhakaFlix brand mark from the bundled logo image.
pub fn brand_tile(ui: &mut Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let image = egui::Image::new(egui::include_image!("../assets/branding/dhakaflix-logo.png"))
        .fit_to_exact_size(vec2(size, size));
    ui.put(rect, image);
    response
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

#[must_use]
pub fn clip_text(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = text.chars().take(keep).collect();
    out = out.trim_end().to_owned();
    out.push('…');
    out
}

#[must_use]
pub fn card_meta(title: &Title) -> String {
    let kind = widgets::kind_label(title);
    match title.year {
        Some(year) => format!("{year} · {kind}"),
        None => kind.to_owned(),
    }
}

/// Loads the bundled gzip snapshot into a full catalogue.
pub fn load_catalog() -> Result<Catalog, String> {
    let mut decoder = flate2::read::GzDecoder::new(catalog::SNAPSHOT_GZ);
    let mut text = String::new();
    decoder.read_to_string(&mut text).map_err(|error| format!("could not unpack the library snapshot: {error}"))?;
    let mut mirrors = catalog::Mirror::defaults();
    catalog::Mirror::canonicalize(&mut mirrors);
    Ok(catalog_from_snapshot(&text, mirrors))
}

fn pick_featured(catalog: &Catalog) -> Vec<u64> {
    let mut candidates: Vec<(&Title, u64)> = catalog
        .titles
        .iter()
        .filter(|title| {
            title.cover_url.is_some()
                && title.year.is_some_and(|year| year >= 1990)
                && matches!(title.category, CategoryKind::Movies | CategoryKind::Series | CategoryKind::Anime | CategoryKind::Animation)
                && title.name.chars().count() >= 3
                && title.name.chars().count() <= 46
                && !title.name.contains('[')
                && !title.files.is_empty()
        })
        .map(|title| {
            let hash = stable_hash(&title.folder) ^ 0x9E37_79B9_7F4A_7C15;
            (title, hash)
        })
        .collect();
    candidates.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.1));
    let mut chosen: Vec<u64> = Vec::new();
    let mut per_category: Vec<(CategoryKind, usize)> = Vec::new();
    for (title, _) in candidates {
        if chosen.len() >= 5 {
            break;
        }
        let count = per_category.iter().find(|(cat, _)| *cat == title.category).map_or(0, |(_, n)| *n);
        if count >= 2 {
            continue;
        }
        if let Some((_, n)) = per_category.iter_mut().find(|(cat, _)| *cat == title.category) {
            *n += 1;
        } else {
            per_category.push((title.category, 1));
        }
        chosen.push(title.id);
    }
    chosen
}

/// Copies the bundled subtitle font into the data folder so libass can find
/// "Manrope" without touching system fonts.
pub fn prepare_fonts_dir(data_dir: &std::path::Path) -> PathBuf {
    let dir = data_dir.join("fonts");
    let _ = std::fs::create_dir_all(&dir);
    let files: [(&str, &[u8]); 2] = [
        ("Manrope-Regular.ttf", include_bytes!("../assets/fonts/manrope-v23-latin-regular.ttf")),
        ("Manrope-SemiBold.ttf", include_bytes!("../assets/fonts/manrope-v23-latin-600.ttf")),
    ];
    for (name, bytes) in files {
        let path = dir.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, bytes);
        }
    }
    dir
}

/// Used by the detail page when opening a title from a search result.
pub fn folder_display(title: &Title) -> String {
    title.folder.trim_matches('/').to_owned()
}

