//! Paths, files and time.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

/// Prefix for every system path. Empty in normal use; the test harness sets GHELPER_ROOT to run the
/// service and ghacer against a fake /sys, /run and /var/lib.
pub fn root() -> &'static str {
    static ROOT: OnceLock<String> = OnceLock::new();
    ROOT.get_or_init(|| std::env::var("GHELPER_ROOT").unwrap_or_default())
}

pub fn sys(path: &str) -> PathBuf {
    PathBuf::from(format!("{}{}", root(), path))
}

/// /var/lib/ghelper-acer, where config.json and crash.log live (systemd's StateDirectory).
pub fn app_dir() -> PathBuf {
    sys("/var/lib/ghelper-acer")
}

pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// A file's first line, trimmed; None when it can't be read.
pub fn read(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.lines().next().unwrap_or("").trim().to_string())
}

/// Seconds since boot including time asleep (CLOCK_BOOTTIME), from /proc/uptime.
pub fn uptime() -> Option<f64> {
    std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()
}
