//! Download speed over a short sliding window, and the time left at that speed.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Meter {
    samples: VecDeque<(Instant, u64)>,
}

impl Meter {
    /// Records that `received` bytes were on disk at `at`.
    pub fn add(&mut self, at: Instant, received: u64) {
        // A restart from zero (server ignored the range) resets the window.
        if self.samples.back().is_some_and(|&(_, r)| received < r) {
            self.samples.clear();
        }
        self.samples.push_back((at, received));
        while self.samples.len() > 2 && self.samples.front().is_some_and(|&(t, _)| at.duration_since(t) > WINDOW) {
            self.samples.pop_front();
        }
    }

    /// Bytes per second, or 0 until there is enough to tell.
    pub fn rate(&self) -> u64 {
        let (Some(&(t0, r0)), Some(&(t1, r1))) = (self.samples.front(), self.samples.back()) else { return 0 };
        let secs = t1.duration_since(t0).as_secs_f64();
        if secs < 0.5 { 0 } else { ((r1 - r0) as f64 / secs) as u64 }
    }
}

/// Seconds until `remaining` bytes arrive at `rate` bytes per second.
pub fn eta(remaining: u64, rate: u64) -> Option<u64> {
    (rate > 0).then(|| remaining.div_ceil(rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_recent_rate() {
        let t = Instant::now();
        let mut m = Meter::default();
        m.add(t, 0);
        assert_eq!(m.rate(), 0);
        m.add(t + Duration::from_secs(1), 1_000);
        m.add(t + Duration::from_secs(2), 2_000);
        assert_eq!(m.rate(), 1_000);
        // Old samples fall out of the window: now 10 000 B/s.
        for s in 3..=12 {
            m.add(t + Duration::from_secs(s), 2_000 + (s - 2) * 10_000);
        }
        assert_eq!(m.rate(), 10_000);
    }

    #[test]
    fn restart_resets() {
        let t = Instant::now();
        let mut m = Meter::default();
        m.add(t, 50_000);
        m.add(t + Duration::from_secs(1), 60_000);
        m.add(t + Duration::from_secs(2), 0);
        assert_eq!(m.rate(), 0);
    }

    #[test]
    fn time_left() {
        assert_eq!(eta(10_000, 1_000), Some(10));
        assert_eq!(eta(10_001, 1_000), Some(11));
        assert_eq!(eta(10, 0), None);
    }
}
