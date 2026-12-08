//! Makes sure a game's ROM and its recomp or emulator are on this device before launch.
//! Downloading itself belongs to the download queue; this only queues the jobs and waits.

use std::path::PathBuf;

use tauri::AppHandle;

use crate::{apps, downloads, library};

/// Downloads the game's ROM from RomM unless it is already here.
pub async fn ensure_rom(app: &AppHandle, game: &library::GameFile) -> Result<(), String> {
    if game.downloaded {
        return Ok(());
    }
    if !game.id.starts_with("romm:") && !game.id.contains(":romm:") {
        return Err(format!("{} is missing from your games folder", game.path.display()));
    }
    let job = downloads::queue_game(app, &game.id)?;
    downloads::wait(app, &job).await
}

/// Where a catalog entry is installed, if it is.
pub fn installed(app: &AppHandle, catalog_id: &str) -> Option<apps::Installed> {
    apps::installed_apps(app.clone()).ok()?.into_iter().find(|i| i.id == catalog_id)
}

/// Installs a recomp or emulator from the catalog unless it is already installed, and
/// returns its recorded path (empty on Android for an app installed another way).
pub async fn ensure_app(app: &AppHandle, catalog_id: &str) -> Result<PathBuf, String> {
    if let Some(i) = installed(app, catalog_id) {
        return Ok(PathBuf::from(i.path));
    }
    if downloads::store_page(catalog_id).is_some() {
        return Err(format!("Install {} from its store page first, then press Play again.", app_name(catalog_id)));
    }
    let job = downloads::queue_app(app, catalog_id)?;
    downloads::wait(app, &job).await?;
    installed(app, catalog_id).map(|i| PathBuf::from(i.path)).ok_or_else(|| {
        // Android: the download ended by opening Android's install screen, which the player
        // has not confirmed yet.
        if cfg!(target_os = "android") {
            format!("Install {} on Android's screen, then press Play again.", app_name(catalog_id))
        } else {
            format!("{catalog_id} finished downloading but is not installed")
        }
    })
}

fn app_name(catalog_id: &str) -> String {
    crate::catalog::find(catalog_id).map_or_else(|| catalog_id.to_string(), |m| m.name)
}
