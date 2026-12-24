//! Library model: the on-disk tree, the flattened catalogue, and its indexes.

pub mod index_html;
pub mod organize;
pub mod tree;

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::filename::FileInfo;

pub const SNAPSHOT_GZ: &[u8] = include_bytes!("../../assets/catalog/dhakaflix_tree.txt.gz");

/// One DhakaFlix server on the BDIX subnet (`172.16.50.N`). The links are
/// deliberately plain HTTP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mirror {
    /// Last octet of the server address (`N` in `172.16.50.N`).
    pub ip: u8,
    pub label: String,
    pub url: String,
}

impl Mirror {
    /// Known DhakaFlix servers used before network discovery finishes.
    pub const KNOWN_IPS: [u8; 4] = [7, 10, 12, 14];

    #[must_use]
    pub fn from_ip(ip: u8) -> Self {
        Self {
            ip,
            label: format!("Flix {ip}"),
            url: format!("http://172.16.50.{ip}/DHAKA-FLIX-{ip}/"),
        }
    }

    #[must_use]
    pub fn defaults() -> Vec<Self> {
        Self::KNOWN_IPS.into_iter().map(Self::from_ip).collect()
    }

    /// Sorts servers by IP and removes duplicates. Call this before loading
    /// saved scans so indices and the UI file stay deterministic.
    pub fn canonicalize(mirrors: &mut Vec<Self>) {
        mirrors.sort_by_key(|mirror| mirror.ip);
        mirrors.dedup_by_key(|mirror| mirror.ip);
    }

    #[must_use]
    pub fn base(&self) -> &str {
        self.url.trim_end_matches('/')
    }
}

