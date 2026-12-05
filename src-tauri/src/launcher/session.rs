//! Save-sync outcomes that must be visible during a play session. A successful request
//! can still contain errors or conflicts; those are not a successful sync.

use crate::saves::Report;

/// Respect the player's "ask" policy before an emulator can change a conflicted save.
/// Network failures remain warnings so already-installed games can be played offline.
pub fn before_play(result: Result<Report, String>) -> Result<Vec<String>, String> {
    if result.as_ref().is_ok_and(|r| !r.conflicts.is_empty()) {
        return Err("Your saves have a conflict. Open Saves, choose which copy to keep, then play again.".into());
    }
    Ok(warnings(result, "before playing"))
}

pub fn after_play(result: Result<Report, String>) -> Vec<String> {
    warnings(result, "after playing")
}

fn warnings(result: Result<Report, String>, when: &str) -> Vec<String> {
    match result {
        Err(e) => vec![format!("Saves were not synced {when}: {e}")],
        Ok(report) => {
            let mut notes: Vec<_> = report.errors.into_iter()
                .map(|e| format!("Saves were not synced {when}: {e}"))
                .collect();
            if !report.conflicts.is_empty() {
                notes.push("Your saves have a conflict. Open Saves to choose which copy to keep.".into());
            }
            notes
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saves::Conflict;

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
    fn unresolved_conflicts_stop_launch_until_the_player_chooses() {
        assert!(before_play(Ok(conflict())).unwrap_err().contains("Open Saves"));
        assert!(before_play(Ok(Report::default())).unwrap().is_empty());
    }

    #[test]
    fn offline_play_remains_available_with_a_warning() {
        let notes = before_play(Err("server unavailable".into())).unwrap();
        assert!(notes[0].contains("before playing: server unavailable"));
    }

    #[test]
    fn errors_inside_successful_requests_are_not_silent() {
        let report = Report { errors: vec!["upload refused".into()], ..Report::default() };
        assert!(before_play(Ok(report.clone())).unwrap()[0].contains("upload refused"));
        assert!(after_play(Ok(report))[0].contains("after playing: upload refused"));
    }

    #[test]
    fn conflicts_after_play_are_reported_without_claiming_sync_succeeded() {
        assert!(after_play(Ok(conflict()))[0].contains("Open Saves"));
        assert!(after_play(Ok(Report::default())).is_empty());
    }
}
