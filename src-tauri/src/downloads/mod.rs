//! Downloads: one resumable, queued pipeline for games, recomps and emulators.
//!
//! - `fetch`: resumable HTTP into a `.part` file
//! - `verify`, `extract`: the steps after downloading
//! - `job`, `queue`: the saved list of jobs and which run next
//! - `recipe`, `game`, `app`: what each kind of job fetches and how it is installed
//! - `manager`: runs it all and talks to the UI
//! - `direct`: one verified file fetched right away, outside the queue (Romora's own update)

mod app;
mod direct;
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
pub mod throttle;
mod verify;

/// Where `m` is (or would be) installed in Romora's folders.
pub(crate) use app::target_dir as install_folder;
pub use direct::download_verified;
pub use job::{Step, View};
pub use manager::Downloads;
pub use verify::Digest;

use tauri::{AppHandle, Manager, State};

use crate::library::Library;
use crate::platform::applications::Installation;

/// Queues RomM game `id` (`romm:<n>`) and returns its job id. Rust callers then `wait` on it.
pub fn queue_game(app: &AppHandle, id: &str) -> Result<String, String> {
    let rom = app.state::<Library>().rom(id)?;
    let job = game::job(rom, crate::romm::now());
    let job_id = job.id.clone();
    app.state::<Downloads>().enqueue(job);
    Ok(job_id)
}

/// Queues the latest release of catalog entry `id` and returns its job id (`app:<id>`).
pub fn queue_app(app: &AppHandle, id: &str) -> Result<String, String> {
    queue_app_accepting(app, id, None)
}

/// `queue_app`, also installing a file VirusTotal flags if its SHA-256 is `accepted`.
fn queue_app_accepting(app: &AppHandle, id: &str, accepted: Option<String>) -> Result<String, String> {
    queue_app_version(app, id, accepted, None)
}

/// Queues release `version` of a catalog entry (else the newest in its channel).
pub fn queue_app_version(app: &AppHandle, id: &str, accepted: Option<String>, version: Option<String>) -> Result<String, String> {
    if Installation::current() != Installation::Managed {
        return Err("Managed app installation is unavailable on this device".into());
    }
    let job = app::job(id, accepted, version, crate::romm::now()).map_err(|e| e.to_string())?;
    let job_id = job.id.clone();
    app.state::<Downloads>().enqueue(job);
    Ok(job_id)
}

/// Queues a RomM game for download. Progress arrives as `download-progress` events and the
/// end as one `download-finished` event, both with id `romm:<id>`.
#[tauri::command]
pub fn download_game(app: AppHandle, id: String) -> Result<(), String> {
    queue_game(&app, &id).map(drop)
}

/// Installs a catalog application through the download queue (on Android the queue ends by
/// opening Android's install screen for the APK).
/// `accepted` is the SHA-256 of a VirusTotal-flagged file the player chose to install anyway.
/// An app the player installs from its store page instead answers with that page, for the
/// player to open; Romora finds the app once Android has it.
/// The store page catalog entry `id` installs from on this device, if Romora downloads nothing for it.
pub fn store_page(id: &str) -> Option<String> {
    crate::catalog::find(id)?.store_page(crate::catalog::current_platform()).map(String::from)
}

#[tauri::command]
pub fn install_app(app: AppHandle, id: String, accepted: Option<String>) -> Result<Option<String>, String> {
    if let Some(store) = store_page(&id) {
        return Ok(Some(store));
    }
    queue_app_accepting(&app, &id, accepted).map(|_| None)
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

/// Waits until job `id` is downloaded and installed: call `queue_game` / `queue_app` first.
pub async fn wait(app: &AppHandle, id: &str) -> Result<(), String> {
    app.state::<Downloads>().wait(id).await
}

/// Settings › Downloads, kept by Romora's core so the queue does what the page says.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct DownloadSettings {
    /// Downloads running at the same time (1 to 8).
    pub max_downloads: usize,
    /// Total speed limit in MB/s; 0 = no limit.
    pub max_speed_mbps: u32,
    /// Ports and emulators update themselves.
    pub auto_update_apps: bool,
}

#[tauri::command]
pub fn download_settings(lib: State<'_, Library>) -> DownloadSettings {
    let s = lib.settings();
    DownloadSettings { max_downloads: s.max_downloads(), max_speed_mbps: s.max_speed_mbps, auto_update_apps: s.auto_update_apps }
}

#[tauri::command]
pub fn set_download_settings(app: AppHandle, settings: DownloadSettings) -> Result<DownloadSettings, String> {
    if !crate::settings::DOWNLOADS_RANGE.contains(&settings.max_downloads) {
        return Err("Run 1 to 8 downloads at the same time".into());
    }
    if settings.max_speed_mbps > 100_000 {
        return Err("Give the speed limit in MB/s, or 0 for none".into());
    }
    let lib = app.state::<Library>();
    let turned_on = settings.auto_update_apps && !lib.settings().auto_update_apps;
    lib.update_config(|c| {
        c.settings.max_downloads = settings.max_downloads;
        c.settings.max_speed_mbps = settings.max_speed_mbps;
        c.settings.auto_update_apps = settings.auto_update_apps;
    })?;
    throttle::set_limit_mbps(settings.max_speed_mbps);
    // More room may let waiting downloads start now.
    app.state::<Downloads>().pump();
    if turned_on {
        crate::apps::auto_update::run_now(&app);
    }
    Ok(download_settings(lib))
}
