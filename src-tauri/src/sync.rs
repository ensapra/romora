//! Deciding which way a save goes when a game starts or exits.
//!
//! Each side reports a content hash and modification time. The hash recorded at the
//! last successful sync tells us which side changed since then. When both changed, or the
//! save vanished from RomM, the player decides (Pau, 2026-12-16): nothing is settled silently.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveState {
    pub sha1: String,
    /// Unix seconds.
    pub modified: i64,
}

/// The player's answer for one save file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// This device's copy wins and goes to RomM.
    Device,
    /// RomM's copy wins and comes to this device.
    Romm,
    /// The save stays on this device only and is not uploaded again.
    Here,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncAction {
    Nothing,
    Upload,
    Download,
    /// Both sides changed: the player chooses.
    AskPlayer,
    /// RomM had this save after the last sync and no longer does: the player chooses.
    AskRemoved,
    /// The player chose to keep it on this device only.
    KeepHere,
}

/// `last_synced` is the hash both sides had after the previous sync, if any. `local_only`:
/// the player kept this save on this device only. `keep`: the player's answer, if asked.
pub fn decide(
    local: Option<&SaveState>,
    remote: Option<&SaveState>,
    last_synced: Option<&str>,
    local_only: bool,
    keep: Option<Keep>,
) -> SyncAction {
    match (local, remote) {
        (None, None) => SyncAction::Nothing,
        (Some(_), None) if local_only => SyncAction::Nothing,
        // Never on RomM yet: nothing to lose, it goes up.
        (Some(_), None) if last_synced.is_none() => SyncAction::Upload,
        (Some(_), None) => match keep {
            Some(Keep::Device) => SyncAction::Upload,
            Some(Keep::Here) => SyncAction::KeepHere,
            _ => SyncAction::AskRemoved,
        },
        // Nothing here: RomM's save is used straight away (Pau, 2026-12-16).
        (None, Some(_)) => SyncAction::Download,
        (Some(l), Some(r)) if l.sha1 == r.sha1 => SyncAction::Nothing,
        (Some(l), Some(r)) => {
            let local_changed = last_synced != Some(l.sha1.as_str());
            let remote_changed = last_synced != Some(r.sha1.as_str());
            match (local_changed && !local_only, remote_changed || local_only) {
                (true, false) => SyncAction::Upload,
                (false, true) if !local_only => SyncAction::Download,
                // Both changed (or no history, or a save kept here meets one on RomM).
                _ => match keep {
                    Some(Keep::Device) => SyncAction::Upload,
                    Some(Keep::Romm) => SyncAction::Download,
                    _ => SyncAction::AskPlayer,
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(hash: &str, modified: i64) -> SaveState {
        SaveState { sha1: hash.into(), modified }
    }

    #[test]
    fn one_side_only() {
        assert_eq!(decide(Some(&s("a", 1)), None, None, false, None), SyncAction::Upload);
        assert_eq!(decide(None, Some(&s("a", 1)), None, false, None), SyncAction::Download);
        assert_eq!(decide(None, Some(&s("a", 1)), Some("b"), false, None), SyncAction::Download);
        assert_eq!(decide(None, None, None, false, None), SyncAction::Nothing);
    }

    #[test]
    fn only_local_changed_uploads() {
        assert_eq!(decide(Some(&s("new", 1)), Some(&s("old", 9)), Some("old"), false, None), SyncAction::Upload);
    }

    #[test]
    fn only_remote_changed_downloads() {
        assert_eq!(decide(Some(&s("old", 9)), Some(&s("new", 1)), Some("old"), false, None), SyncAction::Download);
    }

    #[test]
    fn both_changed_always_asks_until_answered() {
        let (l, r) = (s("l", 200), s("r", 100));
        assert_eq!(decide(Some(&l), Some(&r), Some("x"), false, None), SyncAction::AskPlayer);
        assert_eq!(decide(Some(&l), Some(&r), None, false, None), SyncAction::AskPlayer);
        assert_eq!(decide(Some(&l), Some(&r), Some("x"), false, Some(Keep::Device)), SyncAction::Upload);
        assert_eq!(decide(Some(&l), Some(&r), Some("x"), false, Some(Keep::Romm)), SyncAction::Download);
    }

    #[test]
    fn a_save_gone_from_romm_is_asked_about() {
        let l = s("a", 1);
        assert_eq!(decide(Some(&l), None, Some("a"), false, None), SyncAction::AskRemoved);
        assert_eq!(decide(Some(&l), None, Some("a"), false, Some(Keep::Device)), SyncAction::Upload);
        assert_eq!(decide(Some(&l), None, Some("a"), false, Some(Keep::Here)), SyncAction::KeepHere);
        // Kept here: not asked again.
        assert_eq!(decide(Some(&s("b", 2)), None, Some("a"), true, None), SyncAction::Nothing);
    }

    #[test]
    fn a_save_kept_here_meeting_one_on_romm_is_asked_about() {
        assert_eq!(decide(Some(&s("a", 1)), Some(&s("b", 2)), Some("a"), true, None), SyncAction::AskPlayer);
    }

    #[test]
    fn identical_saves_do_nothing() {
        assert_eq!(decide(Some(&s("a", 1)), Some(&s("a", 2)), None, false, None), SyncAction::Nothing);
    }
}
