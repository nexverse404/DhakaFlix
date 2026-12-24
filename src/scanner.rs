//! Live mirror scanner: walks the HTTP directory listings of one DhakaFlix
//! server and rebuilds that mirror's titles.
//!
//! Crawling is parallel (a small pool of blocking workers sharing a queue) and
//! cancellable. The UI thread only reads [`ScanUpdate`] messages.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::catalog::index_html::{ListingEntry, parse_directory_index};
use crate::catalog::organize::{is_image_file, is_video_file, organize_mirror};
use crate::catalog::tree::{RawFile, RawTree};
use crate::catalog::{Mirror, Title, folder_url};
use crate::net::HttpClient;

const LISTING_CAP: u64 = 8 * 1024 * 1024;
const MAX_DIRS: usize = 20_000;
const MAX_FILES_PER_DIR: usize = 10_000;
const MAX_FILES_TOTAL: usize = 200_000;
const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, Default)]
pub struct ScanProgress {
    pub dirs_scanned: usize,
    pub dirs_queued: usize,
    pub files_found: usize,
    pub errors: usize,
    pub current: String,
}

#[derive(Debug)]
pub enum ScanUpdate {
    Progress(ScanProgress),
    Finished {
        titles: Vec<Title>,
        elapsed: Duration,
        errors: usize,
        dirs_scanned: usize,
    },
    Failed(String),
}

pub struct ScanHandle {
    pub updates: Receiver<ScanUpdate>,
    cancel: Arc<AtomicBool>,
}

impl ScanHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for ScanHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct Job {
    dir_idx: usize,
    rel_path: String,
    url: String,
}

struct CrawlState {
    queue: VecDeque<Job>,
    active: usize,
    tree: RawTree,
    dirs_scanned: usize,
    files_found: usize,
    total_files: usize,
    errors: usize,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn progress_snapshot(state: &CrawlState, current: &str) -> ScanProgress {
    ScanProgress {
        dirs_scanned: state.dirs_scanned,
        dirs_queued: state.queue.len() + state.active,
        files_found: state.files_found,
        errors: state.errors,
        current: current.to_owned(),
    }
}

/// Starts a background crawl of `mirror` and returns immediately.
/// When `cache_path` is set, the finished title list is written there from
/// this worker thread, never from the UI thread.
pub fn scan_mirror(
    mirror: Mirror,
    mirror_idx: u8,
    http: HttpClient,
    workers: usize,
    cache_path: Option<PathBuf>,
) -> ScanHandle {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_workers = Arc::clone(&cancel);
    let worker_count = workers.clamp(1, 12);

    let mut tree = RawTree::default();
    tree.add_root("");
    let root_url = folder_url(mirror.base(), "");
    let shared = Arc::new((
        Mutex::new(CrawlState {
            queue: VecDeque::from([Job { dir_idx: 0, rel_path: String::new(), url: root_url }]),
            active: 0,
            tree,
            dirs_scanned: 0,
            files_found: 0,
            total_files: 0,
            errors: 0,
        }),
        Condvar::new(),
    ));

    thread::spawn(move || {
        let started = Instant::now();
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let shared = Arc::clone(&shared);
            let cancel = Arc::clone(&cancel_workers);
            let http = http.clone();
            let tx = tx.clone();
            let base = mirror.base().to_owned();
            handles.push(thread::spawn(move || worker(shared, cancel, http, tx, base)));
        }
        for handle in handles {
            let _ = handle.join();
        }
        let (state_mutex, _) = &*shared;
        let mut state = lock(state_mutex);
        if cancel_workers.load(Ordering::Relaxed) {
            let _ = tx.send(ScanUpdate::Failed("Scan cancelled".to_owned()));
            return;
        }
        let tree = std::mem::take(&mut state.tree);
        let errors = state.errors;
        let dirs_scanned = state.dirs_scanned;
        drop(state);
        let titles = organize_mirror(&mirror, mirror_idx, &tree);
        if let Some(path) = cache_path {
            match serde_json::to_vec(&titles) {
                Ok(bytes) => {
                    if let Err(error) = crate::settings::write_atomic(&path, &bytes) {
                        crate::logging::error(format!("could not write scan cache {}: {error}", path.display()));
                    }
                }
                Err(error) => crate::logging::error(format!("could not encode scan cache: {error}")),
            }
        }
        let _ = tx.send(ScanUpdate::Finished { titles, elapsed: started.elapsed(), errors, dirs_scanned });
    });

