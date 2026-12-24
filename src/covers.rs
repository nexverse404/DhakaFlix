//! Asynchronous cover loading with a bounded GPU texture cache and a disk cache.
//!
//! The UI never blocks on a poster. Workers fetch bytes, decode and downscale
//! off the UI thread, then the UI uploads the finished image once.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};

use crate::catalog::stable_hash;
use crate::net::HttpClient;

const MAX_TEXTURES: usize = 80;
const MAX_IN_FLIGHT: usize = 16;
const MAX_IMAGE_BYTES: u64 = 12 * 1024 * 1024;
/// 6 MP is about 24 MiB of RGBA per worker, not 160 MiB.
const MAX_SOURCE_PIXELS: u64 = 6_000_000;
const MAX_RETRY_BACKOFF_SECS: u64 = 300;
const _: () = assert!(MAX_IN_FLIGHT <= 16);
/// Disk cache size cap. Older covers are removed once the folder passes this.
const MAX_DISK_CACHE_BYTES: u64 = 128 * 1024 * 1024;
const CACHE_JPEG_QUALITY: u8 = 80;
const PRUNE_EVERY_STORES: u32 = 16;
static STORE_COUNTER: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoverSize {
    /// Poster art for cards and detail pages.
    Card,
    /// Wide art for the home banner and detail backdrop.
    Backdrop,
}

impl CoverSize {
    const fn max_dimensions(self) -> (u32, u32) {
        match self {
            Self::Card => (260, 390),
            Self::Backdrop => (800, 450),
        }
    }

    const fn tag(self) -> u8 {
        match self {
            Self::Card => 1,
            Self::Backdrop => 2,
        }
    }
}

struct Job {
    key: u64,
    url: String,
    size: CoverSize,
    cache_dir: PathBuf,
    http: HttpClient,
    epoch: u64,
}

struct JobResult {
    key: u64,
    epoch: u64,
    result: Result<ColorImage, String>,
}

struct Failure {
    until: Instant,
    attempts: u32,
}

struct Entry {
    texture: TextureHandle,
    last_used: u64,
}

/// UI-side owner of cover textures. Create once and keep it on the app.
pub struct CoverService {
    jobs: Sender<Job>,
    results: Receiver<JobResult>,
    pending: HashSet<u64>,
    entries: HashMap<u64, Entry>,
    failures: HashMap<u64, Failure>,
    cache_dir: PathBuf,
    http: HttpClient,
    frame: u64,
    in_flight_limit: usize,
    epoch: Arc<AtomicU64>,
    paused: Arc<(Mutex<bool>, Condvar)>,
}

impl CoverService {
    #[must_use]
    pub fn new(cache_dir: PathBuf, http: HttpClient, ctx: Context) -> Self {
        // Remove cache files written by older versions (unscaled originals).
        cleanup_cache_dir(&cache_dir);
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (result_tx, result_rx) = mpsc::channel::<JobResult>();
        let shared_rx = Arc::new(Mutex::new(job_rx));
        let epoch = Arc::new(AtomicU64::new(0));
        let paused: Arc<(Mutex<bool>, Condvar)> = Arc::new((Mutex::new(false), Condvar::new()));
        // Two workers are enough for a poster grid and keep low-end CPUs free.
        for index in 0..2 {
            let rx = Arc::clone(&shared_rx);
            let tx = result_tx.clone();
            let repaint = ctx.clone();
            let epoch = Arc::clone(&epoch);
            let paused = Arc::clone(&paused);
            let _ = thread::Builder::new()
                .name(format!("cover-{index}"))
                .spawn(move || worker_loop(&rx, &tx, &repaint, &paused, &epoch));
        }
        Self {
            jobs: job_tx,
            results: result_rx,
            pending: HashSet::new(),
            entries: HashMap::new(),
            failures: HashMap::new(),
            cache_dir,
            http,
            frame: 0,
            in_flight_limit: MAX_IN_FLIGHT,
            epoch,
            paused,
        }
    }

