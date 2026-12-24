//! The saves list from RomM.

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
    /// When the save was made, which a later copy of the same save keeps (a file on this device
    /// only).
    #[serde(skip_serializing_if = "Option::is_none")]
    saved_at: Option<i64>,
    /// The save's sha1 (a file on this device only).
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

/// Every save on RomM for this account, newest first, with which copy of each save is in use.
#[tauri::command]
pub async fn list_saves(app: tauri::AppHandle, lib: State<'_, Library>, id: Option<String>) -> Result<Vec<SaveEntry>, String> {
    if let Some(id) = &id {
        let game = lib.game_file(id).await;
        let (dir, title, platform) = match &game {
            Ok(game) => (game.save_dir.clone(), game.title.clone(), game.platform.clone()),
            Err(error) => match crate::saves::synced_rom(&lib, id).await? {
                Some(rom) => (crate::saves::game_dir(&lib.folder(crate::storage::Place::Saves), &rom), crate::sources::romm::title(&rom), rom.platform_slug),
                None => return Err(error.clone()),
            },
        };
        let mut saves: Vec<SaveEntry> = crate::saves::local_files(&dir).into_iter().filter_map(|(name, path)| {
            let meta = std::fs::metadata(path).ok()?;
            let seconds = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some(SaveEntry { game_id: id.clone(), game: title.clone(), platform: platform.clone(), file_name: name, emulator: None, size: meta.len(), updated_at: seconds.to_string(), in_use: true, choices: 1, saved_at: None, content: None })
        }).collect();
        saves.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        let paths: Vec<std::path::PathBuf> = saves.iter().map(|s| dir.join(&s.file_name)).collect();
        let files: Vec<(&std::path::Path, i64)> = saves.iter().zip(&paths).map(|(s, p)| (p.as_path(), s.updated_at.parse().unwrap_or(0))).collect();
        let stamps = crate::saves::saved_at(&lib.folder(crate::storage::Place::Saves), &files);
        for (s, stamp) in saves.iter_mut().zip(stamps) {
            if let Some((sha1, at)) = stamp {
                s.saved_at = Some(at);
                s.content = Some(sha1);
            }
        }
        let Ok(game) = game else { return Ok(mark_choices(saves)) };
        let takes = crate::launcher::takes_saves(&app, &game).await;
        let archive = crate::launcher::save_archive(&app, &game).await;
        let names: Vec<String> = saves.iter().map(|s| s.file_name.clone()).collect();
        let used = crate::saves::in_use(&dir, &names, &game.path, &takes, archive.as_deref());
        for s in &mut saves {
            s.in_use = used.contains(&s.file_name);
            s.choices = names.len();
        }
        return Ok(saves);
    }
    if !lib.saves_on_romm() {
        return Ok(Vec::new());
    }
    let auth = lib.romm_auth().await?;
    let saves = romm::list_saves(&auth, None).await?;
    let roms = lib.roms().await?;
    let mut out: Vec<SaveEntry> = saves
        .into_iter()
        .map(|s| {
            let rom = roms.iter().find(|r| r.id == s.rom_id);
            SaveEntry {
                game_id: id.clone().unwrap_or_else(|| format!("romm:{}", s.rom_id)),
                game: rom
                    .and_then(|r| r.name.clone())
                    .unwrap_or_else(|| format!("Game {}", s.rom_id)),
                platform: rom
                    .and_then(|r| r.platform_display_name.clone())
                    .unwrap_or_default(),
                file_name: s.file_name,
                emulator: s.emulator,
                size: s.file_size_bytes,
                updated_at: s.updated_at,
                in_use: true,
                choices: 1,
                saved_at: None,
                content: None,
            }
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
            saved_at: None,
            content: None,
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