    ScanHandle { updates: rx, cancel }
}

/// Crawls one folder returned by the server's search endpoint and builds its
/// title, so a newly added folder can be opened before the next full refresh.
/// Blocking; call from a worker thread.
pub fn fetch_remote_title(
    mirror: &Mirror,
    mirror_idx: u8,
    folder_rel: &str,
    http: &HttpClient,
) -> Result<Title, String> {
    let trimmed = folder_rel.trim_matches('/');
    let segments: Vec<&str> = trimmed
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != "." && *segment != "..")
        .collect();
    if segments.len() < 2 {
        return Err("This search result is not inside a section folder.".to_owned());
    }
    let mut tree = RawTree::default();
    let root = tree.add_root(segments[0]);
    let mut parent = root;
    for segment in &segments[1..] {
        parent = tree.add_dir(parent, segment);
    }
    let mut queue: VecDeque<(usize, String, String)> = VecDeque::new();
    queue.push_back((parent, trimmed.to_owned(), folder_url(mirror.base(), trimmed)));
    let mut fetched = 0_usize;
    let mut dirs_added = 0_usize;
    while let Some((dir_idx, rel, url)) = queue.pop_front() {
        if fetched >= 40 {
            break;
        }
        fetched += 1;
        let html = http.get_text(&url, LISTING_CAP).map_err(|error| format!("{url}: {error}"))?;
        let mut new_dirs = Vec::new();
        for entry in parse_directory_index(&html) {
            match entry {
                ListingEntry::Dir { name } => {
                    if dirs_added < 60 {
                        let child_rel = format!("{rel}/{name}");
                        let child_url = folder_url(mirror.base(), &child_rel);
                        let child_idx = tree.add_dir(dir_idx, &name);
                        new_dirs.push((child_idx, child_rel, child_url));
                        dirs_added += 1;
                    }
                }
                ListingEntry::File { name, size_bytes, modified } => {
                    if is_video_file(&name) || is_image_file(&name) {
                        tree.dirs[dir_idx].files.push(RawFile { name, size_bytes, modified });
                    }
                }
            }
        }
        queue.extend(new_dirs);
    }
    let mut titles = organize_mirror(mirror, mirror_idx, &tree);
    if let Some(position) = titles.iter().position(|title| title.folder.eq_ignore_ascii_case(trimmed)) {
        return Ok(titles.swap_remove(position));
    }
    titles
        .into_iter()
        .next()
        .ok_or_else(|| "No playable video files were found in this folder.".to_owned())
}

