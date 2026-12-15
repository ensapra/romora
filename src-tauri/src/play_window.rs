//! The small play window (desktop): while a game gets ready, plays and syncs its saves, Romora
//! shows only a small borderless window with its status and keeps the main window hidden.
//! When a game shortcut started Romora, the main window never opens: the play window follows
//! the game until it closes and its saves are synced, then Romora quits.
//!
//! The launcher's `game-status` events drive it (`on_status`); the window's page is the
//! normal UI (`PlayWindow.svelte`, picked by the window label). Anything that needs the
//! player (a choice, missing BIOS, a failure) brings the main window back (`show_main`).

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::locks::MutexExt;

const LABEL: &str = "play";
const MAIN: &str = "main";
/// How long a shortcut's game may take to start before the main window opens to help.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the result stays when the window itself doesn't close it.
const DONE_TIMEOUT: Duration = Duration::from_secs(15);

/// Where a game's status leaves the play window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Getting ready: open the window, hide the main one.
    Start,
    /// Syncing or playing.
    Update,
    /// Closed and synced: show the result, then close.
    Done,
    /// Needs the player: back to the main window.
    Failed,
}

#[derive(Default)]
struct Session {
    game: String,
    status: Option<serde_json::Value>,
    /// The main window was showing and was hidden for this game.
    hid_main: bool,
    done: bool,
    /// Counts sessions, so a late timer never closes a newer one.
    generation: u64,
}

#[derive(Default)]
struct Inner {
    session: Option<Session>,
    /// A shortcut opened Romora and the main window hasn't been shown since.
    background: bool,
    generation: u64,
}

#[derive(Default)]
pub struct PlayWindow(Mutex<Inner>);

/// What the window shows.
#[derive(Serialize)]
pub struct PlayWindowState {
    game: String,
    name: String,
    status: Option<serde_json::Value>,
}

/// Startup: whether the main window shows. Hidden when a shortcut opened Romora for a game;
/// the play window opens instead.
pub fn start(app: &AppHandle, shortcut_game: Option<String>) {
    match shortcut_game {
        Some(id) => {
            app.state::<PlayWindow>().0.locked().background = true;
            for_shortcut(app, id);
        }
        None => show_window(app, MAIN),
    }
}

/// A shortcut asked for a game: show the play window straight away, before the main window's
/// page has looked the game up and started it. If it never starts, the main window helps.
/// While another game plays, the main window's page says so instead.
pub fn for_shortcut(app: &AppHandle, id: String) {
    let busy = app.state::<PlayWindow>().0.locked().session.as_ref().is_some_and(|s| s.status.is_some() && !s.done);
    if busy {
        return;
    }
    let generation = begin(app, &id);
    open(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(START_TIMEOUT).await;
        let waiting = {
            let state = app.state::<PlayWindow>();
            let inner = state.0.locked();
            inner.session.as_ref().is_some_and(|s| s.generation == generation && s.status.is_none())
        };
        if waiting {
            log::warn!("The shortcut's game did not start; showing Romora");
            show_main_inner(&app);
        }
    });
}

/// Starts (or keeps) the session for `id`; returns its generation.
fn begin(app: &AppHandle, id: &str) -> u64 {
    let state = app.state::<PlayWindow>();
    let mut inner = state.0.locked();
    if let Some(s) = inner.session.as_ref().filter(|s| s.game == id && !s.done) {
        return s.generation;
    }
    inner.generation += 1;
    let generation = inner.generation;
    let main_visible = app.get_webview_window(MAIN).is_some_and(|w| w.is_visible().unwrap_or(false));
    if main_visible {
        if let Some(w) = app.get_webview_window(MAIN) {
            let _ = w.hide();
        }
    }
    let hid_main = main_visible || inner.session.as_ref().is_some_and(|s| s.hid_main);
    inner.session = Some(Session { game: id.into(), status: None, hid_main, done: false, generation });
    generation
}

