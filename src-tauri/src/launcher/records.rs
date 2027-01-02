//! What Romora remembers per game on this device: the chosen way to play and play time.
//! Stored as `play.json` in the app's data folder.

use crate::locks::MutexExt;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::romm::Details;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Catalog id the player picked for this game, used by Play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// Play time on this device, in seconds.
    #[serde(default)]
    pub seconds: u64,
    #[serde(default)]
    pub sessions: u32,
    /// Unix seconds when it was last played: when the last session ended, or a later save was made
    /// without Romora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played: Option<i64>,
    /// Unix seconds a session started whose saves are not synced yet (Android: Romora
    /// can't see the game close). Cleared once they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_sync: Option<i64>,
    /// The sessions behind `pending_sync`: unix seconds each started, and when the next game
    /// started in the same app if one did. What that app wrote after that is the other game's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_sessions: Vec<(i64, Option<i64>)>,
    /// What the saves are waiting in, when the player picks another way to play before they came
    /// back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_in: Option<String>,
    /// Ports: hand the port the game so it starts straight away, past its own launcher.
    /// Off by default: a port's launcher can hold settings the player needs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_to_game: bool,
}

impl Record {
    /// Sessions shorter than this are a crash or a misclick and do not count.
    pub const MIN_SESSION_SECS: u64 = 10;

    /// A session started at `since` whose saves have to come back. Noting it again, or playing on
    /// with saves still waiting, keeps the earlier start.
    pub fn wait_for_saves(&mut self, since: i64) {
        if let (Some(from), true) = (self.pending_sync, self.pending_sessions.is_empty()) {
            self.pending_sessions.push((from, None));
        }
        match self.pending_sessions.last_mut() {
            Some((from, None)) => *from = since.min(*from),
            _ => self.pending_sessions.push((since, None)),
        }
        self.pending_sync = Some(self.pending_sync.map_or(since, |from| from.min(since)));
        self.pending_in = self.choice.clone();
    }

    /// The way to play whose folder the waiting saves are in.
    pub fn waiting_in(&self) -> Option<String> {
        self.pending_in.clone().filter(|_| self.pending_sync.is_some()).or_else(|| self.choice.clone())
    }

    /// Another game starts in the same app at `now`: nothing written from then on is this one's.
    pub fn stop_waiting_from(&mut self, now: i64) {
        let Some(from) = self.pending_sync else { return };
        if self.pending_sessions.is_empty() {
            self.pending_sessions.push((from, None));
        }
        if let Some((_, to @ None)) = self.pending_sessions.last_mut() {
            *to = Some(now);
        }
    }

    /// Saves of a session that is over already, which ended at `at`: nothing written after it
    /// counts as this game's.
    pub fn wait_for_ended_session(&mut self, at: i64) {
        self.wait_for_saves(at);
        self.stop_waiting_from(at + 1);
    }

    /// Whether what waits is only from sessions that are over: nothing is being played.
    pub fn only_ended_sessions(&self) -> bool {
        !self.pending_sessions.is_empty() && self.pending_sessions.iter().all(|(_, to)| to.is_some())
    }

    /// Its saves came back.
    pub fn saves_are_back(&mut self) {
        self.pending_sync = None;
        self.pending_sessions.clear();
        self.pending_in = None;
    }

    /// Whether a file changed at `at` was written in a session whose saves are waiting. From a
    /// little before each started: file times are coarse on some storage.
    pub fn wrote(&self, at: SystemTime) -> bool {
        let Ok(at) = at.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()) else { return false };
        let open = [(self.pending_sync.unwrap_or(i64::MAX), None)];
        let sessions = if self.pending_sessions.is_empty() { &open[..] } else { &self.pending_sessions };
        sessions.iter().any(|(from, to)| at >= from.saturating_sub(2) as f64 && to.is_none_or(|to| at <= to as f64))
    }

    /// The game was played at `at` (unix seconds). Returns whether that is news.
    pub fn played_at(&mut self, at: i64) -> bool {
        let news = at > 0 && self.last_played.is_none_or(|t| at > t);
        if news {
            self.last_played = Some(at);
        }
        news
    }

    pub fn add_session(&mut self, seconds: u64, ended_at: i64) -> bool {
        if seconds < Self::MIN_SESSION_SECS {
            return false;
        }
        self.seconds += seconds;
        self.sessions += 1;
        self.last_played = Some(ended_at);
        true
    }

    /// Shows the best of RomM and this device: RomM counts every device that reports to it,
    /// this device counts every session here, so the larger of the two never double counts.
    pub fn merge_into(&self, d: &mut Details) {
        let mine = self.seconds / 60;
        if self.sessions > 0 {
            d.minutes_played = Some(d.minutes_played.map_or(mine, |m| m.max(mine)));
        }
        if let Some(t) = self.last_played {
            let newer = d.last_played.as_deref().and_then(crate::romm::parse_time).is_none_or(|r| t > r);
            if newer {
                d.last_played = Some(iso(t));
            }
        }
    }
}

/// ISO 8601 (UTC) for unix seconds, the inverse of `romm::parse_time`.
pub fn iso(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs % 3600 / 60, secs % 60)
}

pub struct Records {
    file: PathBuf,
    games: Mutex<BTreeMap<String, Record>>,
}

