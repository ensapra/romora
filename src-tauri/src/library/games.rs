//! Listing games, covers and the details panel.

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, State};

use super::{save_json, Game, Library};
use crate::romm;
use crate::sources::{RomSource, Source};


/// All games. RomM games come from the list saved last time straight away, so installed games
/// show and play without a connection; the server is then asked in the background and
/// `games-changed` tells the app when the list changed. Pass `refresh` to wait for the server.
#[tauri::command]
pub async fn list_games(
    app: AppHandle,
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    refresh: bool,
) -> Result<Vec<Game>, String> {
    let Some(source) = lib.source() else { return Ok(Vec::new()) };
    let from_saved = matches!(source, Source::Romm(_)) && !refresh && !lib.has_roms() && lib.saved_roms().is_some();
    let mut games = source.games(&lib, refresh).await?;
    // Play on this device counts too: local folders, offline play, or RomM not told yet.
    for g in &mut games {
        g.last_played = g.last_played.max(launcher.records.get(&g.id).last_played);
    }
    if from_saved {
        tauri::async_runtime::spawn(async move {
            let lib = app.state::<Library>();
            let before = lib.roms.lock().unwrap().iter().map(|r| r.id).collect::<Vec<_>>();
            if let Ok(now) = lib.fetch_roms().await {
                if now.iter().map(|r| r.id).collect::<Vec<_>>() != before {
                    let _ = app.emit("games-changed", ());
                }
            }
        });
    }
    Ok(games)
}

/// Copies a game's cover into the cache (from RomM, or for folder games from the folder or
/// libretro-thumbnails when that is on) and returns its file path.
#[tauri::command]
pub async fn game_cover(lib: State<'_, Library>, id: String) -> Result<Option<String>, String> {
    let file = lib.require_source()?.cover(&lib, &id).await?;
    Ok(file.map(|f| f.to_string_lossy().into_owned()))
}

/// Description, rating, play time and latest save for a game's info panel.
#[tauri::command]
pub async fn game_details(
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    id: String,
) -> Result<romm::Details, String> {
    let mut details = match lib.require_source()?.details(&lib, &id).await {
        Ok(d) => {
            lib.save_details(&id, &d);
            d
        }
        // Offline or the server is down: what was fetched last time is better than nothing.
        Err(e) => lib.cached_details(&id).ok_or(e)?,
    };
    // Play time on this device, which also covers local folders and offline play.
    launcher.records.get(&id).merge_into(&mut details);
    Ok(details)
}

/// What the info panel showed last time, read from disk so it opens at once; `game_details`
/// then refreshes it.
#[tauri::command]
pub fn cached_game_details(
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    id: String,
) -> Option<romm::Details> {
    let mut details = lib.cached_details(&id)?;
    launcher.records.get(&id).merge_into(&mut details);
    Some(details)
}

/// A file name for a game id such as `romm:123`.
fn cache_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

impl Library {
    fn details_path(&self, id: &str) -> PathBuf {
        self.cache_dir.join("details").join(format!("{}.json", cache_name(id)))
    }

    pub(crate) fn cached_details(&self, id: &str) -> Option<romm::Details> {
        serde_json::from_slice(&std::fs::read(self.details_path(id)).ok()?).ok()
    }

    /// Best effort: a cache that can't be written only costs a slower panel next time.
    pub(crate) fn save_details(&self, id: &str, details: &romm::Details) {
        save_json(&self.details_path(id), details);
    }
}

#[cfg(test)]
mod tests {
    use super::cache_name;

    #[test]
    fn ids_become_safe_file_names() {
        assert_eq!(cache_name("romm:123"), "romm_123");
        assert_eq!(cache_name("folder:snes/Chrono Quest.sfc"), "folder_snes_Chrono_Quest_sfc");
    }
}

