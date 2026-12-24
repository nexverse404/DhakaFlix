//! Turns a raw folder tree into browsable titles.
//!
//! The rules are structural, not a hard-coded path list:
//! * a folder with season subfolders, or several episodic files, is a series;
//! * a folder with direct video files is a movie with one or more versions;
//! * any other folder is a container and is searched recursively.
//!
//! That also covers folders added long after the bundled snapshot was made.

use std::collections::BTreeMap;

use crate::filename::{self, FileInfo, FolderMeta, Quality};

use super::tree::{RawDir, RawFile, RawTree};
use super::{
    CategoryKind, MediaFile, Mirror, Season, Title, TitleKind, file_url, folder_url, stable_hash,
};

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "m4v", "flv", "wmv", "mov", "mpg", "mpeg", "ogm", "webm", "vob", "ts", "m2ts",
    "3gp", "ogv", "divx", "rmvb", "asf",
];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "jfif", "jpe", "bmp"];
const IGNORED_DIRS: &[&str] = &[
    "subs", "sub", "subtitles", "subtitle", "samples", "sample", "extras", "extra", "featurettes",
    "bonus", "fonts", "proof", "screens", "screenshots", "certificate",
];

fn extension(name: &str) -> String {
    name.rsplit_once('.').map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase())
}

/// True for container formats a player can open directly.
#[must_use]
pub fn is_video_file(name: &str) -> bool {
    VIDEO_EXTENSIONS.contains(&extension(name).as_str())
}

#[must_use]
pub fn is_image_file(name: &str) -> bool {
    IMAGE_EXTENSIONS.contains(&extension(name).as_str())
}

fn is_ignored_dir(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    IGNORED_DIRS.iter().any(|ignored| lower == *ignored)
}

/// Picks the most poster-like image in a folder.
///
/// `a_AL_.jpg` (the common IMDb poster name) and explicit "poster/cover" names
/// win. Backdrops, tiny thumbnails and URL-like scratch names lose.
#[must_use]
pub fn cover_score(name: &str) -> i32 {
    let stem = name.rsplit_once('.').map_or(name, |(left, _)| left).to_ascii_lowercase();
    let ext = extension(name);
    let mut score = 0_i32;
    if stem == "a_al_" || stem.starts_with("a_al_") {
        score += 100;
    } else if stem == "a_vl_" || stem.starts_with("a_vl_") {
        score += 92;
    } else if stem.contains("poster") || stem.contains("cover") || stem.contains("folder") || stem.contains("front") {
        score += 88;
    } else if stem.starts_with('a') && (stem.contains("_al_") || stem.contains("_vl_") || stem.ends_with("al_")) {
        score += 74;
    }
    if stem.contains("backdrop") || stem.contains("fanart") || stem.contains("banner") || stem.contains("landscape") || stem.contains("still") {
        score -= 45;
    }
    if stem.contains("url") || stem == "new" || stem.contains("logo") || stem.contains("screenshot") || stem.contains("thumb") || stem.contains("small") {
        score -= 30;
    }
    if !stem.is_empty() && stem.chars().all(|c| c.is_ascii_digit()) {
        score -= 25;
    }
    score += match ext.as_str() {
        "jpg" | "jpeg" => 3,
        "png" => 2,
        "webp" => 1,
        "jfif" | "jpe" => 0,
        "gif" => -8,
        _ => -2,
    };
    if stem.chars().count() > 48 {
        score -= 6;
    }
    score
}

fn best_cover(files: &[RawFile]) -> Option<&RawFile> {
    files
        .iter()
        .filter(|file| is_image_file(&file.name))
        .max_by(|a, b| {
            cover_score(&a.name)
                .cmp(&cover_score(&b.name))
                .then_with(|| b.name.cmp(&a.name))
        })
}

struct Organizer<'a> {
    mirror: &'a Mirror,
    mirror_idx: u8,
    tree: &'a RawTree,
    /// Number of media files in each subtree. Parents always precede children.
    subtree_media: Vec<u32>,
    titles: Vec<Title>,
}

