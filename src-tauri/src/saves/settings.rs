//! Settings › Saves.

use serde::Serialize;
use tauri::{Emitter, Manager, State};

use crate::library::Library;
use crate::storage::Place;
use crate::sync::Keep;

use super::backups::{apply_backup_limit, backups_kept, prune_all_backups};
use super::SYNC_LOCK;

#[derive(Serialize)]
pub struct SyncSettings {
    backups_per_file: usize,
    save_conversion: crate::save_formats::SaveChoice,
}

#[tauri::command]
pub fn sync_settings(lib: State<'_, Library>) -> SyncSettings {
    let s = lib.settings();
    SyncSettings { backups_per_file: s.backups_kept(), save_conversion: s.save_conversion }
}

/// How many backups each save file keeps on this device. Lowering it deletes the oldest
/// backups beyond it right away (on this device only; RomM keeps its copies).
#[tauri::command]
pub async fn set_backups_per_save(lib: State<'_, Library>, count: usize) -> Result<(), String> {
    if !crate::settings::BACKUPS_RANGE.contains(&count) {
        return Err("Keep 1 to 50 backups per save".into());
    }
    lib.update_config(|c| c.settings.backups_per_save = count)?;
    let _guard = SYNC_LOCK.lock().await;
    apply_backup_limit(&lib);
    prune_all_backups(&lib.folder(Place::Saves), count);
    Ok(())
}

/// What to do when a save has to be converted for another emulator (`ask` asks each time).
#[tauri::command]
pub fn set_save_conversion(lib: State<'_, Library>, choice: crate::save_formats::SaveChoice) -> Result<(), String> {
    lib.update_config(|c| c.settings.save_conversion = choice)
}