/// Follows the launcher's `game-status` for the game being played.
pub fn on_status<S: Serialize>(app: &AppHandle, id: &str, phase: Phase, status: &S) {
    let value = serde_json::to_value(status).ok();
    if phase == Phase::Start {
        begin(app, id);
        open(app);
    }
    let generation = {
        let state = app.state::<PlayWindow>();
        let mut inner = state.0.locked();
        let Some(session) = inner.session.as_mut().filter(|s| s.game == id) else { return };
        session.status = value;
        session.done |= phase == Phase::Done;
        session.generation
    };
    match phase {
        Phase::Failed => show_main_inner(app),
        Phase::Done => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(DONE_TIMEOUT).await;
                finish(&app, Some(generation));
            });
        }
        Phase::Start | Phase::Update => {}
    }
}

/// Mobile has no second window; the launcher's own UI shows the game there.
#[cfg(mobile)]
fn open(_app: &AppHandle) {}

#[cfg(desktop)]
fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let built = tauri::WebviewWindowBuilder::new(app, LABEL, tauri::WebviewUrl::default())
        .title("Romora")
        .inner_size(400.0, 132.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(true)
        .decorations(false)
        .shadow(true)
        .center()
        .focused(true)
        .build();
    if let Err(e) = built {
        log::warn!("Could not open the play window: {e}");
        show_window(app, MAIN);
    }
}

fn close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

fn show_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        #[cfg(desktop)]
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The game is over: close the play window and bring Romora back, or quit when a shortcut
/// opened Romora only for this game (unless downloads are still running).
fn finish(app: &AppHandle, generation: Option<u64>) {
    let (background, hid_main) = {
        let state = app.state::<PlayWindow>();
        let mut inner = state.0.locked();
        let ours = inner.session.as_ref().is_some_and(|s| s.done && generation.map_or(true, |g| g == s.generation));
        if !ours {
            return;
        }
        let session = inner.session.take().expect("checked above");
        (inner.background, session.hid_main)
    };
    close(app);
    if background {
        if app.state::<crate::downloads::Downloads>().any_running() {
            show_main_inner(app);
        } else {
            log::info!("Game finished; Romora was opened by a shortcut, so it quits");
            app.exit(0);
        }
    } else if hid_main {
        show_window(app, MAIN);
    }
}

fn show_main_inner(app: &AppHandle) {
    let state = app.state::<PlayWindow>();
    let keep_play_window = {
        let mut inner = state.0.locked();
        inner.background = false;
        match inner.session.as_mut() {
            // The game is still on its way or playing: keep following it.
            Some(s) if s.status.is_some() && !s.done && !is_failed(&s.status) => {
                s.hid_main = false;
                true
            }
            _ => {
                inner.session = None;
                false
            }
        }
    };
    if !keep_play_window {
        close(app);
    }
    show_window(app, MAIN);
}

fn is_failed(status: &Option<serde_json::Value>) -> bool {
    status.as_ref().and_then(|s| s.get("stage")).and_then(|s| s.as_str()) == Some("failed")
}

/// Brings the main window back: from the play window's button, or when a shortcut's game needs
/// the player (a choice, its info, an error).
#[tauri::command]
pub fn show_main_window(app: AppHandle) {
    show_main_inner(&app);
}

/// What the play window shows: its game, the game's name and the latest status.
#[tauri::command]
pub async fn play_window_state(app: AppHandle, state: State<'_, PlayWindow>) -> Result<Option<PlayWindowState>, String> {
    let Some((game, status)) = state.0.locked().session.as_ref().map(|s| (s.game.clone(), s.status.clone())) else {
        return Ok(None);
    };
    let name = match app.state::<crate::library::Library>().game_file(&game).await {
        Ok(file) => file.title,
        Err(_) => "Romora".into(),
    };
    Ok(Some(PlayWindowState { game, name, status }))
}

/// The play window has shown the result.
#[tauri::command]
pub fn play_window_done(app: AppHandle) {
    finish(&app, None);
}
