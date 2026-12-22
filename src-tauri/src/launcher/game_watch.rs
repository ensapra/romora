//! Android: watches a game Romora started while Romora is in the background, so its saves
//! sync as soon as it closes, without the player opening Romora again.
//!
//! - At launch the game's saves are marked waiting (`play.json`, see quiet_sync), so a Romora
//!   that Android closed during play syncs them right away on its next start.
//! - While the game is open, a foreground service (android/GameWatchService.kt) keeps Romora
//!   running, with a notification. It ends once the saves synced (or the quiet wait gave up).
//! - Romora sees the game close: an app in its app container stops; a Handoff game sends its
//!   close notice; or, with "Usage access" allowed, another app (the home screen, recent apps)
//!   takes the screen from the game. The session then ends and the saves sync straight away.
//!   Romora coming back to the front is still handled by `on_focus_changed`.
//! - If Android ends Romora anyway, the service restarts on its own and, once the game is gone,
//!   posts a notification that opens Romora, which then syncs (`quiet_sync::on_start`).

use std::time::Duration;

use tauri::{AppHandle, Manager};

use super::lifecycle::{android_game_left, SessionCompletion};
use super::{session_ended, Launcher};

const TICK: Duration = Duration::from_secs(3);

/// The game a launch handed to Android, and how Romora can see it close.
pub(super) struct Watch {
    pub game_id: String,
    pub title: String,
    /// The app that runs it.
    pub package: String,
    /// It runs in Romora's app container, which says when it stops.
    pub contained: bool,
    /// A Handoff game that sends a close notice.
    pub close_notice: bool,
}

/// Starts the service and the watch for a game that Android just accepted. Off when its
/// saves don't sync with RomM: only the launch's mark matters then.
pub(super) fn start(app: &AppHandle, watch: Watch) {
    // An app in the container runs in Romora's own processes: Usage access shows Romora, not it.
    let usage_package = if watch.contained { "" } else { watch.package.as_str() };
    if let Err(e) = super::android::watch_start(&watch.game_id, &watch.title, usage_package) {
        log::warn!("game {}: the game watch could not start: {e}", watch.game_id);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The container says "not running" until the app is up: only a stop after a start counts.
        let mut seen_running = false;
        loop {
            tokio::time::sleep(TICK).await;
            // Romora's return (on_focus_changed) claimed the session, or the launch ended.
            let ours = app.state::<Launcher>().running().as_ref().is_some_and(|r| r.game_id == watch.game_id && !r.finishing);
            if !ours {
                return;
            }
            if closed(&app, &watch, &mut seen_running).await {
                let claim = android_game_left(&mut app.state::<Launcher>().running(), &watch.game_id);
                if let Some(claim) = claim {
                    session_ended(&app, claim, SessionCompletion::GameClosed);
                }
                return;
            }
        }
    });
}

/// Whether the game closed (or left the screen to another app) since the last look.
async fn closed(app: &AppHandle, watch: &Watch, seen_running: &mut bool) -> bool {
    if watch.contained {
        let (a, p) = (app.clone(), watch.package.clone());
        match tauri::async_runtime::spawn_blocking(move || crate::platform::container::running(&a, &p)).await.ok().flatten() {
            Some(true) => *seen_running = true,
            Some(false) if *seen_running => return true,
            _ => {}
        }
    }
    if watch.close_notice {
        let (a, p) = (app.clone(), watch.package.clone());
        if tauri::async_runtime::spawn_blocking(move || crate::handoff::android::closed(&a, &p)).await.unwrap_or(false) {
            return true;
        }
    }
    if watch.contained {
        return false;
    }
    let id = watch.game_id.clone();
    tauri::async_runtime::spawn_blocking(move || super::android::watch_state(&id)).await.is_ok_and(|s| s == "left")
}

/// Stops the service, if it still watches this game (another game may have started since).
pub(super) fn stop(game_id: &str) {
    super::android::watch_stop(game_id);
}

/// Whether Romora may see the game leave the screen ("Usage access").
pub(super) fn usage_access() -> bool {
    super::android::usage_access()
}
