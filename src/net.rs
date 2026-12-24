//! HTTP access for DhakaFlix mirrors (plain HTTP only) and link-quality tracking.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Tunable network limits. Defaults are conservative for a busy BDIX LAN.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetConfig {
    pub connect_timeout_secs: u64,
    pub read_timeout_secs: u64,
    /// A successful request slower than this counts as slow.
    pub slow_ms: u32,
    /// Size of the player's forward cache, in MiB.
    pub video_cache_mb: u32,
    /// Hard upper limit for one HTTP request (connect, headers and body).
    pub total_timeout_secs: u64,
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            connect_timeout_secs: 5,
            read_timeout_secs: 12,
            slow_ms: 1800,
            video_cache_mb: 48,
            total_timeout_secs: 45,
        }
    }
}

/// Limits chosen for the current link quality. Low-end machines and slow
/// connections get fewer parallel requests, smaller cover textures and a
/// smaller player cache; a healthy LAN link gets full buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetProfile {
    pub scan_workers: usize,
    pub cover_in_flight: usize,
    pub mpv_cache_mb: u32,
    pub mpv_cache_secs: u32,
    pub mpv_readahead_secs: u32,
    pub mpv_network_timeout: u32,
    pub mpv_stream_buffer: u32,
}

impl NetConfig {
    #[must_use]
    pub fn profile(&self, quality: LinkQuality) -> NetProfile {
        let max_cache = self.video_cache_mb.clamp(16, 256);
        match quality {
            LinkQuality::Good => NetProfile {
                scan_workers: 6,
                cover_in_flight: 16,
                mpv_cache_mb: max_cache,
                mpv_cache_secs: 15,
                mpv_readahead_secs: 15,
                mpv_network_timeout: 10,
                mpv_stream_buffer: 512 * 1024,
            },
            LinkQuality::Idle => NetProfile {
                scan_workers: 4,
                cover_in_flight: 12,
                mpv_cache_mb: max_cache.min(32),
                mpv_cache_secs: 10,
                mpv_readahead_secs: 10,
                mpv_network_timeout: 12,
                mpv_stream_buffer: 256 * 1024,
            },
            LinkQuality::Slow => NetProfile {
                scan_workers: 4,
                cover_in_flight: 10,
                mpv_cache_mb: max_cache.min(24),
                mpv_cache_secs: 10,
                mpv_readahead_secs: 10,
                mpv_network_timeout: 12,
                mpv_stream_buffer: 256 * 1024,
            },
            LinkQuality::Poor => NetProfile {
                scan_workers: 2,
                cover_in_flight: 6,
                mpv_cache_mb: max_cache.min(16),
                mpv_cache_secs: 8,
                mpv_readahead_secs: 8,
                mpv_network_timeout: 15,
                mpv_stream_buffer: 128 * 1024,
            },
            LinkQuality::Offline => NetProfile {
                scan_workers: 1,
                cover_in_flight: 0,
                mpv_cache_mb: max_cache.min(16),
                mpv_cache_secs: 5,
                mpv_readahead_secs: 5,
                mpv_network_timeout: 15,
                mpv_stream_buffer: 128 * 1024,
            },
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("HTTP {0}")]
    Status(u16),
    #[error("{0}")]
    Transport(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkQuality {
    Idle,
    Good,
    Slow,
    Poor,
    Offline,
}

impl LinkQuality {
    /// True when the user should see a warning banner.
    #[must_use]
    pub const fn is_problem(self) -> bool {
        matches!(self, Self::Slow | Self::Poor | Self::Offline)
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Link idle",
            Self::Good => "Connected",
            Self::Slow => "Slow link",
            Self::Poor => "Unstable link",
            Self::Offline => "Server unreachable",
        }
    }

    #[must_use]
    pub const fn headline(self) -> &'static str {
        match self {
            Self::Idle => "Waiting for library traffic",
            Self::Good => "Connected to DhakaFlix",
            Self::Slow => "Connection is slow",
            Self::Poor => "Connection is unstable",
            Self::Offline => "Cannot reach the DhakaFlix server",
        }
    }

    #[must_use]
    pub const fn advice(self) -> &'static str {
        match self {
            Self::Idle => "Covers and video will load when you open a title.",
            Self::Good => "Covers and streams should load normally.",
            Self::Slow => "Covers and video may take longer to load. Try again in a moment.",
            Self::Poor => "Some requests are failing. Playback may pause to buffer.",
            Self::Offline => "Check that you are on the BDIX network and that the servers are online.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LinkStatus {
    pub quality: LinkQuality,
    pub avg_ms: u32,
    pub last_ms: u32,
    /// Percentage of successful requests in the recent window.
    pub success_pct: u8,
    pub consecutive_failures: u32,
    pub last_error: Option<String>,
    pub sample_count: usize,
}

#[derive(Default)]
struct Health {
    samples: VecDeque<Sample>,
    consecutive_failures: u32,
    last_error: Option<String>,
}

#[derive(Clone, Copy)]
struct Sample {
    ok: bool,
    ms: u32,
}

const WINDOW: usize = 10;

impl Health {
    fn record(&mut self, ok: bool, ms: u32, error: Option<String>) {
        if self.samples.len() == WINDOW {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { ok, ms });
        if ok {
            self.consecutive_failures = 0;
        } else {
            self.consecutive_failures = self.consecutive_failures.saturating_add(1);
            self.last_error = error;
        }
    }

    fn status(&self, slow_ms: u32) -> LinkStatus {
        let count = self.samples.len();
        if count == 0 {
            return LinkStatus {
                quality: LinkQuality::Idle,
                avg_ms: 0,
                last_ms: 0,
                success_pct: 100,
                consecutive_failures: 0,
                last_error: None,
                sample_count: 0,
            };
        }
        let ok_count = self.samples.iter().filter(|s| s.ok).count();
        let ok_ms: u64 = self.samples.iter().filter(|s| s.ok).map(|s| u64::from(s.ms)).sum();
        let avg_ms = ok_ms.checked_div(ok_count as u64).unwrap_or(0).min(u64::from(u32::MAX)) as u32;
        let last_ms = self.samples.back().map_or(0, |s| s.ms);
        let failures = count - ok_count;
        let failure_ratio = failures as f32 / count as f32;
        let slow = slow_ms.max(1);
        let slow_avg = u64::from(slow_ms) * 3;

        let quality = if self.consecutive_failures >= 3 {
            LinkQuality::Offline
        } else if self.consecutive_failures >= 2
            || (count >= 4 && failure_ratio >= 0.4)
            || u64::from(avg_ms) > slow_avg
        {
            LinkQuality::Poor
        } else if (ok_count > 0 && avg_ms > slow) || self.samples.back().is_some_and(|s| s.ok && s.ms > slow.saturating_mul(2)) {
            LinkQuality::Slow
        } else {
            LinkQuality::Good
        };

        LinkStatus {
            quality,
            avg_ms,
            last_ms,
            success_pct: ((ok_count * 100) / count) as u8,
            consecutive_failures: self.consecutive_failures,
            last_error: self.last_error.clone(),
            sample_count: count,
        }
    }
}

/// Cheap-to-clone blocking HTTP client. One agent keeps connections alive, so
/// cover and index requests reuse the TCP connection to a mirror.
#[derive(Clone)]
pub struct HttpClient {
    agent: ureq::Agent,
    health: Arc<Mutex<Health>>,
    config: Arc<RwLock<NetConfig>>,
    ctx: Option<eframe::egui::Context>,
}

impl std::fmt::Debug for HttpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpClient").field("config", &self.config).finish_non_exhaustive()
    }
}

