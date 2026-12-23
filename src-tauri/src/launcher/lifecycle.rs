//! Session lifecycle signals and completion claims.

use super::Running;

/// Android focus can arrive while an intent is opening or more than once after return.
/// Only a session that crossed the launch boundary may be claimed for completion.
pub(super) struct AndroidReturn {
    pub(super) game_id: String,
    pub(super) elapsed_seconds: u64,
    pub(super) observed_focus_loss: bool,
}

pub(super) fn android_focus_changed(
    running: &mut Option<Running>,
    focused: bool,
) -> Option<AndroidReturn> {
    let session = running.as_mut()?;
    if !session.session_started || session.finishing {
        return None;
    }
    if !focused {
        session.left_app = true;
        return None;
    }
    // A focus regain after loss is definitive. Some Android window implementations omit
    // the loss event, so the focused(true) transition itself is the fallback signal. This
    // handler is only called for a window focus transition, not on ordinary polling.
    session.finishing = true;
    Some(AndroidReturn {
        game_id: session.game_id.clone(),
        elapsed_seconds: session.started.elapsed().as_secs(),
        observed_focus_loss: session.left_app,
    })
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
/// Android: the game watch (`game_watch`) saw `game_id` close, or leave the screen, while
/// Romora was in the background. Claims the session like a return to Romora does, once.
pub(super) fn android_game_left(running: &mut Option<Running>, game_id: &str) -> Option<AndroidReturn> {
    let session = running.as_mut().filter(|s| s.game_id == game_id)?;
    if !session.session_started || session.finishing {
        return None;
    }
    session.finishing = true;
    Some(AndroidReturn {
        game_id: session.game_id.clone(),
        elapsed_seconds: session.started.elapsed().as_secs(),
        observed_focus_loss: true,
    })
}

#[derive(Clone, Copy)]
pub(super) enum SessionCompletion {
    #[cfg(not(target_os = "android"))]
    ProcessExited,
    /// Android: Romora came back to the front; the game may still be open behind it.
    ReturnedToApp,
    /// Android: the game watch saw the game close while Romora was in the background.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    GameClosed,
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn android_focus_only_claims_a_started_session_once() {
        let mut running = Some(Running {
            game_id: "game".into(),
            started: Instant::now() - std::time::Duration::from_secs(6),
            session_started: false,
            finishing: false,
            left_app: false,
        });
        assert!(android_focus_changed(&mut running, true).is_none());
        let session = running.as_mut().unwrap();
        session.session_started = true;
        assert!(android_focus_changed(&mut running, false).is_none());
        let returned = android_focus_changed(&mut running, true).unwrap();
        assert_eq!(returned.game_id, "game");
        assert!(returned.elapsed_seconds >= 6);
        assert!(android_focus_changed(&mut running, true).is_none());
    }

    #[test]
    fn android_game_left_claims_only_its_own_started_session_once() {
        let mut running = Some(Running {
            game_id: "game".into(),
            started: Instant::now(),
            session_started: true,
            finishing: false,
            left_app: false,
        });
        assert!(android_game_left(&mut running, "other").is_none());
        assert_eq!(android_game_left(&mut running, "game").unwrap().game_id, "game");
        assert!(android_game_left(&mut running, "game").is_none());
        // The focus regain that follows doesn't claim it again.
        assert!(android_focus_changed(&mut running, true).is_none());
        assert!(android_game_left(&mut None, "game").is_none());
    }

    #[test]
    fn android_short_session_is_claimed_on_focus_regain() {
        let mut running = Some(Running {
            game_id: "quick-game".into(),
            started: Instant::now(),
            session_started: true,
            finishing: false,
            left_app: false,
        });
        let returned =
            android_focus_changed(&mut running, true).expect("short return should settle");
        assert_eq!(returned.game_id, "quick-game");
        assert_eq!(returned.elapsed_seconds, 0);
        assert!(android_focus_changed(&mut running, true).is_none());
    }
}