/// Extracts `N` from a `http://172.16.50.N/...` URL.
#[must_use]
pub fn server_ip_from_url(url: &str) -> Option<u8> {
    let rest = url.split_once("172.16.50.")?.1;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u8>().ok().filter(|ip| *ip > 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TitleKind {
    Movie,
    Series,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CategoryKind {
    Movies,
    Series,
    Anime,
    Animation,
    Documentary,
    Shows,
    Tutorial,
    Wrestling,
    Other,
}

impl CategoryKind {
    #[must_use]
    pub fn from_section(section: &str) -> Self {
        let lower = section.to_ascii_lowercase();
        if lower.contains("anime") {
            Self::Anime
        } else if lower.contains("tv-web") || lower.contains("korean") || lower.contains("tv & web") {
            Self::Series
        } else if lower.contains("animation") {
            Self::Animation
        } else if lower.contains("documentary") {
            Self::Documentary
        } else if lower.contains("tutorial") {
            Self::Tutorial
        } else if lower.contains("wrestling") {
            Self::Wrestling
        } else if lower.contains("tv shows") || lower.contains("awards") || lower.contains("tv special") {
            Self::Shows
        } else if lower.contains("movie") {
            Self::Movies
        } else {
            Self::Other
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaFile {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub size_bytes: u64,
    /// Sortable `YYYYMMDDHHMM`, or 0 when unknown.
    pub modified: u64,
    pub info: FileInfo,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Season {
    pub number: u16,
    pub label: String,
    pub cover_url: Option<String>,
    /// Half-open range into [`Title::files`].
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Title {
    pub id: u64,
    /// Index into the catalog's server list where this title lives.
    pub mirror: u8,
    pub kind: TitleKind,
    pub category: CategoryKind,
    pub section: String,
    pub name: String,
    pub sort_name: String,
    pub year: Option<u16>,
    pub end_year: Option<u16>,
    /// Folder path below the mirror root. Also used as the display path.
    pub folder: String,
    pub folder_url: String,
    pub cover_url: Option<String>,
    pub files: Vec<MediaFile>,
    pub seasons: Vec<Season>,
    /// Sortable `YYYYMMDDHHMM` of the newest file in the folder.
    pub modified: u64,
    /// Aggregate facts from the folder and its files.
    pub info: FileInfo,
    /// Lowercase text used by search.
    pub search: String,
}

impl Title {
    #[must_use]
    pub fn is_series(&self) -> bool {
        self.kind == TitleKind::Series
    }

    #[must_use]
    pub fn display_year(&self) -> String {
        match (self.year, self.end_year) {
            (Some(start), Some(end)) if end != start => format!("{start}–{end}"),
            (Some(start), _) => start.to_string(),
            _ => String::new(),
        }
    }

    #[must_use]
    #[allow(dead_code)]
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    #[must_use]
    pub fn primary_file(&self) -> Option<&MediaFile> {
        self.files.first()
    }

    #[must_use]
    pub fn season_of(&self, number: u16) -> Option<&Season> {
        self.seasons.iter().find(|season| season.number == number)
    }

    #[must_use]
    pub fn season_files(&self, season: &Season) -> &[MediaFile] {
        self.files.get(season.start..season.end).unwrap_or(&[])
    }

    /// Human label for one episode: `S01E02 · The Kill Floor`.
    #[must_use]
    pub fn episode_heading(&self, file: &MediaFile) -> String {
        let info = &file.info;
        let number = match (info.season, info.episode) {
            (Some(season), Some(episode)) => format!("S{season:02}E{episode:02}"),
            (None, Some(episode)) => format!("E{episode:02}"),
            _ => String::new(),
        };
        let mut parts = Vec::with_capacity(2);
        if !number.is_empty() {
            parts.push(number);
        }
        if let Some(title) = &info.episode_title {
            parts.push(title.clone());
        }
        parts.join("  ·  ")
    }

    /// Text shown after the big title on the detail page. Only facts from the data.
    #[must_use]
    pub fn meta_line(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if let Some(year) = self.year {
            parts.push(year.to_string());
        }
        if self.is_series() {
            let seasons = self.seasons.len();
            parts.push(format!("{seasons} {}",
                if seasons == 1 { "season" } else { "seasons" }));
            let episodes = self.files.len();
            parts.push(format!("{episodes} {}",
                if episodes == 1 { "episode" } else { "episodes" }));
        } else {
            if self.info.quality != crate::filename::Quality::Unknown {
                parts.push(self.info.quality.label().to_owned());
            }
            if self.info.video != crate::filename::VideoCodec::Unknown {
                parts.push(self.info.video.label().to_owned());
            }
            if self.info.source != crate::filename::Source::Unknown {
                parts.push(self.info.source.label().to_owned());
            }
        }
        parts.join("  ·  ")
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct SectionInfo {
    pub name: String,
    pub category: CategoryKind,
    pub count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct CatalogIndex {
    pub newest: Vec<usize>,
    pub movies: Vec<usize>,
    pub series: Vec<usize>,
    pub anime: Vec<usize>,
    pub animation: Vec<usize>,
    pub by_section: HashMap<String, Vec<usize>>,
}

#[derive(Clone, Debug)]
pub struct Catalog {
    pub mirrors: Vec<Mirror>,
    pub titles: Vec<Title>,
    pub sections: Vec<SectionInfo>,
    pub index: CatalogIndex,
    stats: CatalogStats,
    by_id: HashMap<u64, usize>,
    pub build_time: Duration,
}

impl Catalog {
    #[must_use]
    pub fn new(mirrors: Vec<Mirror>, titles: Vec<Title>, build_time: Duration) -> Self {
        let mut catalog = Self {
            mirrors,
            titles,
            sections: Vec::new(),
            index: CatalogIndex::default(),
            stats: CatalogStats::default(),
            by_id: HashMap::new(),
            build_time,
        };
        catalog.reindex();
        catalog
    }

    /// Rebuilds every derived list after a mirror refresh.
    pub fn reindex(&mut self) {
        self.by_id.clear();
        self.by_id.reserve(self.titles.len());
        let mut newest: Vec<usize> = (0..self.titles.len()).collect();
        newest.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self.titles[a], &self.titles[b]);
            b.modified.cmp(&a.modified).then_with(|| a.sort_name.cmp(&b.sort_name))
        });
        self.index.newest = newest;

        let mut movies = Vec::new();
        let mut series = Vec::new();
        let mut anime = Vec::new();
        let mut animation = Vec::new();
        let mut by_section: HashMap<String, Vec<usize>> = HashMap::new();
        let mut section_order: Vec<(String, CategoryKind)> = Vec::new();
        let mut episode_count = 0_usize;
        for (idx, title) in self.titles.iter().enumerate() {
            self.by_id.insert(title.id, idx);
            by_section.entry(title.section.clone()).or_default().push(idx);
            if !section_order.iter().any(|(name, _)| name == &title.section) {
                section_order.push((title.section.clone(), title.category));
            }
            let section_lower = title.section.to_ascii_lowercase();
            if section_lower.contains("anime") {
                anime.push(idx);
            }
            if title.category == CategoryKind::Animation {
                animation.push(idx);
            }
            match title.kind {
                TitleKind::Series => {
                    episode_count += title.files.len();
                    series.push(idx);
                }
                TitleKind::Movie => {
                    if !matches!(
                        title.category,
                        CategoryKind::Documentary | CategoryKind::Tutorial | CategoryKind::Wrestling | CategoryKind::Shows
                    ) {
                        movies.push(idx);
                    }
                }
            }
        }
        for list in by_section.values_mut() {
            list.sort_unstable_by(|&a, &b| {
                let (a, b) = (&self.titles[a], &self.titles[b]);
                b.modified.cmp(&a.modified).then_with(|| a.sort_name.cmp(&b.sort_name))
            });
        }
        // Stable section order: largest libraries first, so the sidebar leads with real value.
        section_order.sort_by(|a, b| {
            let ca = by_section.get(&a.0).map_or(0, Vec::len);
            let cb = by_section.get(&b.0).map_or(0, Vec::len);
            cb.cmp(&ca).then_with(|| a.0.cmp(&b.0))
        });
        self.sections = section_order
            .into_iter()
            .map(|(name, category)| SectionInfo {
                count: by_section.get(&name).map_or(0, Vec::len),
                name,
                category,
            })
            .collect();
        self.index.by_section = by_section;
        for list in [&mut movies, &mut series, &mut anime, &mut animation] {
            sort_by_modified(&self.titles, list);
        }
        self.index.movies = movies;
        self.index.series = series;
        self.index.anime = anime;
        self.index.animation = animation;
        let movie_count = self.titles.iter().filter(|title| title.kind == TitleKind::Movie).count();
        self.stats = CatalogStats {
            titles: self.titles.len(),
            sections: self.sections.len(),
            movies: movie_count,
            series: self.index.series.len(),
            episodes: episode_count,
            mirrors: self.mirrors.len(),
        };
    }

    #[must_use]
    pub fn title(&self, id: u64) -> Option<&Title> {
        self.by_id.get(&id).and_then(|&idx| self.titles.get(idx))
    }

    #[must_use]
    #[allow(dead_code)]
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.by_id.get(&id).copied()
    }

    #[must_use]
    #[allow(dead_code)]
    pub fn section(&self, name: &str) -> Option<&SectionInfo> {
        self.sections.iter().find(|section| section.name == name)
    }

    /// Adds or replaces a single title (for example a newly found online
    /// search result) and rebuilds the indexes.
    pub fn upsert_title(&mut self, title: Title) {
        self.titles.retain(|existing| existing.id != title.id);
        self.titles.push(title);
        self.reindex();
    }

    /// Replaces every title that came from one mirror, then rebuilds indexes.
    pub fn replace_mirror_titles(&mut self, mirror: u8, mut replacement: Vec<Title>) {
        self.replace_mirrors_titles(vec![(mirror, std::mem::take(&mut replacement))]);
    }

    /// Replaces titles for several mirrors and reindexes once.
    pub fn replace_mirrors_titles(&mut self, mut updates: Vec<(u8, Vec<Title>)>) {
        if updates.is_empty() {
            return;
        }
        for (mirror, titles) in &mut updates {
            for title in titles {
                title.mirror = *mirror;
            }
        }
        let mut replaced: Vec<u8> = updates.iter().map(|(mirror, _)| *mirror).collect();
        replaced.sort_unstable();
        replaced.dedup();
        self.titles.retain(|title| !replaced.contains(&title.mirror));
        for (_, titles) in updates {
            self.titles.extend(titles);
        }
        self.reindex();
    }

    /// Linear search across the whole catalogue. Fast enough for 50k titles and
    /// avoids keeping a second large index.
    #[must_use]
    pub fn search(&self, query: &str, mut limit: usize) -> Vec<usize> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let terms: Vec<&str> = needle.split_whitespace().collect();
        let mut hits: Vec<(u8, usize)> = Vec::new();
        for (idx, title) in self.titles.iter().enumerate() {
            let mut score: Option<u8> = Some(3);
            for term in &terms {
                if !title.search.contains(term) {
                    score = None;
                    break;
                }
                if title.sort_name.starts_with(*term) {
                    score = Some(0);
                } else if title.sort_name.split_whitespace().any(|word| word.starts_with(*term)) {
                    score = Some(score.unwrap_or(3).min(1));
                } else if title.sort_name.contains(*term) {
                    score = Some(score.unwrap_or(3).min(2));
                }
            }
            if let Some(score) = score {
                hits.push((score, idx));
            }
        }
        hits.sort_unstable_by(|(sa, a), (sb, b)| {
            sa.cmp(sb).then_with(|| {
                let (a, b) = (&self.titles[*a], &self.titles[*b]);
                b.modified.cmp(&a.modified).then_with(|| a.sort_name.cmp(&b.sort_name))
            })
        });
        if limit == 0 {
            limit = hits.len();
        }
        hits.into_iter().take(limit).map(|(_, idx)| idx).collect()
    }

    /// Compact stats for the settings/about screen. Cached on reindex.
    #[must_use]
    pub fn stats(&self) -> CatalogStats {
        self.stats
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CatalogStats {
    pub titles: usize,
    pub sections: usize,
    pub movies: usize,
    pub series: usize,
    pub episodes: usize,
    pub mirrors: usize,
}

/// Newest first, then A to Z. Keeps category index lists ready for browsing.
fn sort_by_modified(titles: &[Title], list: &mut [usize]) {
    list.sort_unstable_by(|&a, &b| {
        let (a, b) = (&titles[a], &titles[b]);
        b.modified.cmp(&a.modified).then_with(|| a.sort_name.cmp(&b.sort_name))
    });
}

/// FNV-1a: stable across runs and cheap for IDs derived from paths.
#[must_use]
pub fn stable_hash(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Percent-encodes each segment of a URL path, keeping `/` separators.
#[must_use]
pub fn encode_url_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    for byte in path.as_bytes() {
        let ch = *byte;
        let keep = ch.is_ascii_alphanumeric()
            || matches!(ch, b'-' | b'.' | b'_' | b'~' | b'/' | b'(' | b')' | b'\'' | b'!' | b'*' | b',' | b';' | b'=' | b'@');
        if keep {
            out.push(char::from(ch));
        } else {
            out.push('%');
            out.push(char::from(b"0123456789ABCDEF"[usize::from(ch >> 4)]));
            out.push(char::from(b"0123456789ABCDEF"[usize::from(ch & 0x0F)]));
        }
    }
    out
}

/// Builds the URL of a folder below a mirror root.
#[must_use]
pub fn folder_url(base: &str, rel_path: &str) -> String {
    let base = base.trim_end_matches('/');
    if rel_path.is_empty() {
        format!("{base}/")
    } else {
        format!("{base}/{}/", encode_url_path(rel_path.trim_matches('/')))
    }
}

/// Builds the URL of a file below a mirror root.
#[must_use]
pub fn file_url(base: &str, rel_path: &str, name: &str) -> String {
    let base = base.trim_end_matches('/');
    let encoded_name = encode_url_path(name);
    if rel_path.is_empty() {
        format!("{base}/{encoded_name}")
    } else {
        format!("{base}/{}/{}", encode_url_path(rel_path.trim_matches('/')), encoded_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_plain_http_paths() {
        assert_eq!(encode_url_path("3D Movies/Avatar (2009) 1080p"), "3D%20Movies/Avatar%20(2009)%201080p");
        assert_eq!(encode_url_path("A#B+C.mkv"), "A%23B%2BC.mkv");
        let base = "http://172.16.50.7/DHAKA-FLIX-7/";
        assert_eq!(
            file_url(base, "English Movies/Avatar (2009)", "Avatar [1080p].mp4"),
            "http://172.16.50.7/DHAKA-FLIX-7/English%20Movies/Avatar%20(2009)/Avatar%20%5B1080p%5D.mp4"
        );
        assert_eq!(folder_url(base, "English Movies"), "http://172.16.50.7/DHAKA-FLIX-7/English%20Movies/");
        assert_eq!(server_ip_from_url("http://172.16.50.23/DHAKA-FLIX-23//"), Some(23));
        assert_eq!(server_ip_from_url("http://172.16.50.7/DHAKA-FLIX-7/"), Some(7));
        assert_eq!(server_ip_from_url("http://example.com/"), None);
    }

    #[test]
    fn animated_series_are_included_in_animation_index() {
        let title = Title {
            id: 1,
            mirror: 0,
            kind: TitleKind::Series,
            category: CategoryKind::Animation,
            section: "Animation Series".to_owned(),
            name: "Animated Show".to_owned(),
            sort_name: "animated show".to_owned(),
            year: None,
            end_year: None,
            folder: "Animation Series/Animated Show".to_owned(),
            folder_url: "http://example/".to_owned(),
            cover_url: None,
            files: Vec::new(),
            seasons: Vec::new(),
            modified: 0,
            info: crate::filename::FileInfo::default(),
            search: "animated show".to_owned(),
        };
        let catalog = Catalog::new(Vec::new(), vec![title], Duration::ZERO);
        assert!(catalog.index.animation.contains(&0));
        assert!(catalog.index.anime.is_empty());
    }

    #[test]
    fn section_categories() {
        assert_eq!(CategoryKind::from_section("Anime & Cartoon TV Series"), CategoryKind::Anime);
        assert_eq!(CategoryKind::from_section("KOREAN TV & WEB Series"), CategoryKind::Series);
        assert_eq!(CategoryKind::from_section("Animation Movies (1080p)"), CategoryKind::Animation);
        assert_eq!(CategoryKind::from_section("3D Movies"), CategoryKind::Movies);
        assert_eq!(CategoryKind::from_section("Awards & TV Shows"), CategoryKind::Shows);
    }
}
