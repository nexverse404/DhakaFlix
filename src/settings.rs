//! Persistent preferences and library state, stored as JSON in the user's
//! data directory.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::player::tracks::SubtitleStyle;

pub const SCHEMA_VERSION: u32 = 2;

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// False until the first-run credits dialog has been shown and closed.
    pub credits_seen: bool,
    pub volume: f64,
    /// Forward video cache limit in MiB.
    pub video_cache_mb: u32,
    pub speed: f64,
    pub auto_next: bool,
    /// VLC audio output device name, or empty for the system default device.
    pub audio_device: String,
    /// Canonical language name (e.g. `Bengali`), or empty for automatic choice.
    pub audio_language: String,
    pub subtitle_language: String,
    pub subtitles_enabled: bool,
    pub sub_style: SubtitleStyle,
    pub hardware_decode: bool,
    pub warn_slow: bool,
    pub remember_position: bool,
    pub search_history: Vec<String>,
    /// Most recently opened title ids, newest first.
    pub recent: Vec<u64>,
    pub favorites: Vec<u64>,
    /// Resume position in seconds, keyed by title id.
    pub progress: HashMap<u64, f64>,
    /// Last played file id per series title, used for “next up”.
    pub series_progress: HashMap<u64, u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            credits_seen: false,
            volume: 100.0,
            video_cache_mb: 48,
            speed: 1.0,
            auto_next: true,
            audio_device: String::new(),
            audio_language: String::new(),
            subtitle_language: String::new(),
            subtitles_enabled: true,
            sub_style: SubtitleStyle::default(),
            hardware_decode: true,
            warn_slow: true,
            remember_position: true,
            search_history: Vec::new(),
            recent: Vec::new(),
            favorites: Vec::new(),
            progress: HashMap::new(),
            series_progress: HashMap::new(),
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        self.schema_version = SCHEMA_VERSION;
        self.video_cache_mb = self.video_cache_mb.clamp(16, 256);
        if !self.volume.is_finite() {
            self.volume = 100.0;
        }
        self.volume = self.volume.clamp(0.0, 130.0);
        if !self.speed.is_finite() || self.speed <= 0.0 {
            self.speed = 1.0;
        }
        self.speed = self.speed.clamp(0.25, 4.0);
        self.audio_device = self.audio_device.trim().to_owned();
        self.sub_style.clamp();
        self.search_history.truncate(12);
        self.recent.truncate(40);
        self.favorites.truncate(500);
        self.progress.retain(|_, pos| pos.is_finite() && *pos > 0.0);
    }

    /// Loads `settings.json` from `dir`, falling back to defaults when it is
    /// missing or unreadable. A corrupt file is kept as `.bak` so it is not
    /// silently overwritten on the next save.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(mut settings) => {
                settings.sanitize();
                settings
            }
            Err(error) => {
                crate::logging::error(format!("settings.json is unreadable: {error}"));
                // Keep an older backup when one exists instead of overwriting it.
                let mut backup = dir.join("settings.json.bak");
                let mut index = 1_u32;
                while backup.exists() && index < 20 {
                    backup = dir.join(format!("settings.json.bak.{index}"));
                    index += 1;
                }
                let _ = fs::rename(&path, backup);
                Self::default()
            }
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let path = dir.join("settings.json");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        write_atomic(&path, text.as_bytes())
    }

    pub fn touch_recent(&mut self, title_id: u64) {
        self.recent.retain(|&id| id != title_id);
        self.recent.insert(0, title_id);
        self.recent.truncate(40);
    }

    pub fn is_favorite(&self, title_id: u64) -> bool {
        self.favorites.contains(&title_id)
    }

    pub fn toggle_favorite(&mut self, title_id: u64) {
        if self.is_favorite(title_id) {
            self.favorites.retain(|&id| id != title_id);
        } else {
            self.favorites.insert(0, title_id);
        }
    }

    pub fn remember_search(&mut self, query: &str) {
        let query = query.trim();
        if query.chars().count() < 2 {
            return;
        }
        self.search_history.retain(|existing| !existing.eq_ignore_ascii_case(query));
        self.search_history.insert(0, query.to_owned());
        self.search_history.truncate(10);
    }
}

/// Writes bytes to a temp file, syncs it, then atomically replaces `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("tmp{}", std::process::id()));
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Platform-appropriate writable directory for settings, covers and cache.
#[must_use]
pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("DHAKAFLIX_DATA_DIR")
        && !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("DhakaFlix");
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join("Library").join("Application Support").join("DhakaFlix");
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("dhakaflix");
        }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("dhakaflix");
    }
    PathBuf::from(".dhakaflix")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_out_of_range_values() {
        let mut settings = Settings { volume: 900.0, speed: 0.0, video_cache_mb: 9999, ..Settings::default() };
        settings.sub_style.size = 500;
        settings.sanitize();
        assert_eq!(settings.volume, 130.0);
        assert_eq!(settings.speed, 1.0);
        assert_eq!(settings.sub_style.size, 84);
        assert_eq!(settings.video_cache_mb, 256);
        assert_eq!(settings.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = std::env::temp_dir().join(format!("dhakaflix-settings-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("settings.json");
        write_atomic(&path, b"first").expect("first write");
        write_atomic(&path, b"second").expect("second write");
        assert_eq!(fs::read_to_string(&path).expect("read"), "second");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recent_and_favorites_stay_unique() {
        let mut settings = Settings::default();
        settings.touch_recent(7);
        settings.touch_recent(8);
        settings.touch_recent(7);
        assert_eq!(settings.recent, vec![7, 8]);
        settings.toggle_favorite(7);
        assert!(settings.is_favorite(7));
        settings.toggle_favorite(7);
        assert!(!settings.is_favorite(7));
    }
}
