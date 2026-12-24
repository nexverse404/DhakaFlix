//! Small append-only log file for diagnostics. Failures to log never stop the app.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1024 * 1024;
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Starts logging in `data_dir/dhakaflix.log`. Rotates one old file at 1 MiB.
pub fn init(data_dir: &Path) {
    let path = data_dir.join("dhakaflix.log");
    let _ = fs::create_dir_all(data_dir);
    if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        let _ = fs::rename(&path, data_dir.join("dhakaflix.log.old"));
    }
    let _ = LOG_PATH.set(path);
}

#[must_use]
pub fn log_path() -> Option<PathBuf> {
    LOG_PATH.get().cloned()
}

pub fn write(level: &str, message: impl AsRef<str>) {
    let Some(path) = LOG_PATH.get() else { return };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |duration| duration.as_secs());
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else { return };
    let _ = writeln!(file, "{stamp} {level} {}", message.as_ref());
}

pub fn info(message: impl AsRef<str>) {
    write("INFO", message);
}

pub fn warn(message: impl AsRef<str>) {
    write("WARN", message);
}

pub fn error(message: impl AsRef<str>) {
    write("ERROR", message);
}