impl Records {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("play.json");
        let games = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self { file, games: Mutex::new(games) }
    }

    pub fn get(&self, id: &str) -> Record {
        self.games.locked().get(id).cloned().unwrap_or_default()
    }

    /// Every game with a way to play picked, and that pick.
    pub fn choices(&self) -> Vec<(String, String)> {
        let games = self.games.locked();
        games.iter().filter_map(|(id, r)| Some((id.clone(), r.choice.clone()?))).collect()
    }

    /// Games whose saves are waiting for a sync.
    pub fn pending_syncs(&self) -> Vec<String> {
        self.games.locked().iter().filter(|(_, r)| r.pending_sync.is_some()).map(|(id, _)| id.clone()).collect()
    }

    /// Those games, each with the way it was last played.
    pub fn waiting(&self) -> Vec<(String, String)> {
        let games = self.games.locked();
        games.iter().filter(|(_, r)| r.pending_sync.is_some()).filter_map(|(id, r)| Some((id.clone(), r.waiting_in()?))).collect()
    }

    /// Changes one game's record and saves the file.
    pub fn update<T>(&self, id: &str, f: impl FnOnce(&mut Record) -> T) -> Result<T, String> {
        let mut games = self.games.locked();
        let out = f(games.entry(id.to_string()).or_default());
        let text = serde_json::to_string_pretty(&*games).map_err(|e| e.to_string())?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Write then rename, so a crash never leaves half a file.
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.file).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_sessions_do_not_count() {
        let mut r = Record::default();
        assert!(!r.add_session(3, 100));
        assert_eq!(r, Record::default());
        assert!(r.add_session(600, 200));
        assert!(r.add_session(120, 900));
        assert_eq!((r.seconds, r.sessions, r.last_played), (720, 2, Some(900)));
    }

    #[test]
    fn a_session_ends_where_another_game_starts_in_the_same_app() {
        let at = |s: u64| UNIX_EPOCH + std::time::Duration::from_secs(s);
        // Noted by an older Romora: only when it started.
        let mut r = Record { pending_sync: Some(100), ..Default::default() };
        assert!(r.wrote(at(99)) && r.wrote(at(5000)) && !r.wrote(at(90)));
        r.wait_for_saves(150);
        assert_eq!(r.pending_sync, Some(100), "still waiting: the earlier start counts");
        r.stop_waiting_from(200);
        r.stop_waiting_from(300);
        assert!(r.wrote(at(150)) && r.wrote(at(200)) && !r.wrote(at(201)), "the other game's");
        // Played again before those came back.
        r.wait_for_saves(400);
        r.wait_for_saves(401);
        assert!(r.wrote(at(150)) && !r.wrote(at(300)) && r.wrote(at(9000)));
        assert_eq!(r.pending_sessions, [(100, Some(200)), (400, None)]);
        assert!(!r.only_ended_sessions(), "one is still open");
        r.stop_waiting_from(500);
        assert!(r.only_ended_sessions());
        let mut r = Record::default();
        r.wait_for_ended_session(700);
        assert!(r.only_ended_sessions() && r.wrote(at(700)) && !r.wrote(at(702)));
        r.saves_are_back();
        assert_eq!(r, Record::default());
        r.stop_waiting_from(500);
        assert_eq!(r, Record::default(), "nothing was waiting");
    }

    #[test]
    fn waiting_saves_are_looked_for_where_the_game_was_played() {
        let mut r = Record { choice: Some("ppsspp".into()), ..Default::default() };
        r.wait_for_saves(100);
        r.choice = Some("retroarch".into());
        assert_eq!(r.waiting_in().as_deref(), Some("ppsspp"));
        r.saves_are_back();
        assert_eq!(r.waiting_in().as_deref(), Some("retroarch"));
    }

    #[test]
    fn iso_round_trips_with_romm_times() {
        for t in [0, 951_782_400, 1_764_793_022, 4_107_542_399] {
            assert_eq!(crate::romm::parse_time(&iso(t)), Some(t), "{}", iso(t));
        }
        assert_eq!(iso(1_764_793_022), "2025-12-03T20:17:02Z");
    }

    #[test]
    fn merges_with_romm_details() {
        let r = Record { seconds: 3 * 3600, sessions: 4, last_played: Some(2_000_000_000), ..Default::default() };
        let mut d = Details { minutes_played: Some(60), last_played: Some(iso(1_000_000_000)), ..Default::default() };
        r.merge_into(&mut d);
        assert_eq!(d.minutes_played, Some(180));
        assert_eq!(d.last_played, Some(iso(2_000_000_000)));

        // RomM knows more (other devices): keep its numbers.
        let mut d = Details { minutes_played: Some(500), last_played: Some(iso(2_100_000_000)), ..Default::default() };
        r.merge_into(&mut d);
        assert_eq!(d.minutes_played, Some(500));
        assert_eq!(d.last_played, Some(iso(2_100_000_000)));

        // Never played here: leave RomM's (or nothing) alone.
        let mut d = Details::default();
        Record::default().merge_into(&mut d);
        assert_eq!(d.minutes_played, None);
    }

    #[test]
    fn persists_choices_and_time() {
        let dir = std::env::temp_dir().join(format!("romora-records-{}", std::process::id()));
        let records = Records::load(&dir);
        records.update("romm:1", |r| r.choice = Some("duckstation".into())).unwrap();
        records.update("romm:1", |r| r.add_session(60, 5)).unwrap();
        let back = Records::load(&dir).get("romm:1");
        assert_eq!(back.choice.as_deref(), Some("duckstation"));
        assert_eq!(back.seconds, 60);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_save_made_without_romora_moves_last_played_only_forward() {
        let mut r = Record::default();
        assert!(r.add_session(600, 1000));
        assert!(!r.played_at(900), "an older save");
        assert!(r.played_at(5000));
        assert_eq!((r.last_played, r.sessions, r.seconds), (Some(5000), 1, 600));
    }
}
