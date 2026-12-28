//! Save-sync outcomes around a play session. Nothing about a save is settled silently
//! (Pau, 2026-12-16): when RomM can't be reached, both copies changed, or a save is gone from
//! RomM, the player is asked, before Play (the UI's `check_saves`) or after the game closes
//! (a `save-question` event).

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::saves::{Conflict, Report};

/// When the player is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    #[default]
    BeforePlay,
    AfterPlay,
}

/// What the player has to decide about one game's saves. Empty: nothing.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SaveQuestion {
    pub game_id: String,
    pub when: When,
    /// Why the saves could not sync with RomM (unreachable, signed out, a failed transfer).
    pub unreachable: Option<String>,
    /// The reason is the RomM sign-in: signing in again fixes it.
    pub sign_in: bool,
    /// This device has a save for the game.
    pub has_save: bool,
    /// Changed on this device and on RomM since the last sync.
    pub conflicts: Vec<Conflict>,
    /// On RomM at the last sync, gone from it now.
    pub gone_from_romm: Vec<Conflict>,
    /// Saves on this device the game wouldn't start with unless the player says so.
    pub unused: Option<crate::save_match::Unused>,
    /// The port or emulator about to start.
    pub program: String,
}

impl SaveQuestion {
    pub fn new(game_id: &str, when: When, result: Result<Report, String>, has_save: bool) -> Self {
        let mut q = Self { game_id: game_id.into(), when, has_save, ..Self::default() };
        match result {
            Err(e) => q.unreachable = Some(e),
            Ok(r) => {
                q.unreachable = r.errors.into_iter().next();
                q.conflicts = r.conflicts;
                q.gone_from_romm = r.gone_from_romm;
            }
        }
        q.sign_in = q.unreachable.as_deref().is_some_and(|e| e.contains("Sign in again"));
        q
    }

    pub fn is_empty(&self) -> bool {
        self.unreachable.is_none() && self.conflicts.is_empty() && self.gone_from_romm.is_empty() && self.unused.is_none()
    }
}

/// The sync just before the game starts. The UI asked the player already (`check_saves`), so
/// anything still undecided stops the launch; Play asks again. `offline`: the player chose to
/// play with this device's save while RomM couldn't be reached.
pub fn before_play(result: Result<Report, String>, offline: bool) -> Result<Vec<String>, String> {
    let q = SaveQuestion::new("", When::BeforePlay, result, true);
    if !q.conflicts.is_empty() || !q.gone_from_romm.is_empty() {
        return Err("Your saves need a decision. Press Play again to choose.".into());
    }
    match q.unreachable {
        None => Ok(Vec::new()),
        Some(e) if offline => Ok(vec![format!("Playing with this device's save. It syncs with RomM next time ({e}).")]),
        Some(e) => Err(format!("Saves could not sync: {e}. Press Play again to choose what to do.")),
    }
}

/// After the game closed: asks the player about anything the sync couldn't settle.
pub fn after_play(app: &AppHandle, game_id: &str, result: Result<Report, String>) {
    let q = SaveQuestion::new(game_id, When::AfterPlay, result, true);
    if !q.is_empty() {
        log::info!("game {game_id}: asking about its saves after play: {q:?}");
        let _ = app.emit("save-question", &q);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conflict() -> Report {
        Report {
            conflicts: vec![Conflict {
                game_id: "romm:1".into(), game: "Example".into(), file_name: "Example.sav".into(),
                device_modified: 10, romm_modified: 20,
            }],
            ..Report::default()
        }
    }

    #[test]
    fn undecided_saves_stop_launch_until_the_player_chooses() {
        assert!(before_play(Ok(conflict()), true).unwrap_err().contains("Press Play again"));
        let gone = Report { gone_from_romm: conflict().conflicts, ..Report::default() };
        assert!(before_play(Ok(gone), true).is_err());
        assert!(before_play(Ok(Report::default()), false).unwrap().is_empty());
    }

    #[test]
    fn offline_play_needs_the_players_yes() {
        assert!(before_play(Err("RomM can't be reached".into()), false).is_err());
        let notes = before_play(Err("RomM can't be reached".into()), true).unwrap();
        assert!(notes[0].contains("this device's save"));
        let report = Report { errors: vec!["upload refused".into()], ..Report::default() };
        assert!(before_play(Ok(report), false).unwrap_err().contains("upload refused"));
    }

    #[test]
    fn questions_name_what_to_decide() {
        let q = SaveQuestion::new("romm:1", When::AfterPlay, Ok(conflict()), true);
        assert_eq!(q.conflicts.len(), 1);
        assert!(!q.is_empty());
        assert!(SaveQuestion::new("romm:1", When::AfterPlay, Ok(Report::default()), true).is_empty());
        let q = SaveQuestion::new("romm:1", When::BeforePlay, Err(crate::romm::SIGN_IN_EXPIRED.into()), false);
        assert!(q.sign_in && q.unreachable.is_some());
        assert!(!SaveQuestion::new("romm:1", When::BeforePlay, Err("timed out".into()), false).sign_in);
    }
}
