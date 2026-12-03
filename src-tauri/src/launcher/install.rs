//! Makes sure a game's ROM and its recomp or emulator are on this device before launch.
//! Downloading itself belongs to the library and apps modules; this only starts their
//! jobs and waits for the `download-finished` event of each.

use std::path::PathBuf;

use serde::Deserialize;
use tauri::{AppHandle, Listener, Manager};
use tokio::sync::oneshot;

use crate::{apps, library};

#[derive(Deserialize)]
struct Finished {
    id: String,
    error: Option<String>,
    #[serde(default)]
    cancelled: bool,
}

/// Starts a job with `start` and resolves when the download with `id` finishes.
async fn run_and_wait<F>(app: &AppHandle, id: &str, start: F) -> Result<(), String>
where
    F: std::future::Future<Output = Result<(), String>>,
{
    let (tx, rx) = oneshot::channel::<Result<(), String>>();
    let tx = std::sync::Mutex::new(Some(tx));
    let wanted = id.to_string();
    // Listen before starting, so a quick job cannot finish unseen.
    let listener = app.listen("download-finished", move |event| {
        let Ok(f) = serde_json::from_str::<Finished>(event.payload()) else { return };
        if f.id != wanted {
            return;
        }
        let outcome = match (f.error, f.cancelled) {
            (Some(e), _) => Err(e),
            (None, true) => Err("Download cancelled".into()),
            (None, false) => Ok(()),
        };
        if let Some(tx) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(outcome);
        }
    });
    let result = match start.await {
        Ok(()) => rx.await.unwrap_or_else(|_| Err("Download stopped".into())),
        Err(e) => Err(e),
    };
    app.unlisten(listener);
    result
}

/// Downloads the game's ROM from RomM unless it is already here.
pub async fn ensure_rom(app: &AppHandle, game: &library::GameFile) -> Result<(), String> {
    if game.downloaded {
        return Ok(());
    }
    if !game.id.starts_with("romm:") {
        return Err(format!("{} is missing from your games folder", game.path.display()));
    }
    let id = game.id.clone();
    let handle = app.clone();
    run_and_wait(app, &game.id, async move { library::download_game(handle.clone(), handle.state(), id).await }).await
}

/// Where a catalog entry is installed, if it is.
pub fn installed(app: &AppHandle, catalog_id: &str) -> Option<apps::Installed> {
    apps::installed_apps(app.clone()).ok()?.into_iter().find(|i| i.id == catalog_id)
}

/// Installs a recomp or emulator from the catalog unless it is already installed, and
/// returns its recorded path.
pub async fn ensure_app(app: &AppHandle, catalog_id: &str) -> Result<PathBuf, String> {
    if let Some(i) = installed(app, catalog_id) {
        return Ok(PathBuf::from(i.path));
    }
    let handle = app.clone();
    let id = catalog_id.to_string();
    run_and_wait(app, &format!("app:{catalog_id}"), async move { apps::install_app(handle, id).await }).await?;
    installed(app, catalog_id)
        .map(|i| PathBuf::from(i.path))
        .ok_or_else(|| format!("{catalog_id} finished downloading but is not installed"))
}