impl HttpClient {
    #[must_use]
    pub fn new(config: &NetConfig) -> Self {
        let connect = Duration::from_secs(config.connect_timeout_secs.clamp(1, 60));
        let read = Duration::from_secs(config.read_timeout_secs.clamp(2, 120));
        let total = Duration::from_secs(config.total_timeout_secs.clamp(1, 300));
        let agent_config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent("DhakaFlix/0.1 (native desktop client)")
            .timeout_connect(Some(connect))
            .timeout_global(Some(total))
            .timeout_recv_response(Some(read))
            .timeout_per_read(Some(read))
            .max_redirects(0)
            .max_idle_connections(16)
            .max_idle_connections_per_host(6)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(agent_config),
            health: Arc::new(Mutex::new(Health::default())),
            config: Arc::new(RwLock::new(config.clone())),
            ctx: None,
        }
    }

    /// Replaces the config used for future profile calculations and link health.
    pub fn set_config(&self, config: NetConfig) {
        *self.config.write().unwrap_or_else(std::sync::PoisonError::into_inner) = config;
    }

    /// Lets worker threads wake the UI after a request changes link health.
    #[must_use]
    pub fn with_repaint(mut self, ctx: eframe::egui::Context) -> Self {
        self.ctx = Some(ctx);
        self
    }

    #[must_use]
    pub fn health(&self) -> LinkStatus {
        let slow_ms = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner).slow_ms;
        let guard = self.health.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.status(slow_ms)
    }

    /// Adaptive limits for the current link quality.
    #[must_use]
    pub fn profile(&self) -> NetProfile {
        let quality = self.health().quality;
        let config = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        config.profile(quality)
    }

    fn record(&self, ok: bool, ms: u32, error: Option<String>) {
        {
            let mut guard = self.health.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.record(ok, ms, error);
        }
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    /// Fetches a URL with a hard response-size cap and records link quality.
    pub fn get_bytes(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, NetError> {
        let started = Instant::now();
        let mut response = match self.agent.get(url).call() {
            Ok(response) => response,
            Err(error) => {
                let message = describe_error(&error);
                self.record(false, elapsed_ms(started), Some(message.clone()));
                return Err(NetError::Transport(message));
            }
        };
        let status = response.status().as_u16();
        if status >= 300 {
            let message = if status < 400 { format!("HTTP {status} (redirects are not allowed)") } else { format!("HTTP {status}") };
            self.record(false, elapsed_ms(started), Some(message));
            return Err(NetError::Status(status));
        }
        match response.body_mut().with_config().limit(max_bytes).read_to_vec() {
            Ok(bytes) => {
                self.record(true, elapsed_ms(started), None);
                Ok(bytes)
            }
            Err(error) => {
                let message = describe_error(&error);
                self.record(false, elapsed_ms(started), Some(message.clone()));
                Err(NetError::Transport(message))
            }
        }
    }

    /// Fetches a UTF-8 text page (directory listings are small).
    pub fn get_text(&self, url: &str, max_bytes: u64) -> Result<String, NetError> {
        self.get_bytes(url, max_bytes).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Sends a JSON POST (used by the server-side search endpoint) with a hard
    /// response-size cap and records link quality.
    pub fn post_json(&self, url: &str, body: &str, max_bytes: u64) -> Result<String, NetError> {
        let started = Instant::now();
        let mut response = match self
            .agent
            .post(url)
            .header("Content-Type", "application/json;charset=utf-8")
            .header("Accept", "*/*")
            .send(body)
        {
            Ok(response) => response,
            Err(error) => {
                let message = describe_error(&error);
                self.record(false, elapsed_ms(started), Some(message.clone()));
                return Err(NetError::Transport(message));
            }
        };
        let status = response.status().as_u16();
        if status >= 300 {
            let message = if status < 400 { format!("HTTP {status} (redirects are not allowed)") } else { format!("HTTP {status}") };
            self.record(false, elapsed_ms(started), Some(message));
            return Err(NetError::Status(status));
        }
        match response.body_mut().with_config().limit(max_bytes).read_to_vec() {
            Ok(bytes) => {
                self.record(true, elapsed_ms(started), None);
                Ok(String::from_utf8_lossy(&bytes).into_owned())
            }
            Err(error) => {
                let message = describe_error(&error);
                self.record(false, elapsed_ms(started), Some(message.clone()));
                Err(NetError::Transport(message))
            }
        }
    }
}

fn elapsed_ms(started: Instant) -> u32 {
    u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX)
}

fn describe_error(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        ureq::Error::Timeout(_) => "request timed out".to_owned(),
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => "connection refused".to_owned(),
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::TimedOut => "request timed out".to_owned(),
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::HostUnreachable || io.kind() == std::io::ErrorKind::NetworkUnreachable => {
            "server is unreachable".to_owned()
        }
        ureq::Error::Io(io) => format!("network error: {io}"),
        ureq::Error::BadUri(_) => "invalid server address".to_owned(),
        ureq::Error::BodyExceedsLimit(limit) => format!("response exceeded {limit} bytes"),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod http_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn redirects_are_not_followed() {
        let target = TcpListener::bind("127.0.0.1:0").expect("target bind");
        target.set_nonblocking(true).expect("nonblocking");
        let target_port = target.local_addr().expect("target addr").port();
        let source = TcpListener::bind("127.0.0.1:0").expect("source bind");
        let source_port = source.local_addr().expect("source addr").port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = source.accept().expect("accept");
            let mut buffer = [0_u8; 1024];
            let _ = stream.read(&mut buffer);
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target_port}/secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(response.as_bytes());
        });
        let http = HttpClient::new(&NetConfig::default());
        let result = http.get_text(&format!("http://127.0.0.1:{source_port}/start"), 1024);
        let _ = server.join();
        assert!(result.is_err(), "redirect must fail, got {result:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert!(target.accept().is_err(), "redirect target must not be contacted");
    }

    #[test]
    fn slow_server_hits_total_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let server = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut buffer = [0_u8; 1024];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n");
            for _ in 0..20 {
                if stream.write_all(b"x").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        });
        let config = NetConfig { connect_timeout_secs: 1, read_timeout_secs: 2, total_timeout_secs: 1, ..NetConfig::default() };
        let http = HttpClient::new(&config);
        let started = Instant::now();
        let result = http.get_text(&format!("http://127.0.0.1:{port}/"), 1024);
        assert!(result.is_err(), "slow body must time out");
        assert!(started.elapsed() < Duration::from_secs(4), "timeout took too long: {:?}", started.elapsed());
        let _ = server.join();
    }

    #[test]
    fn cache_profile_stays_bounded() {
        let mut config = NetConfig::default();
        assert!(config.video_cache_mb <= 48);
        for quality in [LinkQuality::Good, LinkQuality::Idle, LinkQuality::Slow, LinkQuality::Poor, LinkQuality::Offline] {
            let profile = config.profile(quality);
            assert!(profile.mpv_cache_mb <= 256);
            assert!(profile.cover_in_flight <= 16);
        }
        config.video_cache_mb = 9999;
        assert_eq!(config.profile(LinkQuality::Good).mpv_cache_mb, 256);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(health: &Health) -> LinkStatus {
        health.status(1000)
    }

    #[test]
    fn starts_idle() {
        let health = Health::default();
        assert_eq!(status(&health).quality, LinkQuality::Idle);
        assert!(!status(&health).quality.is_problem());
    }

    #[test]
    fn fast_successes_are_good() {
        let mut health = Health::default();
        for _ in 0..5 {
            health.record(true, 120, None);
        }
        let status = status(&health);
        assert_eq!(status.quality, LinkQuality::Good);
        assert_eq!(status.success_pct, 100);
        assert_eq!(status.avg_ms, 120);
    }

    #[test]
    fn slow_responses_warn_before_they_fail() {
        let mut health = Health::default();
        health.record(true, 1500, None);
        assert_eq!(status(&health).quality, LinkQuality::Slow);
        health.record(true, 1500, None);
        assert_eq!(status(&health).quality, LinkQuality::Slow);
        assert!(status(&health).quality.is_problem());
    }

    #[test]
    fn repeated_failures_move_from_poor_to_offline() {
        let mut health = Health::default();
        health.record(true, 80, None);
        health.record(false, 5000, Some("request timed out".to_owned()));
        health.record(false, 5000, Some("request timed out".to_owned()));
        let poor = status(&health);
        assert_eq!(poor.quality, LinkQuality::Poor);
        assert_eq!(poor.last_error.as_deref(), Some("request timed out"));
        health.record(false, 5000, Some("request timed out".to_owned()));
        assert_eq!(status(&health).quality, LinkQuality::Offline);
        // Recovery clears the warning once fresh requests succeed.
        for _ in 0..8 {
            health.record(true, 90, None);
        }
        assert_eq!(status(&health).quality, LinkQuality::Good);
    }

    #[test]
    fn flaky_link_is_poor_even_without_a_long_failure_streak() {
        let mut health = Health::default();
        health.record(true, 100, None);
        health.record(false, 200, Some("connection refused".to_owned()));
        health.record(true, 100, None);
        health.record(false, 200, Some("connection refused".to_owned()));
        let result = status(&health);
        assert_eq!(result.quality, LinkQuality::Poor);
        assert_eq!(result.success_pct, 50);
    }
}
