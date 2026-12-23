//! Space Romora uses on this device, and removing local copies.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::launcher::Launcher;

use super::Library;
use crate::storage::Place;

#[derive(Serialize)]
pub struct Storage {
    /// Downloaded ROMs.
    roms: u64,
    /// Installed recomps and emulators.
    apps: u64,
    /// Game saves on this device, with their backups.
    saves: u64,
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
    let saves_dir = lib.folder(Place::Saves);
    tauri::async_runtime::spawn_blocking(move || {
        let probe = if roms_dir.exists() { roms_dir.clone() } else { roms_dir.ancestors().find(|p| p.exists()).map(Path::to_path_buf).unwrap_or_default() };
        let saves = dir_size(&saves_dir);
        // A saves folder the player put inside the games folder counts once, as saves.
        let roms = dir_size(&roms_dir).saturating_sub(if saves_dir.starts_with(&roms_dir) { saves } else { 0 });
        Storage {
            roms,
            saves,
            apps: app_dirs.iter().map(|d| dir_size(d)).sum(),
            covers: dir_size(&covers_dir),
            free: fs2::available_space(&probe).ok(),
            total: fs2::total_space(&probe).ok(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// What removing a game took off this device.
#[derive(Debug, Default, Serialize)]
pub struct Removed {
    /// The game's own file (a RomM download), only when deleting local files is allowed.
    rom: bool,
    /// The port or emulator it played with, when no other game uses it.
    app: Option<String>,
    /// That one is still here, because saves in it would be lost.
    would_lose: Option<WouldLose>,
}

/// A port or emulator the player has to be asked about again (`apps::Uninstalled::WouldLose`).
#[derive(Debug, Serialize)]
pub struct WouldLose {
    app: String,
    why: String,
}

/// Removes a game from this device: its port, or its emulator when no other game plays with
/// it, and, only when deleting local files is allowed, the downloaded copy of a RomM game.
/// Saves always stay, and games from the player's own folders are never deleted.
#[tauri::command]
pub async fn remove_game(app: AppHandle, id: String) -> Result<Removed, String> {
    let mut removed = Removed::default();
    let lib = app.state::<Library>();
    if lib.may_delete_local() && id.starts_with("romm:") {
        let path = lib.rom_local_path(&lib.rom(&id)?);
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            removed.rom = true;
        }
    }
    let records = &app.state::<Launcher>().records;
    if let Some(option) = records.get(&id).choice {
        let shared = records.choices().into_iter().any(|(game, other)| game != id && other == option);
        if !shared && crate::launcher::install::installed(&app, &option).is_some() {
            match crate::apps::uninstall_app(app.clone(), option.clone(), false).await? {
                crate::apps::Uninstalled::Gone => removed.app = Some(option),
                crate::apps::Uninstalled::Kept => {}
                crate::apps::Uninstalled::WouldLose { why } => removed.would_lose = Some(WouldLose { app: option, why }),
            }
        }
    }
    Ok(removed)
}

/// Whether Romora may delete game files and saves on this device.
#[tauri::command]
pub fn allow_delete_local(lib: State<'_, Library>) -> bool {
    lib.may_delete_local()
}

#[tauri::command]
pub fn set_allow_delete_local(lib: State<'_, Library>, allowed: bool) -> Result<bool, String> {
    lib.update_config(|c| c.settings.allow_delete_local = Some(allowed))?;
    Ok(lib.may_delete_local())
}
