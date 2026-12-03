//! Deciding which way a save goes when a game exits.
//!
//! Each side reports a content hash and modification time. The hash recorded at the
//! last successful sync tells us which side changed since then.

use serde::Serialize;

use crate::settings::ConflictPolicy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveState {
    pub sha1: String,
    /// Unix seconds.
    pub modified: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncAction {
    Nothing,
    Upload,
    Download,
    /// Both sides changed and the policy is to ask the player.
    AskPlayer,
}

/// `last_synced` is the hash both sides had after the previous sync, if any.
pub fn decide(
    local: Option<&SaveState>,
    remote: Option<&SaveState>,
    last_synced: Option<&str>,
    policy: ConflictPolicy,
) -> SyncAction {
    match (local, remote) {
        (None, None) => SyncAction::Nothing,
        (Some(_), None) => SyncAction::Upload,
        (None, Some(_)) => SyncAction::Download,
        (Some(l), Some(r)) if l.sha1 == r.sha1 => SyncAction::Nothing,
        (Some(l), Some(r)) => {
            let local_changed = last_synced != Some(l.sha1.as_str());
            let remote_changed = last_synced != Some(r.sha1.as_str());
            match (local_changed, remote_changed) {
                (true, false) => SyncAction::Upload,
                (false, true) => SyncAction::Download,
                // Both changed (or no history): a real conflict.
                _ => match policy {
                    ConflictPolicy::KeepLocal => SyncAction::Upload,
                    ConflictPolicy::KeepRemote => SyncAction::Download,
                    ConflictPolicy::Ask => SyncAction::AskPlayer,
                    ConflictPolicy::KeepNewest if l.modified >= r.modified => SyncAction::Upload,
                    ConflictPolicy::KeepNewest => SyncAction::Download,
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
        assert_eq!(decide(Some(&s("a", 1)), None, None, ConflictPolicy::default()), SyncAction::Upload);
        assert_eq!(decide(None, Some(&s("a", 1)), None, ConflictPolicy::default()), SyncAction::Download);
        assert_eq!(decide(None, None, None, ConflictPolicy::default()), SyncAction::Nothing);
    }

    #[test]
    fn only_local_changed_uploads() {
        let a = decide(Some(&s("new", 1)), Some(&s("old", 9)), Some("old"), ConflictPolicy::KeepRemote);
        assert_eq!(a, SyncAction::Upload);
    }

    #[test]
    fn only_remote_changed_downloads() {
        let a = decide(Some(&s("old", 9)), Some(&s("new", 1)), Some("old"), ConflictPolicy::KeepLocal);
        assert_eq!(a, SyncAction::Download);
    }

    #[test]
    fn conflict_follows_policy() {
        let l = s("l", 200);
        let r = s("r", 100);
        assert_eq!(decide(Some(&l), Some(&r), Some("x"), ConflictPolicy::KeepNewest), SyncAction::Upload);
        assert_eq!(decide(Some(&r), Some(&l), Some("x"), ConflictPolicy::KeepNewest), SyncAction::Download);
        assert_eq!(decide(Some(&l), Some(&r), Some("x"), ConflictPolicy::KeepRemote), SyncAction::Download);
        assert_eq!(decide(Some(&l), Some(&r), None, ConflictPolicy::Ask), SyncAction::AskPlayer);
    }

    #[test]
    fn identical_saves_do_nothing() {
        assert_eq!(decide(Some(&s("a", 1)), Some(&s("a", 2)), None, ConflictPolicy::Ask), SyncAction::Nothing);
    }
}
