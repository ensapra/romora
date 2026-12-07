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

/// Every save on RomM for this account, newest first. A game's older copies of the same save
/// in another emulator's format are left out: sync keeps only the newest one in play.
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
    Ok(one_per_save(out))
}

/// Keeps the first (newest) entry of each game's save, whatever format it is in.
fn one_per_save(saves: Vec<SaveEntry>) -> Vec<SaveEntry> {
    let mut seen = std::collections::HashSet::new();
    saves
        .into_iter()
        .filter(|s| match crate::saves::save_slot(&s.file_name) {
            Some(slot) => seen.insert((s.game_id.clone(), slot)),
            None => true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(game: &str, file: &str) -> SaveEntry {
        SaveEntry {
            game_id: game.into(),
            game: game.into(),
            platform: String::new(),
            file_name: file.into(),
            emulator: None,
            size: 0,
            updated_at: String::new(),
        }
    }

    #[test]
    fn shows_one_row_per_save() {
        let list = vec![
            entry("romm:1", "Wario Land 4 (USA, Europe).sav"),
            entry("romm:1", "Wario Land 4 (USA, Europe).SaveRAM"),
            entry("romm:2", "Wario Land 4 (USA, Europe).SaveRAM"),
            entry("romm:3", "MARIO-1.eep"),
            entry("romm:3", "MARIO-1.mpk"),
        ];
        let files: Vec<(String, String)> = one_per_save(list).into_iter().map(|s| (s.game_id, s.file_name)).collect();
        assert_eq!(
            files,
            [
                ("romm:1".into(), "Wario Land 4 (USA, Europe).sav".into()),
                ("romm:2".into(), "Wario Land 4 (USA, Europe).SaveRAM".into()),
                ("romm:3".into(), "MARIO-1.eep".into()),
                ("romm:3".into(), "MARIO-1.mpk".into()),
            ]
        );
    }
}