#[derive(Default)]
struct Bucket {
    label: Option<String>,
    cover_url: Option<String>,
    files: Vec<Collected>,
}

struct Collected {
    dir_idx: usize,
    raw_index: usize,
    info: FileInfo,
}

/// Builds every title of one mirror. Titles are returned in tree order.
#[must_use]
pub fn organize_mirror(mirror: &Mirror, mirror_idx: u8, tree: &RawTree) -> Vec<Title> {
    let mut organizer = Organizer {
        mirror,
        mirror_idx,
        tree,
        subtree_media: vec![0; tree.dirs.len()],
        titles: Vec::new(),
    };
    for idx in (0..tree.dirs.len()).rev() {
        let dir = &tree.dirs[idx];
        let direct = dir.files.iter().filter(|f| is_video_file(&f.name)).count() as u32;
        let nested: u32 = dir.dirs.iter().map(|&child| organizer.subtree_media[child]).sum();
        organizer.subtree_media[idx] = direct + nested;
    }
    for &root in &tree.roots {
        if organizer.subtree_media[root] == 0 {
            continue;
        }
        organizer.visit(root, 0);
    }
    organizer.titles
}

/// Builds a catalogue from the bundled tree snapshot. Each root is matched to
/// the server with the same IP (`http://172.16.50.N/...`) so the mapping stays
/// correct when the server list changes; a root with no known server adds one.
#[must_use]
pub fn catalog_from_snapshot(text: &str, mut mirrors: Vec<Mirror>) -> super::Catalog {
    let started = std::time::Instant::now();
    let trees = super::tree::parse_snapshot(text);
    let mut assigned: Vec<(u8, usize)> = Vec::with_capacity(trees.len());
    for (fallback_idx, tree) in trees.iter().enumerate() {
        let idx = match tree.source_url.as_deref().and_then(super::server_ip_from_url) {
            Some(ip) => match mirrors.iter().position(|mirror| mirror.ip == ip) {
                Some(idx) => idx,
                None => {
                    mirrors.push(Mirror::from_ip(ip));
                    mirrors.len() - 1
                }
            },
            None => fallback_idx,
        };
        if idx >= mirrors.len() {
            continue;
        }
        let Ok(mirror_idx) = u8::try_from(idx) else { continue };
        assigned.push((mirror_idx, fallback_idx));
    }
    // Servers are independent: build them on separate cores so the library is
    // ready in roughly the time of the slowest single server.
    let titles: Vec<Title> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for &(mirror_idx, tree_idx) in &assigned {
            let Some(tree) = trees.get(tree_idx) else { continue };
            let Some(mirror) = mirrors.get(usize::from(mirror_idx)) else { continue };
            handles.push(scope.spawn(move || organize_mirror(mirror, mirror_idx, tree)));
        }
        handles.into_iter().flat_map(|handle| handle.join().unwrap_or_default()).collect()
    });
    super::Catalog::new(mirrors, titles, started.elapsed())
}

const MAX_SECTION_DEPTH: usize = 64;

