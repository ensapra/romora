//! Space Romora uses on this device, and removing local copies.

use std::path::Path;

use serde::Serialize;
use tauri::State;

use super::Library;
use crate::storage::Place;

#[derive(Serialize)]
pub struct Storage {
    /// Downloaded ROMs.
    roms: u64,
    /// Installed recomps and emulators.
    apps: u64,
    /// Cached artwork.
    covers: u64,
    /// Space left and total size of the drive holding the downloads, when known.
    free: Option<u64>,
    total: Option<u64>,
}

pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// How much space Romora uses on this device, by kind.
#[tauri::command]
pub async fn storage_usage(lib: State<'_, Library>) -> Result<Storage, String> {
    let roms_dir = lib.download_dir();
    let app_dirs = [lib.folder(Place::Emulators), lib.folder(Place::Recomps), lib.legacy_apps_dir()];
    let covers_dir = lib.cache_dir.join("covers");
    tauri::async_runtime::spawn_blocking(move || {
        let probe = if roms_dir.exists() { roms_dir.clone() } else { roms_dir.ancestors().find(|p| p.exists()).map(Path::to_path_buf).unwrap_or_default() };
        Storage {
            roms: dir_size(&roms_dir),
            apps: app_dirs.iter().map(|d| dir_size(d)).sum(),
            covers: dir_size(&covers_dir),
            free: fs2::available_space(&probe).ok(),
            total: fs2::total_space(&probe).ok(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Removes the downloaded copy of a RomM game from this device. The game stays on RomM.
#[tauri::command]
pub fn delete_local(lib: State<'_, Library>, id: String) -> Result<(), String> {
    let rom = lib.rom(&id)?;
    let path = lib.rom_local_path(&rom);
    if path.is_file() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

