//! Discovers DhakaFlix servers on the BDIX subnet.
//!
//! Every server answers on `http://172.16.50.N/DHAKA-FLIX-N/`, where `N` can be
//! any address from 1 to 254. The app probes the whole range in the background
//! instead of assuming a fixed list of four addresses.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::catalog::index_html::parse_directory_index;
use crate::net::{HttpClient, NetConfig};

pub const HOST_PREFIX: &str = "172.16.50.";
pub const MIN_IP: u8 = 1;
pub const MAX_IP: u8 = 254;
const PROBE_THREADS: usize = 32;
const PROBE_BODY_CAP: u64 = 128 * 1024;

/// Root URL of the folder listing for one server number.
#[must_use]
pub fn probe_url(ip: u8) -> String {
    format!("http://{HOST_PREFIX}{ip}/DHAKA-FLIX-{ip}/")
}

/// True when a response looks like the directory index of that DhakaFlix
/// server: the page names `DHAKA-FLIX-N` and contains at least one link.
#[must_use]
pub fn looks_like_server(ip: u8, body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    let marker = format!("dhaka-flix-{ip}");
    lower.contains(&marker) && !parse_directory_index(body).is_empty()
}

/// Probes `172.16.50.1` to `172.16.50.254` and returns the responding server
/// numbers in ascending order. Blocking; call it from a worker thread.
#[must_use]
pub fn discover() -> Vec<u8> {
    // A dedicated client keeps probe timeouts and failures out of the app's
    // link-health window.
    let config = NetConfig {
        connect_timeout_secs: 1,
        read_timeout_secs: 2,
        slow_ms: 5000,
        video_cache_mb: 48,
        total_timeout_secs: 4,
    };
    let http = HttpClient::new(&config);
    let next = AtomicUsize::new(usize::from(MIN_IP));
    let found: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..PROBE_THREADS {
            let http = http.clone();
            let next = &next;
            let found = &found;
            scope.spawn(move || {
                loop {
                    let candidate = next.fetch_add(1, Ordering::Relaxed);
                    if candidate > usize::from(MAX_IP) {
                        break;
                    }
                    let Ok(ip) = u8::try_from(candidate) else { break };
                    let url = probe_url(ip);
                    if let Ok(body) = http.get_text(&url, PROBE_BODY_CAP)
                        && looks_like_server(ip, &body)
                    {
                        found.lock().unwrap_or_else(PoisonError::into_inner).push(ip);
                    }
                }
            });
        }
    });
    let mut ips = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    ips.sort_unstable();
    ips.dedup();
    ips
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_a_directory_listing_for_the_same_server() {
        let html = "<html><head><title>Index of /DHAKA-FLIX-23</title></head><body>\
                    <h1>Index of /DHAKA-FLIX-23</h1>\
                    <a href=\"../\">Parent Directory</a>\
                    <a href=\"Movies/\">Movies/</a></body></html>";
        assert!(looks_like_server(23, html));
        assert!(!looks_like_server(22, html));
        assert!(!looks_like_server(23, "<html><body>Hello</body></html>"));
    }

    #[test]
    fn builds_the_expected_probe_url() {
        assert_eq!(probe_url(7), "http://172.16.50.7/DHAKA-FLIX-7/");
        assert_eq!(probe_url(254), "http://172.16.50.254/DHAKA-FLIX-254/");
    }
}