impl Organizer<'_> {
    fn dir(&self, idx: usize) -> &RawDir {
        &self.tree.dirs[idx]
    }

    fn image_url(&self, dir_path: &str, file: &RawFile) -> String {
        file_url(self.mirror.base(), dir_path, &file.name)
    }

    fn visit(&mut self, dir_idx: usize, depth: usize) {
        let dir = self.dir(dir_idx);
        let section = dir.name.clone();
        self.visit_section(dir_idx, &section, depth);
    }

    fn visit_section(&mut self, dir_idx: usize, section: &str, depth: usize) {
        if self.subtree_media[dir_idx] == 0 || depth > MAX_SECTION_DEPTH {
            return;
        }
        let dir = self.dir(dir_idx);
        let direct_files: Vec<RawFile> = dir.files.iter().filter(|f| is_video_file(&f.name)).cloned().collect();
        let meta = filename::parse_folder(&dir.name);
        let lower_name = dir.name.to_ascii_lowercase();
        let section_kind = CategoryKind::from_section(section);

        let has_season_child = dir.dirs.iter().any(|&child| {
            self.subtree_media[child] > 0 && filename::parse_season_folder(&self.dir(child).name).is_some()
        });
        let direct_episodes = direct_files
            .iter()
            .filter(|file| filename::parse_file(&file.name, None, true).episode.is_some())
            .count();
        let series_marker = lower_name.contains("tv series")
            || lower_name.contains("tv mini series")
            || lower_name.contains("tv cartoon")
            || lower_name.contains("tv show")
            || lower_name.contains("web series")
            || matches!(section_kind, CategoryKind::Anime | CategoryKind::Series);
        let is_series = has_season_child
            || (direct_episodes > 0 && (direct_episodes >= 2 || series_marker));

        if is_series {
            self.build_series(dir_idx, section, meta);
        } else if !direct_files.is_empty() {
            self.build_movie(dir_idx, section, meta, &direct_files);
        } else {
            let children = dir.dirs.clone();
            for child in children {
                if self.subtree_media[child] > 0 && !is_ignored_dir(&self.dir(child).name) {
                    self.visit_section(child, section, depth + 1);
                }
            }
        }
    }

    fn build_movie(&mut self, dir_idx: usize, section: &str, meta: FolderMeta, files: &[RawFile]) {
        let dir = self.dir(dir_idx).clone();
        let base = self.mirror.base();
        let mut parsed: Vec<(RawFile, FileInfo)> = files
            .iter()
            .map(|file| (file.clone(), filename::parse_file(&file.name, None, false)))
            .collect();
        // Best quality first; larger file first when quality is equal.
        parsed.sort_by(|(fa, ia), (fb, ib)| {
            ib.quality
                .rank()
                .cmp(&ia.quality.rank())
                .then_with(|| fb.size_bytes.cmp(&fa.size_bytes))
                .then_with(|| fa.name.cmp(&fb.name))
        });

        let mut info = meta.info.clone();
        for path_lang in filename::languages_in(&dir.path) {
            if !info.languages.iter().any(|known| known.eq_ignore_ascii_case(&path_lang)) {
                info.languages.push(path_lang);
            }
        }
        for (_, file_info) in &parsed {
            info.absorb(file_info.clone());
        }
        let year = meta.year.or_else(|| parsed.iter().find_map(|(_, file)| file.year));
        info.year = year;

        let mut media = Vec::with_capacity(parsed.len());
        let mut modified = 0_u64;
        for (file, file_info) in parsed {
            modified = modified.max(file.modified);
            let path = format!("{}/{}", dir.path, file.name);
            media.push(MediaFile {
                id: stable_hash(&format!("{}|{}", self.mirror.ip, path)),
                name: file.name.clone(),
                url: file_url(base, &dir.path, &file.name),
                size_bytes: file.size_bytes,
                modified: file.modified,
                info: file_info,
            });
        }
        let cover_url = best_cover(&dir.files).map(|image| self.image_url(&dir.path, image));
        let name = if meta.title.is_empty() {
            dir.name.clone()
        } else {
            meta.title
        };
        let title = Title {
            id: stable_hash(&format!("{}|{}", self.mirror.ip, dir.path)),
            mirror: self.mirror_idx,
            kind: TitleKind::Movie,
            category: CategoryKind::from_section(section),
            section: section.to_owned(),
            sort_name: name.to_lowercase(),
            name,
            year,
            end_year: meta.end_year,
            folder: dir.path.clone(),
            folder_url: folder_url(base, &dir.path),
            cover_url,
            files: media,
            seasons: Vec::new(),
            modified,
            info,
            search: String::new(),
        };
        self.push_title(title);
    }

    fn build_series(&mut self, dir_idx: usize, section: &str, meta: FolderMeta) {
        let dir = self.dir(dir_idx).clone();
        let base = self.mirror.base().to_owned();
        let mut buckets: BTreeMap<u16, Bucket> = BTreeMap::new();
        self.collect_episodes(dir_idx, None, &mut buckets);

        let mut files: Vec<MediaFile> = Vec::new();
        let mut seasons: Vec<Season> = Vec::new();
        let mut modified = 0_u64;
        let mut aggregate = meta.info.clone();
        for path_lang in filename::languages_in(&dir.path) {
            if !aggregate.languages.iter().any(|known| known.eq_ignore_ascii_case(&path_lang)) {
                aggregate.languages.push(path_lang);
            }
        }
        aggregate.year = meta.year;

        for (number, mut bucket) in buckets {
            if bucket.files.is_empty() {
                continue;
            }
            // Keep files that already name an episode in order; give the rest the
            // next free number so every row still has a stable label.
            bucket.files.sort_by(|a, b| {
                a.info
                    .episode
                    .unwrap_or(u16::MAX)
                    .cmp(&b.info.episode.unwrap_or(u16::MAX))
                    .then_with(|| a.info.episode_title.cmp(&b.info.episode_title))
                    .then_with(|| a.raw_index.cmp(&b.raw_index))
            });
            let max_existing = bucket.files.iter().filter_map(|f| f.info.episode).max();
            let mut next_free = max_existing.map_or(1, |value| value.saturating_add(1));
            for collected in &mut bucket.files {
                if collected.info.episode.is_none() && next_free > max_existing.unwrap_or(0) {
                    collected.info.episode = Some(next_free);
                    next_free = next_free.saturating_add(1);
                }
                collected.info.season = Some(number);
            }
            bucket.files.sort_by(|a, b| {
                a.info
                    .episode
                    .cmp(&b.info.episode)
                    .then_with(|| a.raw_index.cmp(&b.raw_index))
            });

            let start = files.len();
            for collected in bucket.files {
                let dir = &self.tree.dirs[collected.dir_idx];
                let raw = &dir.files[collected.raw_index];
                modified = modified.max(raw.modified);
                aggregate.absorb(collected.info.clone());
                let path = format!("{}/{}", dir.path, raw.name);
                files.push(MediaFile {
                    id: stable_hash(&format!("{}|{}", self.mirror.ip, path)),
                    name: raw.name.clone(),
                    url: file_url(&base, &dir.path, &raw.name),
                    size_bytes: raw.size_bytes,
                    modified: raw.modified,
                    info: collected.info,
                });
            }
            let end = files.len();
            let label = bucket
                .label
                .unwrap_or_else(|| if number == 0 { "Specials".to_owned() } else { format!("Season {number}") });
            seasons.push(Season {
                number,
                label,
                cover_url: bucket.cover_url,
                start,
                end,
            });
        }
        if files.is_empty() {
            return;
        }

        let show_cover = best_cover(&dir.files).map(|image| self.image_url(&dir.path, image));
        let cover_url = show_cover.or_else(|| {
            seasons.iter().find_map(|season| {
                let season_cover = season.cover_url.clone()?;
                // Prefer the show-level poster; a season poster with its own art
                // stays available on the season object.
                if seasons.len() == 1 { Some(season_cover) } else { None }
            })
        });
        let name = if meta.title.is_empty() { dir.name.clone() } else { meta.title };
        let title = Title {
            id: stable_hash(&format!("{}|{}", self.mirror.ip, dir.path)),
            mirror: self.mirror_idx,
            kind: TitleKind::Series,
            category: CategoryKind::from_section(section),
            section: section.to_owned(),
            sort_name: name.to_lowercase(),
            name,
            year: meta.year,
            end_year: meta.end_year,
            folder: dir.path.clone(),
            folder_url: folder_url(&base, &dir.path),
            cover_url,
            files,
            seasons,
            modified,
            info: aggregate,
            search: String::new(),
        };
        self.push_title(title);
    }

    /// Walks a series folder and all its season folders, collecting media files.
    /// `inherited` carries the nearest season folder number and label.
    fn collect_episodes(
        &self,
        root_idx: usize,
        inherited: Option<(u16, String)>,
        buckets: &mut BTreeMap<u16, Bucket>,
    ) {
        struct PendingDir {
            dir_idx: usize,
            inherited: Option<(u16, String)>,
            depth: usize,
        }
        let mut stack = vec![PendingDir { dir_idx: root_idx, inherited, depth: 0 }];
        while let Some(PendingDir { dir_idx, inherited, depth }) = stack.pop() {
            if depth > MAX_SECTION_DEPTH {
                continue;
            }
            let dir = self.dir(dir_idx);
            let own_season = filename::parse_season_folder(&dir.name);
            let context: Option<(u16, String)> = own_season.or(inherited);
            let fallback_season = context.as_ref().map(|(number, _)| *number);
            let fallback_label = context.as_ref().map(|(_, label)| label.clone());

            if let Some((number, label)) = &context
                && let Some(image) = best_cover(&dir.files) {
                    let bucket = buckets.entry(*number).or_default();
                    if bucket.label.is_none() {
                        bucket.label = Some(label.clone());
                    }
                    if bucket.cover_url.is_none() {
                        bucket.cover_url = Some(self.image_url(&dir.path, image));
                    }
                }

            for (raw_index, file) in dir.files.iter().enumerate() {
                if !is_video_file(&file.name) {
                    continue;
                }
                let mut info = filename::parse_file(&file.name, fallback_season, true);
                let season = info.season.unwrap_or(fallback_season.unwrap_or(1));
                info.season = Some(season);
                let bucket = buckets.entry(season).or_default();
                if bucket.label.is_none() {
                    bucket.label = Some(fallback_label.clone().unwrap_or_else(|| {
                        if season == 0 { "Specials".to_owned() } else { format!("Season {season}") }
                    }));
                }
                bucket.files.push(Collected { dir_idx, raw_index, info });
            }

            for &child in dir.dirs.iter().rev() {
                if self.subtree_media[child] == 0 || is_ignored_dir(&self.dir(child).name) {
                    continue;
                }
                stack.push(PendingDir { dir_idx: child, inherited: context.clone(), depth: depth + 1 });
            }
        }
    }

    fn push_title(&mut self, mut title: Title) {
        title.sort_name = title.name.to_lowercase();
        let mut search = String::with_capacity(title.name.len() + title.section.len() + title.folder.len() + 48);
        search.push_str(&title.sort_name);
        search.push(' ');
        search.push_str(&title.section.to_lowercase());
        search.push(' ');
        search.push_str(&title.folder.to_lowercase());
        if let Some(year) = title.year {
            search.push(' ');
            search.push_str(&year.to_string());
        }
        for language in &title.info.languages {
            search.push(' ');
            search.push_str(&language.to_lowercase());
        }
        if title.is_series() {
            search.push_str(" series tv show");
            for file in title.files.iter().take(4) {
                search.push(' ');
                search.push_str(&file.name.to_lowercase());
            }
        } else if let Some(file) = title.files.first() {
            search.push(' ');
            search.push_str(&file.name.to_lowercase());
        }
        if title.info.quality != Quality::Unknown {
            search.push(' ');
            search.push_str(title.info.quality.label());
        }
        title.search = search;
        self.titles.push(title);
    }
}


