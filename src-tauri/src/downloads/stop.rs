//! A stop signal for one running job: pause (keep what was downloaded) or cancel (throw it away).

use std::sync::atomic::{AtomicU8, Ordering};

use tokio::sync::Notify;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Pause,
    Cancel,
}

#[derive(Default)]
pub struct Stop {
    reason: AtomicU8,
    notify: Notify,
}

const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

impl Stop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the job to stop. A cancel wins over an earlier pause.
    pub fn request(&self, reason: Reason) {
        let v = match reason {
            Reason::Pause => PAUSE,
            Reason::Cancel => CANCEL,
        };
        self.reason.fetch_max(v, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn reason(&self) -> Option<Reason> {
        match self.reason.load(Ordering::SeqCst) {
            PAUSE => Some(Reason::Pause),
            CANCEL => Some(Reason::Cancel),
            _ => None,
        }
    }

    /// Resolves once a stop has been requested.
    pub async fn wait(&self) {
        loop {
            // Created before the check, so a request in between still wakes it.
            let notified = self.notify.notified();
            if self.reason().is_some() {
                return;
            }
            notified.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_wins_over_pause() {
        let s = Stop::new();
        assert_eq!(s.reason(), None);
        s.request(Reason::Pause);
        assert_eq!(s.reason(), Some(Reason::Pause));
        s.request(Reason::Cancel);
        s.request(Reason::Pause);
        assert_eq!(s.reason(), Some(Reason::Cancel));
    }

    #[tokio::test]
    async fn wait_wakes_on_request() {
        let s = std::sync::Arc::new(Stop::new());
        let s2 = s.clone();
        let waiter = tokio::spawn(async move { s2.wait().await });
        tokio::task::yield_now().await;
        s.request(Reason::Pause);
        waiter.await.unwrap();
    }
}
