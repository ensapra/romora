//! Installed recomps and emulators: listing and removing them. Each lives in the player's
//! emulators or recomps folder, one subfolder per catalog id with a `romora.json` record.
//! Installing goes through the download queue (`downloads::install_app`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::library::Library;
use crate::storage::Place;

/// The record written into each installed app's folder.
pub const INSTALLED_FILE: &str = "romora.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub file: String,
    /// Where it was unpacked (or the downloaded file itself, when it is not a zip).
    pub path: String,
}

/// Every folder that may hold installed apps, including the pre-0.2 location.
pub fn app_dirs(lib: &Library) -> Vec<PathBuf> {
    vec![lib.folder(Place::Emulators), lib.folder(Place::Recomps), lib.legacy_apps_dir()]
}

fn read_installed(dir: &Path) -> Option<Installed> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(INSTALLED_FILE)).ok()?).ok()
}

pub async fn write_installed(dir: &Path, info: &Installed) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
    tokio::fs::write(dir.join(INSTALLED_FILE), json).await
}

#[tauri::command]
pub fn installed_apps(app: AppHandle) -> Result<Vec<Installed>, String> {
    Ok(app_dirs(&app.state::<Library>())
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten().filter_map(|e| read_installed(&e.path())))
        .fold(Vec::<Installed>::new(), |mut all, i| {
            if !all.iter().any(|a| a.id == i.id) {
                all.push(i);
            }
            all
        }))
}

#[tauri::command]
pub async fn uninstall_app(app: AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return Err("invalid id".into());
    }
    for d in app_dirs(&app.state::<Library>()) {
        let dir = d.join(&id);
        if dir.join(INSTALLED_FILE).is_file() {
            tokio::fs::remove_dir_all(&dir).await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
