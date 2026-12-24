//! Game status stages and event emission shared by launcher services.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::autosetup;

/// Where a game is on its way to being played, sent as `game-status` events.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Stage {
    /// Downloading the ROM or installing the recomp or emulator.
    Preparing,
    /// Pulling saves from RomM before the game starts.
    Syncing,
    Running,
    /// The game closed; play time counted and saves synced.
    Finished,
    /// Romora returned after handing the game to another app; exit and save state are unconfirmed.
    ReturnedToApp,
    Failed,
    /// A game's saves, left waiting after play, are synced now. Not about what's playing.
    SavesSynced,
    /// A game's saves, left waiting after play, could not be synced; they stay waiting.
    SavesNotSynced,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct Status {
    pub id: String,
    pub stage: Stage,
    /// Name of the recomp or emulator.
    pub with: Option<String>,
    /// Something the player should know, e.g. a setup step or the error.
    pub message: Option<String>,
    /// Minutes counted for this session, when finished.
    pub minutes: Option<u64>,
    /// Set when the game failed because BIOS, firmware or key files are missing: what, and
    /// where they go (or that signing in to RomM again fixes it).
    pub missing_bios: Option<autosetup::MissingBios>,
    /// A port's own setup ran without starting the game.
    pub setup_only: bool,
}

pub(super) fn emit(
    app: &AppHandle,
    id: &str,
    stage: Stage,
    with: Option<&str>,
    message: Option<String>,
    minutes: Option<u64>,
) {
    match &message {
        Some(m) => log::info!("game {id}: {stage:?} with {}: {m}", with.unwrap_or("-")),
        None => log::info!("game {id}: {stage:?} with {}", with.unwrap_or("-")),
    }
    let status = Status {
        id: id.into(),
        stage,
        with: with.map(str::to_string),
        message,
        minutes,
        missing_bios: None,
        setup_only: false,
    };
    follow(app, &status);
    let _ = app.emit("game-status", status);
}

/// The small play window follows what's playing (play_window.rs).
fn follow(app: &AppHandle, status: &Status) {
    use crate::play_window::{on_status, Phase};
    if cfg!(mobile) {
        return;
    }
    let phase = match status.stage {
        Stage::Preparing => Phase::Start,
        Stage::Syncing | Stage::Running => Phase::Update,
        Stage::Finished => Phase::Done,
        Stage::Failed => Phase::Failed,
        Stage::ReturnedToApp | Stage::SavesSynced | Stage::SavesNotSynced => return,
    };
    on_status(app, &status.id, phase, status);
}

#[cfg(not(target_os = "android"))]
pub(super) fn emit_setup_status(app: &AppHandle, id: &str, stage: Stage, message: Option<String>) {
    let status = Status {
        id: id.into(),
        stage,
        with: None,
        message,
        minutes: None,
        missing_bios: None,
        setup_only: true,
    };
    let _ = app.emit("game-status", status);
}

/// Why a game did not start, with the folder to open when the player can fix it there.
#[derive(Debug)]
pub(super) struct Failure {
    message: String,
    missing_bios: Option<autosetup::MissingBios>,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            missing_bios: None,
        }
    }
}

impl From<autosetup::MissingBios> for Failure {
    fn from(m: autosetup::MissingBios) -> Self {
        Self {
            message: m.message.clone(),
            missing_bios: Some(m),
        }
    }
}

pub(super) fn emit_failure(app: &AppHandle, id: &str, f: Failure) {
    log::warn!("game {id} failed: {}", f.message);
    let status = Status {
        id: id.into(),
        stage: Stage::Failed,
        with: None,
        message: Some(f.message),
        minutes: None,
        missing_bios: f.missing_bios,
        setup_only: false,
    };
    follow(app, &status);
    let _ = app.emit("game-status", status);
}