fn worker(
    shared: Arc<(Mutex<CrawlState>, Condvar)>,
    cancel: Arc<AtomicBool>,
    http: HttpClient,
    tx: Sender<ScanUpdate>,
    base: String,
) {
    let (state_mutex, ready) = &*shared;
    let mut last_progress = Instant::now() - Duration::from_secs(1);

    loop {
        let job = {
            let mut state = lock(state_mutex);
            loop {
                if cancel.load(Ordering::Relaxed) {
                    ready.notify_all();
                    break None;
                }
                if let Some(job) = state.queue.pop_front() {
                    state.active += 1;
                    break Some(job);
                }
                if state.active == 0 {
                    ready.notify_all();
                    break None;
                }
                state = ready.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };
        let Some(job) = job else { break };
        let result = http.get_text(&job.url, LISTING_CAP);
        let mut new_jobs: Vec<Job> = Vec::new();
        let snapshot = {
            let mut state = lock(state_mutex);
            state.active -= 1;
            state.dirs_scanned += 1;
            match result {
                Ok(html) => {
                    for entry in parse_directory_index(&html) {
                        match entry {
                            ListingEntry::Dir { name } => {
                                let depth = job.rel_path.split('/').filter(|segment| !segment.is_empty()).count() + 1;
                                if depth > MAX_DEPTH || state.tree.dirs.len() >= MAX_DIRS {
                                    continue;
                                }
                                let child_rel = if job.rel_path.is_empty() {
                                    name.clone()
                                } else {
                                    format!("{}/{}", job.rel_path, name)
                                };
                                let child_url = folder_url(&base, &child_rel);
                                let child_idx = state.tree.add_dir(job.dir_idx, &name);
                                new_jobs.push(Job { dir_idx: child_idx, rel_path: child_rel, url: child_url });
                            }
                            ListingEntry::File { name, size_bytes, modified } => {
                                let video = is_video_file(&name);
                                if (video || is_image_file(&name))
                                    && state.total_files < MAX_FILES_TOTAL
                                    && state.tree.dirs[job.dir_idx].files.len() < MAX_FILES_PER_DIR
                                {
                                    state.total_files += 1;
                                    if video {
                                        state.files_found += 1;
                                    }
                                    state.tree.dirs[job.dir_idx].files.push(RawFile { name, size_bytes, modified });
                                }
                            }
                        }
                    }
                }
                Err(error) => {
                    state.errors += 1;
                    if state.errors <= 5 {
                        crate::logging::warn(format!("scan {}: {error}", job.url));
                    }
                }
            }
            state.queue.extend(new_jobs);
            ready.notify_all();
            if last_progress.elapsed() >= Duration::from_millis(140) {
                Some(progress_snapshot(&state, &job.rel_path))
            } else {
                None
            }
        };
        if let Some(snapshot) = snapshot {
            last_progress = Instant::now();
            let _ = tx.send(ScanUpdate::Progress(snapshot));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;
    use crate::net::{HttpClient, NetConfig};

    /// Serves two tiny directory pages on localhost and checks that the scan
    /// walks both levels and finds a movie folder.
    #[test]
    fn crawls_a_local_listing_tree() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local port");
        let addr = listener.local_addr().expect("local addr");
        let server = thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = [0_u8; 2048];
                let read = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..read]);
                let body = if request.starts_with("GET /Movies/Test") {
                    "<html><body><a href=\"../\">Parent Directory</a>\
                     <a href=\"Test.Film.2020.1080p.mkv\">Test.Film.2020.1080p.mkv</a> 2024-01-02 03:04 1073741824</body></html>"
                } else if request.starts_with("GET /Movies/") {
                    "<html><body><a href=\"../\">Parent Directory</a>\
                     <a href=\"Test%20Film%20%282020%29/\">Test Film (2020)/</a> 2024-01-02 03:04 - </body></html>"
                } else {
                    "<html><body><a href=\"../\">Parent Directory</a>\
                     <a href=\"Movies/\">Movies/</a> 2024-01-02 03:04 - </body></html>"
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let base = format!("http://{addr}/");
        let mirror = Mirror { ip: 0, label: "Test".to_owned(), url: base };
        let http = HttpClient::new(&NetConfig::default());
        let handle = scan_mirror(mirror, 0, http, 2, None);
        let mut finished = None;
        while let Ok(update) = handle.updates.recv_timeout(Duration::from_secs(5)) {
            if let ScanUpdate::Finished { titles, .. } = update {
                finished = Some(titles);
                break;
            }
        }
        server.join().expect("server thread");
        let titles = finished.expect("scan should finish");
        assert!(titles.iter().any(|title| title.name == "Test Film"), "titles: {:?}", titles.iter().map(|t| &t.name).collect::<Vec<_>>());
    }
}
