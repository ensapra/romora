//! Listing games, covers and the details panel.

use crate::locks::MutexExt;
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
/// Games known only through a save on RomM: with games in a folder and saves on RomM, a
/// RomM game with a save that no folder game matches (same console, same title). Their info
/// shows only their saves. Empty when RomM is the games source (every RomM game is listed).
async fn save_only_games(lib: &Library, games: &[Game]) -> Result<Vec<Game>, String> {
    if !lib.saves_on_romm() || matches!(lib.source(), Some(Source::Romm(_))) {
        return Ok(Vec::new());
    }
    let auth = lib.romm_auth().await?;
    let saves = romm::list_saves(&auth, None).await?;
    let with_saves: std::collections::BTreeSet<i64> = saves.iter().map(|s| s.rom_id).collect();
    if with_saves.is_empty() {
        return Ok(Vec::new());
    }
    let roms = lib.roms().await?;
    Ok(roms
        .iter()
        .filter(|r| with_saves.contains(&r.id))
        .filter(|r| {
            let name = r.name.clone().unwrap_or_else(|| r.fs_name.clone());
            !games.iter().any(|g| g.platform == r.platform_slug && crate::options::same_title(&g.name, &name))
        })
        .map(|r| save_only_game(r, &saves))
        .collect())
}

fn save_only_game(r: &romm::Rom, saves: &[romm::RemoteSave]) -> Game {
    let last = saves.iter().filter(|s| s.rom_id == r.id).filter_map(|s| romm::parse_time(&s.updated_at)).max();
    Game {
        id: format!("romm:{}", r.id),
        name: r.name.clone().unwrap_or_else(|| r.fs_name.clone()),
        platform: r.platform_slug.clone(),
        platform_name: r.platform_display_name.clone().unwrap_or_else(|| r.platform_slug.clone()),
        igdb: r.igdb_id(),
        size: 0,
        cover: None,
        has_cover: false,
        downloaded: false,
        deletable: false,
        last_played: last,
        save_only: true,
    }
}

/// The save-only games found last, so a plain list doesn't wait for RomM each time.
static SAVE_ONLY: std::sync::Mutex<Option<Vec<Game>>> = std::sync::Mutex::new(None);

/// Drops later copies of a game (same console, same title) so each shows once.
pub(crate) fn dedupe(games: &mut Vec<Game>) {
    let key = |g: &Game| (g.platform.clone(), g.name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>());
    let mut seen = std::collections::HashSet::new();
    games.retain(|g| seen.insert(key(g)));
}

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
    // The same game in two sources shows once: the copy from the source first in the order.
    dedupe(&mut games);
    if refresh || SAVE_ONLY.locked().is_none() {
        match save_only_games(&lib, &games).await {
            Ok(found) => *SAVE_ONLY.locked() = Some(found),
            Err(e) => {
                log::warn!("Could not look for saves of games not in the library: {e}");
                SAVE_ONLY.locked().get_or_insert_with(Vec::new);
            }
        }
    }
    games.extend(SAVE_ONLY.locked().iter().flatten().filter(|s| !games.iter().any(|g| g.id == s.id)).cloned().collect::<Vec<_>>());
    // Play on this device counts too: local folders, offline play, or RomM not told yet.
    for g in &mut games {
        g.last_played = g.last_played.max(launcher.records.get(&g.id).last_played);
    }
    if from_saved {
        tauri::async_runtime::spawn(async move {
            let lib = app.state::<Library>();
            let before = lib.roms.locked().iter().map(|r| r.id).collect::<Vec<_>>();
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
/// a covers Addon when one is on) and returns its file path. `size` is how big the view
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
        ArtworkSource::Online => ("online", "Found online"),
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
    let pin = lib.config.locked().artwork_choices.get(&id).copied();
    let order = lib.settings().artwork().order;
    let selected = if has_custom {
        None
    } else {
        pin.or_else(|| artwork::first_available_source(&order, |s| artwork::cached_from(&lib, &id, s, ArtSize::Small).is_some())).or(order.first().copied())
    };
    for source in [ArtworkSource::Local, ArtworkSource::Romm, ArtworkSource::Online] {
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
    let staging_dir = target.parent().ok_or("Artwork cache folder is unavailable")?;
    let bytes = crate::platform::storage::read_selected_file(&app, &source_path, staging_dir, 8 * 1024 * 1024).await?;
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

/// One of a game's screenshots (`Details::screenshots`) that lives on its source's server, as a
/// `data:` address for the slideshow. Never kept on disk.
#[tauri::command]
pub async fn game_picture(lib: State<'_, Library>, id: String, path: String) -> Result<Option<String>, String> {
    if !lib.cached_details(&id).is_some_and(|d| d.screenshots.contains(&path)) {
        return Err("Not one of this game's pictures".into());
    }
    lib.source_for_game(&id)?.picture(&lib, &path).await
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

