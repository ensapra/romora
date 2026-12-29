//! RomM as a sync sees it, and who hears about each save that moves.

use tauri::{AppHandle, Manager};

use crate::romm::{self, RemoteSave};

/// Talks to RomM for one sync. A trait so the sync can be tested without a server.
#[allow(async_fn_in_trait)]
pub trait Remote {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String>;
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String>;
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String>;
    /// Whether a synced file RomM no longer lists was deleted there, so the player is asked.
    fn can_be_gone(&self, _rom_id: i64, _file: &str) -> bool {
        true
    }
    /// Whether a file already the same on RomM still has to go up: its channel is empty.
    fn wants(&self, _rom_id: i64, _file: &str) -> bool {
        false
    }
}

pub(crate) struct Romm(pub crate::config::RommAuth);

impl Remote for Romm {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
        romm::list_saves(&self.0, Some(rom_id)).await
    }
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
        romm::download_save(&self.0, save).await
    }
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
        romm::upload_save(&self.0, rom_id, None, file, bytes).await
    }
}

/// Hears about each save sent to or brought from RomM, so Downloads can show it.
pub trait Transfers: Sync {
    fn started(&self, game_id: &str, game: &str, file: &str, upload: bool, size: u64);
    fn finished(&self, game_id: &str, file: &str, result: &Result<(), String>);
}

/// Nobody listening (tests, background checks).
#[cfg(test)]
pub struct NoTransfers;

#[cfg(test)]
impl Transfers for NoTransfers {
    fn started(&self, _: &str, _: &str, _: &str, _: bool, _: u64) {}
    fn finished(&self, _: &str, _: &str, _: &Result<(), String>) {}
}

/// Shows each transfer in Downloads (kind "save"), while Romora's window is open.
pub(crate) struct InDownloads<'a>(pub(crate) Option<&'a AppHandle>);

impl Transfers for InDownloads<'_> {
    fn started(&self, game_id: &str, game: &str, file: &str, upload: bool, size: u64) {
        let Some(app) = self.0 else { return };
        let step = if upload { crate::downloads::Step::Upload } else { crate::downloads::Step::Download };
        app.state::<crate::downloads::Downloads>().save_started(game_id, game, file, step, size);
    }
    fn finished(&self, game_id: &str, file: &str, result: &Result<(), String>) {
        if let Some(app) = self.0 {
            app.state::<crate::downloads::Downloads>().save_finished(game_id, file, result);
        }
    }
}