    /// Stops starting new cover work and drops textures while a video plays.
    pub fn set_paused(&mut self, paused: bool) {
        let (lock, ready) = &*self.paused;
        let mut guard = lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if *guard == paused {
            return;
        }
        *guard = paused;
        if paused {
            self.epoch.fetch_add(1, Ordering::AcqRel);
            self.pending.clear();
            self.entries.clear();
        } else {
            ready.notify_all();
        }
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        let (lock, _) = &*self.paused;
        *lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Drains finished jobs and evicts least-recently-used textures. Call once
    /// per frame before drawing.
    pub fn poll(&mut self, ctx: &Context) {
        self.frame = self.frame.wrapping_add(1);
        self.in_flight_limit = self.http.profile().cover_in_flight.min(MAX_IN_FLIGHT);
        let current_epoch = self.epoch.load(Ordering::Acquire);
        while let Ok(finished) = self.results.try_recv() {
            let was_pending = self.pending.remove(&finished.key);
            if finished.epoch != current_epoch || !was_pending {
                continue;
            }
            match finished.result {
                Ok(image) => {
                    self.failures.remove(&finished.key);
                    let texture = ctx.load_texture(format!("cover-{:016x}", finished.key), image, TextureOptions::LINEAR);
                    self.entries.insert(finished.key, Entry { texture, last_used: self.frame });
                }
                Err(error) => {
                    crate::logging::warn(format!("cover {:016x} failed: {error}", finished.key));
                    self.record_failure(finished.key);
                }
            }
        }
        let now = Instant::now();
        self.failures.retain(|_, failure| failure.until > now);
        if self.failures.len() > 512 {
            let mut oldest: Vec<(Instant, u64)> = self.failures.iter().map(|(&key, failure)| (failure.until, key)).collect();
            oldest.sort_unstable_by_key(|entry| entry.0);
            let remove = self.failures.len().saturating_sub(256);
            for (_, key) in oldest.into_iter().take(remove) {
                self.failures.remove(&key);
            }
        }
        if self.entries.len() > MAX_TEXTURES {
            let mut by_age: Vec<(u64, u64)> = self.entries.iter().map(|(&key, entry)| (entry.last_used, key)).collect();
            by_age.sort_unstable();
            let remove_count = self.entries.len().saturating_sub(MAX_TEXTURES * 3 / 4);
            for &(_, key) in by_age.iter().take(remove_count) {
                self.entries.remove(&key);
            }
        }
    }

    fn record_failure(&mut self, key: u64) {
        let attempts = self.failures.get(&key).map_or(0, |failure| failure.attempts).saturating_add(1);
        let until = Instant::now() + retry_backoff(attempts);
        self.failures.insert(key, Failure { until, attempts });
    }

    /// Returns a ready texture, or queues a download and returns `None`.
    pub fn request(&mut self, url: &str, size: CoverSize) -> Option<TextureHandle> {
        if url.is_empty() || self.is_paused() {
            return None;
        }
        let key = cover_key(url, size);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = self.frame;
            return Some(entry.texture.clone());
        }
        if self.failures.get(&key).is_some_and(|failure| failure.until > Instant::now()) {
            return None;
        }
        // On a poor or offline link do not pile up failing image requests; the
        // typographic fallback poster is drawn instead.
        if self.in_flight_limit == 0 || self.pending.contains(&key) || self.pending.len() >= self.in_flight_limit {
            return None;
        }
        let job = Job {
            key,
            url: url.to_owned(),
            size,
            cache_dir: self.cache_dir.clone(),
            http: self.http.clone(),
            epoch: self.epoch.load(Ordering::Acquire),
        };
        if self.jobs.send(job).is_ok() {
            self.pending.insert(key);
        }
        None
    }

    /// Number of textures currently on the GPU.
    #[must_use]
    pub fn loaded_textures(&self) -> usize {
        self.entries.len()
    }

    /// Maximum size of the on-disk cover cache in bytes.
    #[must_use]
    pub const fn disk_cache_limit() -> u64 {
        MAX_DISK_CACHE_BYTES
    }

    /// Bytes in the on-disk cover cache.
    #[must_use]
    pub fn disk_cache_bytes(cache_dir: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(cache_dir) else { return 0 };
        entries
            .flatten()
            .filter_map(|entry| entry.metadata().ok())
            .filter(|meta| meta.is_file())
            .map(|meta| meta.len())
            .sum()
    }

