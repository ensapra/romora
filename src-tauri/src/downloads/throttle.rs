//! The download speed limit from Settings › Downloads, shared by every running download:
//! together they never go faster than it on average.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::locks::MutexExt;

/// Bytes per second; 0 = no limit.
static LIMIT: AtomicU64 = AtomicU64::new(0);
/// Bytes counted since the start of the current window.
static WINDOW: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
/// The window starts over after this long, so a pause doesn't bank speed for later.
const SPAN: Duration = Duration::from_secs(2);

/// Sets the limit in MB/s (0 = none).
pub fn set_limit_mbps(mbps: u32) {
    LIMIT.store(mbps as u64 * 1_000_000, Ordering::Relaxed);
    *WINDOW.locked() = None;
}

/// How long to wait after `bytes` more arrived, for the total to stay under `limit`.
fn delay(window: &mut Option<(Instant, u64)>, now: Instant, bytes: u64, limit: u64) -> Duration {
    if limit == 0 {
        return Duration::ZERO;
    }
    let (start, sent) = match *window {
        Some((start, sent)) if now.duration_since(start) < SPAN => (start, sent + bytes),
        _ => (now, bytes),
    };
    *window = Some((start, sent));
    let allowed_at = start + Duration::from_secs_f64(sent as f64 / limit as f64);
    allowed_at.saturating_duration_since(now)
}

/// Waits as long as the limit needs after `bytes` arrived.
pub async fn take(bytes: u64) {
    let limit = LIMIT.load(Ordering::Relaxed);
    if limit == 0 {
        return;
    }
    let wait = delay(&mut WINDOW.locked(), Instant::now(), bytes, limit);
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_the_total_under_the_limit() {
        let mut w = None;
        let t = Instant::now();
        assert!(delay(&mut w, t, 1_000_000, 0).is_zero());
        // 1 MB/s: the first 1 MB may arrive now but means waiting a second.
        assert_eq!(delay(&mut w, t, 1_000_000, 1_000_000), Duration::from_secs(1));
        // Half a second later, another 1 MB is due at 2 s: wait 1.5 s.
        assert_eq!(delay(&mut w, t + Duration::from_millis(500), 1_000_000, 1_000_000), Duration::from_millis(1500));
        // A new window after a pause starts fresh.
        assert_eq!(delay(&mut w, t + Duration::from_secs(10), 500_000, 1_000_000), Duration::from_millis(500));
    }
}
