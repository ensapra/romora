//! Listing games, covers and the details panel.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{save_json, Game, Library};
use crate::romm;
use crate::settings::ArtworkSource;
use crate::sources::{artwork::{self, ArtSize}, RomSource, Source};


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
    let sources = lib.sources();
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let from_saved = matches!(lib.source(), Some(Source::Romm(_))) && !refresh && !lib.has_roms() && lib.saved_roms().is_some();
    let results = futures_util::future::join_all(sources.iter().map(|s| s.games(&lib, refresh))).await;
    let mut games = Vec::new();
    let mut first_error = None;
    for result in results {
        match result {
            Ok(mut next) => games.append(&mut next),
            // One unavailable source must not hide the others.
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    if games.is_empty() {
        if let Some(e) = first_error {
            return Err(e);
        }
    }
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
/// libretro-thumbnails when that is on) and returns its file path. `size` is how big the view
/// shows it (cards: small, the info panel: large), so RomM sends its thumbnail where that will do.
#[tauri::command]
pub async fn game_cover(lib: State<'_, Library>, id: String, size: Option<ArtSize>) -> Result<Option<String>, String> {
    let custom = crate::sources::artwork::custom_cache_file(&lib, &id);
    if custom.is_file() {
        return Ok(Some(custom.to_string_lossy().into_owned()));
    }
    let file = lib.source_for_game(&id)?.cover(&lib, &id, size.unwrap_or_default()).await?;
    Ok(file.map(|f| f.to_string_lossy().into_owned()))
}

#[derive(Debug, Clone, Serialize)]
pub struct ArtworkOption {
    pub source: String,
    pub label: String,
    pub path: Option<String>,
    pub selected: bool,
}

fn artwork_option(source: ArtworkSource, path: Option<PathBuf>, selected: bool) -> ArtworkOption {
    let (id, label) = match source {
        ArtworkSource::Local => ("local", "In the games folder"),
        ArtworkSource::Romm => ("romm", "RomM server"),
        ArtworkSource::Libretro => ("libretro", "Online thumbnails"),
    };
    ArtworkOption { source: id.into(), label: label.into(), path: path.map(|p| p.to_string_lossy().into_owned()), selected }
}

/// Artwork choices and cached previews for a game. A custom image always wins.
#[tauri::command]
pub fn artwork_options(lib: State<'_, Library>, id: String) -> Result<Vec<ArtworkOption>, String> {
    lib.source_for_game(&id)?;
    let custom = artwork::custom_cache_file(&lib, &id);
    let has_custom = custom.is_file();
    let mut options = Vec::new();
    if has_custom {
        options.push(ArtworkOption { source: "custom".into(), label: "Custom artwork".into(), path: Some(custom.to_string_lossy().into_owned()), selected: true });
    }
    let pin = lib.config.lock().unwrap().artwork_choices.get(&id).copied();
    let order = lib.settings().artwork().order;
    let selected = if has_custom {
        None
    } else {
        pin.or_else(|| artwork::first_available_source(&order, |s| artwork::cached_from(&lib, &id, s, ArtSize::Small).is_some())).or(order.first().copied())
    };
    for source in [ArtworkSource::Local, ArtworkSource::Romm, ArtworkSource::Libretro] {
        options.push(artwork_option(source, artwork::cached_from(&lib, &id, source, ArtSize::Small), selected == Some(source)));
    }
    Ok(options)
}

fn artwork_updated(app: &AppHandle, id: &str) {
    let _ = app.emit("romora-artwork-updated", id);
}

/// Pins one automatic artwork provider for this game. Custom artwork is kept separately.
#[tauri::command]
pub fn choose_artwork(app: AppHandle, lib: State<'_, Library>, id: String, source: ArtworkSource) -> Result<(), String> {
    lib.source_for_game(&id)?;
    lib.update_config(|cfg| {
        cfg.artwork_choices.insert(id.clone(), source);
    })?;
    artwork_updated(&app, &id);
    Ok(())
}

/// Copies a picked image into Romora's cache, so it stays if the original moves.
#[tauri::command]
pub async fn set_custom_artwork(app: AppHandle, lib: State<'_, Library>, id: String, source_path: String) -> Result<(), String> {
    lib.source_for_game(&id)?;
    let target = artwork::custom_cache_file(&lib, &id);
    #[cfg(target_os = "android")]
    if source_path.starts_with("content://") {
        let staged = target.with_extension("pick");
        crate::android_storage::copy_document_limited(&app, &source_path, &staged, 8 * 1024 * 1024).await?;
        let bytes = tokio::fs::read(&staged).await.map_err(|e| e.to_string())?;
        let _ = tokio::fs::remove_file(&staged).await;
        artwork::store(&target, &bytes).await?;
        artwork_updated(&app, &id);
        return Ok(());
    }
    let selected = PathBuf::from(source_path);
    let size = tokio::fs::metadata(&selected).await.map_err(|_| "That image is not available".to_string())?.len();
    if size > 8 * 1024 * 1024 {
        return Err("Artwork must be smaller than 8 MB.".into());
    }
    let bytes = tokio::fs::read(selected).await.map_err(|e| e.to_string())?;
    if !artwork::valid_image(&bytes) {
        return Err("Artwork must be a PNG, JPEG or WebP image.".into());
    }
    artwork::store(&target, &bytes).await?;
    artwork_updated(&app, &id);
    Ok(())
}

#[tauri::command]
pub fn clear_custom_artwork(app: AppHandle, lib: State<'_, Library>, id: String) -> Result<(), String> {
    lib.source_for_game(&id)?;
    let _ = std::fs::remove_file(artwork::custom_cache_file(&lib, &id));
    artwork_updated(&app, &id);
    Ok(())
}

/// Forgets automatic covers and misses for a game and looks again. Custom artwork stays.
#[tauri::command]
pub async fn refresh_artwork(app: AppHandle, lib: State<'_, Library>, id: String) -> Result<(), String> {
    let source = lib.source_for_game(&id)?;
    artwork::clear_automatic_cache(&lib, &id);
    if !artwork::custom_cache_file(&lib, &id).is_file() {
        source.cover(&lib, &id, ArtSize::Large).await?;
    }
    artwork_updated(&app, &id);
    Ok(())
}

/// Empties Romora's artwork cache so every cover is fetched again with the current settings.
/// Player-picked covers and per-game choices stay; nothing outside the cache is touched.
#[tauri::command]
pub async fn clear_artwork_cache(app: AppHandle, lib: State<'_, Library>) -> Result<u64, String> {
    let dir = lib.covers_dir();
    let freed = tauri::async_runtime::spawn_blocking(move || artwork::clear_cache(&dir)).await.map_err(|e| e.to_string())?;
    let _ = app.emit("romora-artwork-updated", "");
    Ok(freed)
}

#[tauri::command]
pub fn artwork_settings(lib: State<'_, Library>) -> crate::settings::ArtworkSettings {
    lib.settings().artwork()
}

#[tauri::command]
pub fn set_artwork_settings(lib: State<'_, Library>, settings: crate::settings::ArtworkSettings) -> Result<(), String> {
    if !crate::settings::valid_artwork_order(&settings.order) {
        return Err("Include each artwork source exactly once.".into());
    }
    lib.update_config(|c| {
        c.settings.artwork_order = settings.order;
        c.settings.folder_artwork = settings.online;
    })
}

/// Description, rating, play time and latest save for a game's info panel.
#[tauri::command]
pub async fn game_details(
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    id: String,
) -> Result<romm::Details, String> {
    let mut details = match lib.source_for_game(&id)?.details(&lib, &id).await {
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

