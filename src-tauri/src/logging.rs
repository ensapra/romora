//! Romora's log: plain text lines in `<app log dir>/romora.log`, rotated at 1 MiB with two
//! older files kept, so the log never grows past about 3 MiB.
//!
//! Everything goes through the `log` crate: `log::info!` and friends in Rust, and the
//! `log_from_ui` command for the interface. Romora's own lines are kept from `info` up,
//! other crates' only from `warn`. Tokens and passwords are masked before a line is
//! written (see [`crate::report::mask_tokens`]); the bug report scrubs further.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

pub const FILE: &str = "romora.log";
/// Size at which the current file is rotated.
const MAX_BYTES: u64 = 1024 * 1024;
/// Files kept in all: `romora.log`, `romora.1.log`, `romora.2.log`.
const KEEP: usize = 3;

/// The file name for generation `n` (0 is the current file).
fn generation(dir: &Path, n: usize) -> PathBuf {
    if n == 0 { dir.join(FILE) } else { dir.join(format!("romora.{n}.log")) }
}

/// Moves `romora.log` to `romora.1.log`, `romora.1.log` to `romora.2.log`, and so on; the
/// oldest file is dropped.
fn rotate(dir: &Path) {
    let _ = std::fs::remove_file(generation(dir, KEEP - 1));
    for n in (0..KEEP - 1).rev() {
        let _ = std::fs::rename(generation(dir, n), generation(dir, n + 1));
    }
}

struct Writer {
    dir: PathBuf,
    file: Option<File>,
    size: u64,
}

impl Writer {
    fn open(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let path = generation(&dir, 0);
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        Self { dir, file, size }
    }

    fn write_line(&mut self, line: &str) {
        if self.size + line.len() as u64 > MAX_BYTES && self.size > 0 {
            self.file = None;
            rotate(&self.dir);
            *self = Self::open(std::mem::take(&mut self.dir));
        }
        if let Some(f) = &mut self.file {
            if f.write_all(line.as_bytes()).is_ok() {
                self.size += line.len() as u64;
            }
        }
    }
}

pub struct FileLog {
    writer: Mutex<Writer>,
}

impl FileLog {
    pub fn new(dir: PathBuf) -> Self {
        Self { writer: Mutex::new(Writer::open(dir)) }
    }

    fn own(target: &str) -> bool {
        target.starts_with("romora") || target == "ui"
    }
}

impl Log for FileLog {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= if Self::own(m.target()) { Level::Info } else { Level::Warn }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format_line(crate::favourites::now_ms(), record.level(), record.target(), &record.args().to_string());
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Ok(mut w) = self.writer.lock() {
            w.write_line(&line);
        }
    }

    fn flush(&self) {
        if let Ok(mut w) = self.writer.lock() {
            if let Some(f) = &mut w.file {
                let _ = f.flush();
            }
        }
    }
}

/// One log line: `2026-12-03T21:58:44.120Z WARN  launcher: message`, ending in a newline.
/// Line breaks inside the message are indented so every entry starts with a timestamp.
pub fn format_line(ms: u64, level: Level, target: &str, message: &str) -> String {
    let target = target.strip_prefix("romora_lib::").unwrap_or(target);
    let message = crate::report::mask_tokens(message.trim_end()).replace('\n', "\n    ");
    format!("{} {:<5} {target}: {message}\n", timestamp(ms), level)
}

/// UTC time as ISO 8601 with milliseconds, without a date library.
pub fn timestamp(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    // Days since 1970 to a civil date (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{:03}Z", ms % 1000)
}

/// Starts logging to `dir`, and logs panics before the process ends. Safe to call once;
/// later calls are ignored.
pub fn init(dir: PathBuf) {
    if log::set_boxed_logger(Box::new(FileLog::new(dir))).is_err() {
        return;
    }
    log::set_max_level(LevelFilter::Info);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!(target: "romora_lib::panic", "{info}");
        log::logger().flush();
        previous(info);
    }));
}

/// The newest log text, oldest line first, at most `max_bytes` long and cut at a line
/// start. Reads the rotated files too when the current one is short.
pub fn recent(dir: &Path, max_bytes: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut total = 0;
    for n in 0..KEEP {
        if total >= max_bytes {
            break;
        }
        let Ok(bytes) = std::fs::read(generation(dir, n)) else { continue };
        total += bytes.len();
        parts.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    parts.reverse();
    let all = parts.concat();
    if all.len() <= max_bytes {
        return all;
    }
    let mut start = all.len() - max_bytes;
    while !all.is_char_boundary(start) {
        start += 1;
    }
    match all[start..].find('\n') {
        Some(i) => all[start + i + 1..].to_string(),
        None => all[start..].to_string(),
    }
}

/// A line from the interface, such as an uncaught error or a failed command.
#[tauri::command]
pub fn log_from_ui(level: String, message: String) {
    let level = match level.as_str() {
        "error" => Level::Error,
        "warn" => Level::Warn,
        _ => Level::Info,
    };
    // Keep one bad loop in the UI from filling the log.
    let message: String = message.chars().take(4000).collect();
    log::log!(target: "ui", level, "{message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn timestamps_are_utc_iso() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00.000Z");
        // 2026-12-03T21:58:44.120Z
        assert_eq!(timestamp(1_796_335_124_120), "2026-12-03T21:58:44.120Z");
        assert_eq!(timestamp(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn lines_are_one_entry_each_and_masked() {
        let l = format_line(0, Level::Warn, "romora_lib::saves", "failed\nwith Bearer abcdefghijklmnop");
        assert_eq!(l, "1970-01-01T00:00:00.000Z WARN  saves: failed\n    with Bearer <redacted>\n");
    }

    #[test]
    fn rotates_and_keeps_three_files() {
        let dir = temp("rotate");
        let mut w = Writer::open(dir.clone());
        let line = format!("{}\n", "x".repeat(1023));
        for _ in 0..(1024 * 3 + 10) {
            w.write_line(&line);
        }
        drop(w);
        assert!(generation(&dir, 0).exists());
        assert!(generation(&dir, 1).exists());
        assert!(generation(&dir, 2).exists());
        assert!(!dir.join("romora.3.log").exists());
        for n in 0..KEEP {
            assert!(std::fs::metadata(generation(&dir, n)).unwrap().len() <= MAX_BYTES);
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn recent_reads_across_files_and_cuts_at_a_line() {
        let dir = temp("recent");
        std::fs::write(generation(&dir, 1), "old 1\nold 2\n").unwrap();
        std::fs::write(generation(&dir, 0), "new 1\nnew 2\n").unwrap();
        assert_eq!(recent(&dir, 1000), "old 1\nold 2\nnew 1\nnew 2\n");
        assert_eq!(recent(&dir, 14), "new 1\nnew 2\n");
        assert_eq!(recent(&temp("empty"), 100), "");
        std::fs::remove_dir_all(dir).ok();
    }
}
