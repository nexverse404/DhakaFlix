//! Server-side search for titles that are not in the cached catalogue yet.
//!
//! DhakaFlix directory listings accept a JSON POST:
//! `{"action":"get","search":{"href":"/DHAKA-FLIX-12/","pattern":"...","ignorecase":true}}`
//! and return a `search` array of folder (or raw file) hrefs. Raw media files
//! are mapped to their parent folder and anything outside a server root is
//! ignored. All BDIX servers are asked in parallel because each category lives
//! on its own server.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use serde_json::Value;

use crate::catalog::organize::is_video_file;
use crate::catalog::{Mirror, folder_url};
use crate::catalog::index_html::percent_decode;
use crate::net::HttpClient;

const SEARCH_RESPONSE_CAP: u64 = 2 * 1024 * 1024;
const MAX_RESULTS: usize = 60;
const SEARCH_WORKERS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteResult {
    /// Index into the catalog's server list where this folder lives.
    pub mirror: u8,
    /// Folder path below the server root, already percent-decoded.
    pub folder: String,
    pub name: String,
    pub url: String,
    /// Matching cached title, when the library already knows this folder.
    pub title_id: Option<u64>,
}

/// State of the background remote search for the current query.
#[derive(Default)]
pub struct RemoteSearch {
    pub loading: bool,
    pub error: Option<String>,
    pub results: Vec<RemoteResult>,
    rx: Option<Receiver<Result<Vec<RemoteResult>, String>>>,
    requested: Option<String>,
    cancel: Option<Arc<AtomicBool>>,
    queued: Option<(HttpClient, egui::Context, Vec<Mirror>, String)>,
}

impl RemoteSearch {
    /// True when the query has not been sent yet.
    #[must_use]
    pub fn should_start(&self, query: &str) -> bool {
        self.requested.as_deref() != Some(query)
    }

    pub fn clear(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.loading = false;
        self.error = None;
        self.results.clear();
        self.rx = None;
        self.requested = None;
        self.queued = None;
    }

    fn spawn_job(&mut self, http: HttpClient, ctx: egui::Context, mirrors: Vec<Mirror>, query: String) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.loading = true;
        let _ = std::thread::Builder::new().name("remote-search".to_owned()).spawn(move || {
            let outcome = search_all(&http, &mirrors, &query, &cancel);
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
    }

    /// Starts a search on every BDIX server. If a job is already running,
    /// its cancel flag is set and only the newest query is queued next.
    pub fn start(&mut self, http: HttpClient, ctx: egui::Context, mirrors: Vec<Mirror>, query: &str) {
        let query_owned = query.to_owned();
        self.requested = Some(query_owned.clone());
        self.loading = true;
        self.error = None;
        self.results.clear();
        if self.rx.is_some() {
            if let Some(cancel) = self.cancel.as_ref() {
                cancel.store(true, Ordering::Relaxed);
            }
            self.queued = Some((http, ctx, mirrors, query_owned));
            return;
        }
        self.spawn_job(http, ctx, mirrors, query_owned);
    }

    /// Checks for a finished job. Returns newly fetched results or an error.
    pub fn poll(&mut self) -> Option<Result<Vec<RemoteResult>, String>> {
        let outcome = {
            let rx = self.rx.as_ref()?;
            match rx.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err("The server search stopped unexpectedly.".to_owned())),
            }
        };
        self.rx = None;
        self.cancel = None;
        if let Some((http, ctx, mirrors, query)) = self.queued.take() {
            // The old query is no longer wanted. Start the newest one only.
            self.results.clear();
            self.error = None;
            self.loading = true;
            self.requested = Some(query.clone());
            self.spawn_job(http, ctx, mirrors, query);
            return None;
        }
        self.loading = false;
        let outcome = outcome?;
        match &outcome {
            Ok(results) => {
                self.results = results.clone();
                self.error = None;
            }
            Err(error) => {
                self.results.clear();
                self.error = Some(error.clone());
            }
        }
        Some(outcome)
    }
}

