//! Downloads: one resumable, queued pipeline for games, recomps and emulators.
//!
//! - `fetch`: resumable HTTP into a `.part` file
//! - `verify`, `extract`: the steps after downloading
//! - `job`, `queue`: the saved list of jobs and which run next
//! - `recipe`, `game`, `app`: what each kind of job fetches and how it is installed
//! - `manager`: runs it all and talks to the UI

mod app;
mod error;
mod extract;
mod fetch;
mod game;
mod job;
mod manager;
mod queue;
mod recipe;
mod speed;
mod stop;
mod verify;

pub use error::Error;
pub use job::View;
pub use manager::Downloads;

use tauri::{AppHandle, State};

use crate::library::Library;

/// Queues a RomM game for download. Progress arrives as `download-progress` events and the
/// end as one `download-finished` event, both with id `romm:<id>`.
#[tauri::command]
pub fn download_game(lib: State<'_, Library>, dl: State<'_, Downloads>, id: String) -> Result<(), String> {
    let rom = lib.rom(&id)?;
    dl.enqueue(game::job(rom, crate::romm::now()));
    Ok(())
}

/// Queues the latest release of a recomp or emulator. Same events as games, id `app:<id>`.
#[tauri::command]
pub fn install_app(dl: State<'_, Downloads>, id: String) -> Result<(), Error> {
    dl.enqueue(app::job(&id, crate::romm::now())?);
    Ok(())
}

#[tauri::command]
pub fn list_downloads(dl: State<'_, Downloads>) -> Vec<View> {
    dl.list()
}

#[tauri::command]
pub fn pause_download(dl: State<'_, Downloads>, id: String) {
    dl.pause(&id);
}

#[tauri::command]
pub fn resume_download(dl: State<'_, Downloads>, id: String) {
    dl.resume(&id);
}

#[tauri::command]
pub fn pause_all_downloads(dl: State<'_, Downloads>) {
    dl.pause_all();
}

#[tauri::command]
pub fn resume_all_downloads(dl: State<'_, Downloads>) {
    dl.resume_all();
}

#[tauri::command]
pub fn cancel_download(dl: State<'_, Downloads>, id: String) {
    dl.cancel(&id);
}

#[tauri::command]
pub fn clear_finished_downloads(dl: State<'_, Downloads>) {
    dl.clear_finished();
}

/// Waits until `id` is downloaded and installed. For Rust callers such as the launcher:
/// call `download_game` / `install_app` first, then this.
#[allow(dead_code)] // first caller: the launcher
pub async fn wait(app: &AppHandle, id: &str) -> Result<(), String> {
    use tauri::Manager;
    app.state::<Downloads>().wait(id).await
}
