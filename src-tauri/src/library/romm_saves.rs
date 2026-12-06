//! The saves list from RomM.

use crate::locks::MutexExt;
use serde::Serialize;
use tauri::State;

use super::Library;
use crate::config::LibrarySource;
use crate::romm;

#[derive(Serialize)]
pub struct SaveEntry {
    game_id: String,
    game: String,
    platform: String,
    file_name: String,
    emulator: Option<String>,
    size: u64,
    updated_at: String,
}

/// Every save on RomM for this account, newest first.
#[tauri::command]
pub async fn list_saves(lib: State<'_, Library>) -> Result<Vec<SaveEntry>, String> {
    if !matches!(lib.config.locked().source, Some(LibrarySource::Romm(_))) {
        return Ok(Vec::new());
    }
    let auth = lib.romm_auth().await?;
    let saves: Vec<serde_json::Value> = romm::get(&auth, "/api/saves")
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if lib.roms.locked().is_empty() {
        let roms = romm::list_roms(&auth).await?;
        *lib.roms.locked() = roms;
    }
    let roms = lib.roms.locked().clone();
    let mut out: Vec<SaveEntry> = saves
        .iter()
        .filter_map(|s| {
            let rom_id = s.get("rom_id")?.as_i64()?;
            let rom = roms.iter().find(|r| r.id == rom_id);
            Some(SaveEntry {
                game_id: format!("romm:{rom_id}"),
                game: rom
                    .and_then(|r| r.name.clone())
                    .unwrap_or_else(|| format!("Game {rom_id}")),
                platform: rom
                    .and_then(|r| r.platform_display_name.clone())
                    .unwrap_or_default(),
                file_name: s.get("file_name")?.as_str()?.to_string(),
                emulator: s.get("emulator").and_then(|v| v.as_str()).map(str::to_string),
                size: s.get("file_size_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
                updated_at: s.get("updated_at")?.as_str()?.to_string(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