/// Queries every server with a bounded worker pool and merges results in
/// server order. Cancelled jobs stop taking new servers.
fn search_all(http: &HttpClient, mirrors: &[Mirror], query: &str, cancel: &Arc<AtomicBool>) -> Result<Vec<RemoteResult>, String> {
    if mirrors.is_empty() {
        return Ok(Vec::new());
    }
    let next = AtomicUsize::new(0);
    type SearchOutcome = Result<Vec<RemoteResult>, String>;
    let collected: Mutex<Vec<(u8, SearchOutcome)>> = Mutex::new(Vec::new());
    let worker_count = mirrors.len().min(SEARCH_WORKERS);
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            let next = &next;
            let collected = &collected;
            let http = http.clone();
            let query = query.to_owned();
            scope.spawn(move || loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(mirror) = mirrors.get(index) else { break };
                let Ok(mirror_idx) = u8::try_from(index) else { break };
                let outcome = fetch_remote_search(&http, mirror, mirror_idx, &query);
                collected.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((mirror_idx, outcome));
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("Search cancelled.".to_owned());
    }
    let mut answers = collected.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    answers.sort_by_key(|(mirror_idx, _)| *mirror_idx);
    let mut results: Vec<RemoteResult> = Vec::new();
    let mut first_error: Option<String> = None;
    let mut answered = 0_usize;
    for (mirror_idx, outcome) in answers {
        match outcome {
            Ok(mut found) => {
                answered += 1;
                for result in &mut found {
                    result.mirror = mirror_idx;
                }
                for result in found {
                    if results.len() >= MAX_RESULTS {
                        break;
                    }
                    let duplicate = results
                        .iter()
                        .any(|existing| existing.mirror == result.mirror && existing.folder.eq_ignore_ascii_case(&result.folder));
                    if !duplicate {
                        results.push(result);
                    }
                }
            }
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    if answered == 0 {
        return Err(first_error.unwrap_or_else(|| "No server answered the search.".to_owned()));
    }
    Ok(results)
}

fn fetch_remote_search(http: &HttpClient, mirror: &Mirror, mirror_idx: u8, query: &str) -> Result<Vec<RemoteResult>, String> {
    let href = root_href(mirror);
    let pattern = search_pattern(query);
    if pattern.is_empty() {
        return Ok(Vec::new());
    }
    let body = serde_json::json!({
        "action": "get",
        "search": {
            "href": href,
            "pattern": pattern,
            "ignorecase": true,
        }
    })
    .to_string();
    let url = format!("{}/?", mirror.base());
    let response = http.post_json(&url, &body, SEARCH_RESPONSE_CAP).map_err(|error| error.to_string())?;
    Ok(parse_search_response(&response, mirror, mirror_idx))
}

/// Path part of the mirror URL, always starting and ending with `/`.
#[must_use]
pub fn root_href(mirror: &Mirror) -> String {
    let without_scheme = mirror.url.split_once("://").map_or(mirror.url.as_str(), |(_, rest)| rest);
    let path = without_scheme.find('/').map_or("/", |pos| &without_scheme[pos..]);
    let mut path = path.split(['?', '#']).next().unwrap_or("/").to_owned();
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    if !path.ends_with('/') {
        path.push('/');
    }
    path
}

/// Builds a regex-escaped, case-insensitive pattern from the user's words.
#[must_use]
pub fn search_pattern(query: &str) -> String {
    query
        .split_whitespace()
        .map(escape_regex)
        .collect::<Vec<_>>()
        .join(".*")
}

fn escape_regex(term: &str) -> String {
    let mut out = String::with_capacity(term.len() + 4);
    for ch in term.chars() {
        if "\\^$.|?*+()[]{}".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Parses the server's JSON response into safe folder results.
#[must_use]
pub fn parse_search_response(body: &str, mirror: &Mirror, mirror_idx: u8) -> Vec<RemoteResult> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let Some(entries) = value.get("search").and_then(Value::as_array) else {
        return Vec::new();
    };
    let root = root_href(mirror);
    let mut out: Vec<RemoteResult> = Vec::new();
    for entry in entries {
        let Some(href) = entry.get("href").and_then(Value::as_str) else { continue };
        let Some(mut result) = normalize_href(href, &root, mirror) else { continue };
        result.mirror = mirror_idx;
        if out.iter().any(|existing| existing.folder.eq_ignore_ascii_case(&result.folder)) {
            continue;
        }
        out.push(result);
        if out.len() >= MAX_RESULTS {
            break;
        }
    }
    out
}

/// Converts a server href into a folder inside the selected mirror. Raw video
/// or file results are reduced to their parent folder; paths outside the mirror
/// root or containing `..` are rejected.
fn normalize_href(href: &str, root: &str, mirror: &Mirror) -> Option<RemoteResult> {
    let raw = href.trim();
    if raw.is_empty() {
        return None;
    }
    let end = raw.find(['?', '#']).unwrap_or(raw.len());
    let raw = &raw[..end];
    let had_trailing_slash = raw.ends_with('/');
    let decoded = percent_decode(raw);
    let decoded = decoded.replace('\\', "/");
    let root_trimmed = root.trim_end_matches('/');
    let rest = if let Some(rest) = decoded.strip_prefix(root_trimmed) {
        rest
    } else if decoded.starts_with('/') {
        return None;
    } else {
        // Relative hrefs are treated as relative to the mirror root.
        decoded.as_str()
    };
    if !rest.is_empty() && !rest.starts_with('/') {
        return None;
    }
    let mut segments: Vec<&str> = rest
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments.iter().any(|segment| *segment == "." || *segment == "..") {
        return None;
    }
    if segments.is_empty() {
        return None;
    }
    let last = *segments.last()?;
    let _ = had_trailing_slash;
    if is_video_file(last) {
        // A raw media file is not playable on its own here; use its folder.
        segments.pop();
    }
    let name = segments.last()?.to_string();
    let folder = segments.join("/");
    if folder.is_empty() {
        return None;
    }
    let url = folder_url(mirror.base(), &folder);
    Some(RemoteResult { mirror: 0, folder, name, url, title_id: None })
}

/// Poll interval helper used by the UI debounce.
#[must_use]
pub const fn debounce() -> Duration {
    Duration::from_millis(450)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mirror() -> Mirror {
        Mirror { ip: 12, label: "Flix 12".to_owned(), url: "http://172.16.50.12/DHAKA-FLIX-12/".to_owned() }
    }

    #[test]
    fn builds_root_href_and_escaped_pattern() {
        assert_eq!(root_href(&mirror()), "/DHAKA-FLIX-12/");
        assert_eq!(search_pattern("Silo (TV Series 2023– ) 1080p"), "Silo.*\\(TV.*Series.*2023–.*\\).*1080p");
        assert_eq!(search_pattern("a+b"), "a\\+b");
        assert_eq!(search_pattern("   "), "");
    }

    #[test]
    fn parses_folder_results_and_maps_raw_files_to_parent() {
        let body = r#"{"search":[
            {"href":"\/DHAKA-FLIX-12\/TV-WEB-Series\/TV%20Series%20%E2%99%A6%20%20S%20%20%E2%80%94%20%20Z\/Silo%20%28TV%20Series%202023%E2%80%93%20%29%201080p\/","time":1793213222000,"size":null,"managed":true,"fetched":false},
            {"href":"\/DHAKA-FLIX-12\/Movies\/New Film (2026)\/New.Film.1080p.mkv","time":1,"size":2,"managed":true,"fetched":false},
            {"href":"\/DHAKA-FLIX-12\/../secret\/","time":1,"size":null},
            {"href":"http:\/\/evil.example\/DHAKA-FLIX-12\/x\/","time":1,"size":null}
        ]}"#;
        let results = parse_search_response(body, &mirror(), 2);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].folder, "TV-WEB-Series/TV Series ♦  S  —  Z/Silo (TV Series 2023– ) 1080p");
        assert_eq!(results[0].name, "Silo (TV Series 2023– ) 1080p");
        assert_eq!(results[0].mirror, 2);
        assert_eq!(results[1].folder, "Movies/New Film (2026)");
        assert_eq!(results[1].url, "http://172.16.50.12/DHAKA-FLIX-12/Movies/New%20Film%20(2026)/");
    }
}