#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::catalog::SNAPSHOT_GZ;

    #[test]
    fn ids_depend_on_server_ip_not_mirror_index() {
        let mut tree = RawTree::default();
        let root = tree.add_root("Movies");
        let dir = tree.add_dir(root, "Film (2020)");
        tree.dirs[dir].files.push(RawFile { name: "Film.2020.1080p.mkv".to_owned(), size_bytes: 1, modified: 1 });
        let first = organize_mirror(&Mirror::from_ip(20), 1, &tree);
        let second = organize_mirror(&Mirror::from_ip(20), 7, &tree);
        assert_eq!(first[0].id, second[0].id);
        assert_eq!(first[0].files[0].id, second[0].files[0].id);
        let other = organize_mirror(&Mirror::from_ip(21), 1, &tree);
        assert_ne!(first[0].id, other[0].id);
    }

    #[test]
    fn episode_number_assignment_does_not_overflow() {
        let mut tree = RawTree::default();
        let root = tree.add_root("Series");
        let show = tree.add_dir(root, "Show (TV Series 2020)");
        let season = tree.add_dir(show, "Season 1");
        tree.dirs[season].files.push(RawFile { name: "Show S01E65535.mkv".to_owned(), size_bytes: 1, modified: 1 });
        tree.dirs[season].files.push(RawFile { name: "Show S01E01.mkv".to_owned(), size_bytes: 1, modified: 1 });
        tree.dirs[season].files.push(RawFile { name: "Show Special.mkv".to_owned(), size_bytes: 1, modified: 1 });
        let titles = organize_mirror(&Mirror::from_ip(7), 0, &tree);
        assert_eq!(titles.len(), 1);
        assert!(!titles[0].files.is_empty());
    }

    #[test]
    fn bundled_snapshot_builds_a_rich_catalog() {
        let mut decoder = flate2::read::GzDecoder::new(SNAPSHOT_GZ);
        let mut text = String::new();
        decoder.read_to_string(&mut text).expect("snapshot decompresses");
        let catalog = catalog_from_snapshot(&text, Mirror::defaults());
        let stats = catalog.stats();
        let with_cover = catalog.titles.iter().filter(|title| title.cover_url.is_some()).count();
        let multi_season = catalog
            .titles
            .iter()
            .filter(|title| title.is_series() && title.seasons.len() > 1)
            .count();
        let episodic = catalog
            .titles
            .iter()
            .filter(|title| title.is_series() && title.files.iter().any(|file| file.info.episode.is_some()))
            .count();
        eprintln!(
            "snapshot: {} titles, {} movies, {} series, {} episodes, {} sections, {} with covers, {} multi-season, {} with episode numbers, built in {:.2}s",
            stats.titles,
            stats.movies,
            stats.series,
            stats.episodes,
            stats.sections,
            with_cover,
            multi_season,
            episodic,
            catalog.build_time.as_secs_f32()
        );
        let suspicious = catalog
            .titles
            .iter()
            .filter(|t| t.name.contains(".mkv") || t.name.contains(".mp4") || t.name.contains("1080p") || t.name.contains("720p"))
            .count();
        let very_short = catalog.titles.iter().filter(|t| t.name.chars().count() < 2).count();
        eprintln!("suspicious names: {suspicious}, very short: {very_short}");
        for t in catalog.titles.iter().filter(|t| t.name.contains(".mkv") || t.name.contains(".mp4") || t.name.contains("1080p") || t.name.contains("720p")).take(12) {
            eprintln!("  suspicious: {} [{}] folder={}", t.name, t.section, t.folder);
        }
        for t in catalog.titles.iter().filter(|t| t.kind == TitleKind::Movie).take(6) {
            eprintln!("  movie: {} ({:?}) [{}] files={} cover={}", t.name, t.year, t.section, t.files.len(), t.cover_url.is_some());
        }
        for t in catalog.titles.iter().filter(|t| t.is_series() && t.seasons.len() > 1).take(4) {
            eprintln!("  series: {} ({:?}) seasons={} eps={} cover={}", t.name, t.year, t.seasons.len(), t.files.len(), t.cover_url.is_some());
            if let Some(f) = t.files.get(1) {
                eprintln!("      ep: {} | {} | {}", t.episode_heading(f), f.name, f.info.summary());
            }
        }
        assert_eq!(catalog.mirrors.len(), 4);
        assert!(stats.titles > 10_000, "titles: {}", stats.titles);
        assert!(stats.series > 1_000, "series: {}", stats.series);
        assert!(stats.episodes > 50_000, "episodes: {}", stats.episodes);
        assert!(stats.sections >= 10, "sections: {}", stats.sections);
        assert!(with_cover > 5_000, "with covers: {with_cover}");
        assert!(multi_season > 100, "multi-season: {multi_season}");
        assert!(episodic > 500, "episodic: {episodic}");
        for title in &catalog.titles {
            assert!(!title.name.is_empty(), "empty title name in {}", title.folder);
            assert!(!title.files.is_empty(), "empty title: {}", title.name);
            assert!(!title.folder_url.is_empty());
        }
        let featured_movies = catalog
            .index
            .movies
            .iter()
            .filter_map(|&idx| catalog.titles.get(idx))
            .find(|title| title.cover_url.is_some() && title.year.is_some());
        assert!(featured_movies.is_some(), "expected at least one movie with cover and year");
    }
}
