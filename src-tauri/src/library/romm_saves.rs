//! The saves list from RomM.

use crate::locks::MutexExt;
use serde::Serialize;
use tauri::State;

use super::Library;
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
    /// The copy sync keeps in play: the newest of the game's copies in different formats.
    in_use: bool,
    /// How many copies of this save the game has in different emulator formats.
    choices: usize,
}

/// Every save on RomM for this account, newest first, with which copy of each save is in use.
#[tauri::command]
pub async fn list_saves(lib: State<'_, Library>) -> Result<Vec<SaveEntry>, String> {
    // RomM as the games source, or a RomM sign-in for saves next to a games folder.
    if !lib.saves_on_romm() {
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
                in_use: true,
                choices: 1,
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(mark_choices(out))
}

/// Marks which copy of each game's save is in use (the newest; sync plays that one) and how
/// many copies in different emulator formats there are, so the player can pick another.
fn mark_choices(mut saves: Vec<SaveEntry>) -> Vec<SaveEntry> {
    let slot = |s: &SaveEntry| crate::saves::save_slot(&s.file_name).map(|k| (s.game_id.clone(), k));
    let mut counts: std::collections::HashMap<(String, String), usize> = std::collections::HashMap::new();
    for key in saves.iter().filter_map(slot) {
        *counts.entry(key).or_default() += 1;
    }
    let mut seen = std::collections::HashSet::new();
    for s in &mut saves {
        match slot(s) {
            Some(key) => {
                s.choices = counts[&key];
                s.in_use = seen.insert(key);
            }
            None => {
                s.choices = 1;
                s.in_use = true;
            }
        }
    }
    saves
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
            in_use: false,
            choices: 0,
        }
    }

    #[test]
    fn lists_every_copy_and_marks_the_one_in_use() {
        let list = vec![
            entry("romm:1", "Wario Land 4 (USA, Europe).sav"),
            entry("romm:1", "Wario Land 4 (USA, Europe).SaveRAM"),
            entry("romm:2", "Wario Land 4 (USA, Europe).SaveRAM"),
            entry("romm:3", "MARIO-1.eep"),
        ];
        let got: Vec<(String, bool, usize)> = mark_choices(list).into_iter().map(|s| (s.file_name, s.in_use, s.choices)).collect();
        assert_eq!(
            got,
            [
                ("Wario Land 4 (USA, Europe).sav".into(), true, 2),
                ("Wario Land 4 (USA, Europe).SaveRAM".into(), false, 2),
                ("Wario Land 4 (USA, Europe).SaveRAM".into(), true, 1),
                ("MARIO-1.eep".into(), true, 1),
            ]
        );
    }
}