    /// Removes cached cover files and drops GPU textures.
    pub fn clear_cache(&mut self, cache_dir: &Path) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        self.entries.clear();
        self.pending.clear();
        self.failures.clear();
        if let Ok(entries) = std::fs::read_dir(cache_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let _ = std::fs::remove_dir_all(path);
                } else {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
}

fn cover_key(url: &str, size: CoverSize) -> u64 {
    stable_hash(&format!("{}|{url}", size.tag()))
}

/// One second, two seconds, four seconds... capped at five minutes.
fn retry_backoff(attempts: u32) -> Duration {
    let shift = attempts.saturating_sub(1).min(9);
    Duration::from_secs((1_u64 << shift).min(MAX_RETRY_BACKOFF_SECS))
}

fn worker_loop(
    rx: &Mutex<Receiver<Job>>,
    tx: &Sender<JobResult>,
    repaint: &Context,
    paused: &Arc<(Mutex<bool>, Condvar)>,
    epoch: &Arc<AtomicU64>,
) {
    loop {
        {
            let (lock, ready) = &**paused;
            let mut guard = lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            while *guard {
                guard = ready.wait(guard).unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        }
        let job = {
            let guard = rx.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.recv()
        };
        let Ok(job) = job else { break };
        if epoch.load(Ordering::Acquire) != job.epoch {
            continue;
        }
        let result = load_cover(&job, epoch);
        if epoch.load(Ordering::Acquire) != job.epoch {
            continue;
        }
        if tx.send(JobResult { key: job.key, epoch: job.epoch, result }).is_err() {
            break;
        }
        // Wake the UI so the freshly decoded poster is uploaded promptly.
        repaint.request_repaint();
    }
}

fn cache_file(cache_dir: &Path, key: u64) -> PathBuf {
    cache_dir.join(format!("{key:016x}.jpg"))
}

fn is_cache_file(path: &Path) -> bool {
    if path.extension().and_then(|ext| ext.to_str()) != Some("jpg") {
        return false;
    }
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.len() == 16 && stem.chars().all(|ch| ch.is_ascii_hexdigit()))
}

/// Deletes old cache files (`.img` originals, temporary files) at startup.
fn cleanup_cache_dir(cache_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(cache_dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && !is_cache_file(&path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn load_cover(job: &Job, epoch: &Arc<AtomicU64>) -> Result<ColorImage, String> {
    let path = cache_file(&job.cache_dir, job.key);
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(image) = decode_cover(&bytes, job.size) {
            return Ok(color_image(&image));
        }
        let _ = std::fs::remove_file(&path);
    }
    if epoch.load(Ordering::Acquire) != job.epoch {
        return Err("cover request cancelled".to_owned());
    }
    let bytes = job.http.get_bytes(&job.url, MAX_IMAGE_BYTES).map_err(|error| error.to_string())?;
    let image = decode_cover(&bytes, job.size)?;
    if epoch.load(Ordering::Acquire) == job.epoch {
        // Store a resized JPEG instead of the original file: posters drop from
        // megabytes to tens of kilobytes without a visible loss at card size.
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(encoded) = encode_cover(&image) {
            let tmp = path.with_extension(format!("tmp{}", std::process::id()));
            if std::fs::write(&tmp, &encoded).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
        if STORE_COUNTER.fetch_add(1, Ordering::Relaxed) + 1 == PRUNE_EVERY_STORES {
            STORE_COUNTER.store(0, Ordering::Relaxed);
            prune_cache(&job.cache_dir, MAX_DISK_CACHE_BYTES);
        }
    }
    Ok(color_image(&image))
}

/// Keeps the cache folder under `limit` by deleting the oldest files first.
fn prune_cache(cache_dir: &Path, limit: u64) {
    let Ok(entries) = std::fs::read_dir(cache_dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_cache_file(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        total = total.saturating_add(meta.len());
        files.push((meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len(), path));
    }
    if total <= limit {
        return;
    }
    files.sort_by_key(|(modified, _, _)| *modified);
    let target = limit.saturating_mul(9) / 10;
    for (_, len, path) in files {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn encode_cover(image: &image::RgbImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, CACHE_JPEG_QUALITY);
    encoder.encode_image(image).ok()?;
    Some(out)
}

fn color_image(image: &image::RgbImage) -> ColorImage {
    let mut rgba = Vec::with_capacity((image.width() * image.height() * 4) as usize);
    for pixel in image.pixels() {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &rgba)
}

fn decode_cover(bytes: &[u8], size: CoverSize) -> Result<image::RgbImage, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("unreadable image: {error}"))?;
    let (width, height) = reader.into_dimensions().map_err(|error| format!("bad image header: {error}"))?;
    if width == 0 || height == 0 {
        return Err("empty image".to_owned());
    }
    if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
        return Err("image is too large to preview".to_owned());
    }
    let decoded = image::load_from_memory(bytes).map_err(|error| format!("image decode failed: {error}"))?;
    let (max_w, max_h) = size.max_dimensions();
    let scale = (f64::from(max_w) / f64::from(width)).min(f64::from(max_h) / f64::from(height)).min(1.0);
    let resized = if scale < 0.999 {
        let target_w = (f64::from(width) * scale).round().max(1.0) as u32;
        let target_h = (f64::from(height) * scale).round().max(1.0) as u32;
        // Triangle is much cheaper than CatmullRom on low-end CPUs and still
        // looks clean at poster sizes.
        decoded.resize(target_w, target_h, image::imageops::FilterType::Triangle)
    } else {
        decoded
    };
    Ok(resized.to_rgb8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_backoff_grows_and_is_capped() {
        assert_eq!(retry_backoff(1), Duration::from_secs(1));
        assert_eq!(retry_backoff(2), Duration::from_secs(2));
        assert_eq!(retry_backoff(3), Duration::from_secs(4));
        assert_eq!(retry_backoff(20), Duration::from_secs(MAX_RETRY_BACKOFF_SECS));
    }

    #[test]
    fn oversized_cover_header_is_rejected_before_decode() {
        // 3000 x 3000 = 9 MP, above the 6 MP guard.
        let huge = image::RgbImage::new(3000, 3000);
        let mut big = Vec::new();
        use image::ImageEncoder as _;
        let encoder = image::codecs::png::PngEncoder::new(&mut big);
        encoder
            .write_image(huge.as_raw(), huge.width(), huge.height(), image::ExtendedColorType::Rgb8)
            .expect("encode");
        assert!(decode_cover(&big, CoverSize::Card).is_err());
    }
}
