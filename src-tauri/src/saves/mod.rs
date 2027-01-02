//! Two-way game save sync with RomM, local backups, and the Saves tab's commands.
//!
//! Each game keeps its saves in `<saves folder>/<platform>/<rom name>/`, one file per save
//! (emulators are pointed there when a game launches). A sync compares every file there with
//! the saves RomM has for that game, by file name, and moves each one whichever way
//! [`sync::decide`] says. Anything about to be replaced is copied to a backup first.
//!
//! What both sides held after the last sync is remembered in `<saves folder>/.romora/sync.json`,
//! and backups live in `<saves folder>/.romora/backups/`, so they move with the folder.

mod backups;
mod choose;
mod exchange;
mod files;
mod import;
mod records;
mod remote;
mod saved_at;
mod settings;
mod uploads;
#[cfg(test)]
mod tests;

pub use backups::*;
pub use choose::*;
pub use exchange::*;
pub use files::{game_dir, has_save, sha1_hex};
pub use import::*;
#[cfg(test)]
pub use remote::NoTransfers;
pub use remote::{Remote, Transfers};
pub use settings::*;
pub(crate) use files::{local_files, save_slot, set_aside, write_atomic};
pub(crate) use saved_at::{made_at, remember as remember_saved_at, saved_at};
pub(crate) use records::{META_DIR, forget_records, load_records, save_records};
pub(crate) use uploads::Played;
pub(crate) use remote::{InDownloads, Romm};

use std::path::PathBuf;

use crate::library::Library;

/// One sync at a time, so a game closing during a manual sync can't race it.
pub(crate) static SYNC_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// SYNC_LOCK, held. What changes the sync records outside a sync asks for it: a sync running
/// beside it would write its own copy of them back over the change.
pub(crate) type SyncHeld = tokio::sync::MutexGuard<'static, ()>;

/// True while a save sync is running, so the saves folder is not moved under it.
pub fn syncing() -> bool {
    SYNC_LOCK.try_lock().is_err()
}

/// The folder a game's emulator or recomp should write its saves to.
pub async fn save_dir(lib: &Library, game_id: &str) -> Result<PathBuf, String> {
    Ok(lib.game_file(game_id).await?.save_dir)
}

