//! A line-oriented log file, for a program that has no console window.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
use std::time::Duration;

/// Appends timestamped lines to one file. A file that cannot be opened
/// gives a log that drops every line, so logging never fails a program
/// that has worse problems.
pub struct Log(Mutex<Option<std::fs::File>>);

impl Log {
    #[must_use]
    pub fn open(path: &Path) -> Self {
        let file = OpenOptions::new().create(true).append(true).open(path).ok();
        Self(Mutex::new(file))
    }

    /// A log that keeps nothing (for tests).
    #[must_use]
    pub fn disabled() -> Self {
        Self(Mutex::new(None))
    }

    pub fn line(&self, text: impl AsRef<str>) {
        if let Ok(mut file) = self.0.lock() {
            if let Some(f) = file.as_mut() {
                let _ = writeln!(f, "{} {}", iso_utc(SystemTime::now()), text.as_ref());
            }
        }
    }
}

/// `2026-12-01T09:31:19Z`, the format the command-line tool's `--out` files use.
#[must_use]
pub fn iso_utc(now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (y, m, d) = civil_from_days(i64::try_from(secs / 86_400).unwrap_or_default());
    let (hh, mm, ss) = (secs % 86_400 / 3_600, secs % 3_600 / 60, secs % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Year, month and day of a day number counted from 1970-01-01 (proleptic
/// Gregorian; the "days from civil" algorithm run backwards).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, u32::try_from(m).unwrap_or(1), u32::try_from(d).unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> String {
        iso_utc(UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn the_epoch_is_a_thursday_we_do_not_print() {
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn leap_days_and_year_ends_come_out_right() {
        // 2024-02-29 00:00:00Z, 2024-12-31 23:59:59Z, 2025-01-01T00:00:00Z, 2100-03-01 (not a leap year)
        assert_eq!(at(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(at(1_735_689_599), "2024-12-31T23:59:59Z");
        assert_eq!(at(1_735_689_600), "2025-01-01T00:00:00Z");
        assert_eq!(at(4_107_542_400), "2100-03-01T00:00:00Z");
        assert_eq!(at(1_768_465_479), "2026-01-15T08:24:39Z");
    }

    #[test]
    fn lines_go_to_the_file_in_order() {
        let dir = std::env::temp_dir().join(format!("uwctl-tray-log-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tray.log");
        let log = Log::open(&path);
        log.line("first");
        log.line("second 0x741");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" first"), "{lines:?}");
        assert!(lines[1].ends_with(" second 0x741"), "{lines:?}");
        assert_eq!(lines[0].len(), "2026-12-01T09:31:19Z ".len() + "first".len());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_unopenable_file_is_not_an_error() {
        let log = Log::open(Path::new(r"Z:\no\such\dir\tray.log"));
        log.line("dropped");
        Log::disabled().line("dropped");
    }
}
